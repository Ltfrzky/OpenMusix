//! Local overlay server on 127.0.0.1: `/overlay`, `/assets/*`, `/ws`, `/art/{key}`, `/spotify/callback`.
use crate::hub::Hub;
use axum::{
    Router,
    extract::{Path, Query, State, ws::{Message, WebSocket, WebSocketUpgrade}},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{watch, Semaphore};

#[derive(RustEmbed)]
#[folder = "../dist"]
struct Assets;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ServerStatus {
    Running { port: u16 },
    PortInUse { port: u16 },
    Failed { port: u16, message: String },
}

/// Handles the Spotify OAuth redirect; returns the HTML page shown in the browser.
pub trait OAuthCallback: Send + Sync {
    fn handle<'a>(
        &'a self,
        code: Option<String>,
        state: Option<String>,
        error: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send + 'a>>;
}

/// Placeholder used until Spotify is wired in.
pub struct NoSpotify;
impl OAuthCallback for NoSpotify {
    fn handle<'a>(
        &'a self,
        _: Option<String>,
        _: Option<String>,
        _: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send + 'a>> {
        Box::pin(async { "<h1>Spotify is not set up in OpenMusix.</h1>".to_string() })
    }
}

/// Dropping stops the listener and all upgraded WebSockets.
pub struct Shutdown(watch::Sender<bool>);

impl Drop for Shutdown {
    fn drop(&mut self) { self.0.send_replace(true); }
}

pub(crate) async fn cancelled(rx: &mut watch::Receiver<bool>) {
    if rx.wait_for(|stopped| *stopped).await.is_err() {
        std::future::pending::<()>().await;
    }
}

#[derive(Clone)]
struct AppState {
    hub: Arc<Hub>,
    oauth: Arc<dyn OAuthCallback>,
    port: u16,
    api_slots: Arc<Semaphore>,
    shutdown: watch::Receiver<bool>,
}

/// Public name that always resolves to 127.0.0.1. TikTok LIVE Studio refuses `localhost` and raw IPs
/// in a Link source, so the panel offers this name for it.
pub const LOOPBACK_DOMAIN: &str = "localtest.me";

/// The authorities a browser may send for this server: our own names, with `:port`, or bare on port 80.
fn own_authorities(port: u16) -> Vec<String> {
    let mut v: Vec<String> = ["127.0.0.1", "localhost", LOOPBACK_DOMAIN].iter().map(|n| format!("{n}:{port}")).collect();
    if port == 80 {
        v.extend(["127.0.0.1", "localhost", LOOPBACK_DOMAIN].iter().map(|n| n.to_string()));
    }
    v
}

/// Only our own names: blocks DNS-rebinding pages from reading the server.
fn host_allowed(host: Option<&str>, port: u16) -> bool {
    matches!(host, Some(h) if own_authorities(port).iter().any(|a| a == h))
}

/// Browsers let any site open a WebSocket to 127.0.0.1, so the upgrade checks who is asking:
/// the overlay page itself, the app's own windows, or a non-browser client (no Origin).
fn origin_allowed(origin: Option<&str>, port: u16) -> bool {
    let Some(o) = origin else { return true };
    let app = ["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost"];
    own_authorities(port).iter().any(|a| o.strip_prefix("http://") == Some(a.as_str())) || app.contains(&o) || (cfg!(debug_assertions) && o == "http://localhost:1420")
}

async fn guard_host(State(st): State<AppState>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok());
    if !host_allowed(host, st.port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

/// `authority` is the Host validated by guard_host, including the serving port.
/// Spotify cover art is a remote `i.scdn.co` URL passed through unchanged, so it is the
/// only remote image origin allowed.
fn overlay_csp(authority: &str) -> String {
    format!("default-src 'self'; img-src 'self' data: https://i.scdn.co; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' ws://{authority}; base-uri 'none'; object-src 'none'")
}

fn embedded(path: &str, authority: &str) -> Response {
    match Assets::get(path) {
        Some(f) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            let mut response = ([(header::CONTENT_TYPE, mime.as_ref().to_string())], f.data.into_owned()).into_response();
            if mime == mime_guess::mime::TEXT_HTML {
                response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
                    overlay_csp(authority).parse().expect("validated serving authority"));
            }
            response
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn overlay(headers: axum::http::HeaderMap) -> Response {
    embedded("overlay.html", headers[header::HOST].to_str().expect("validated host"))
}

async fn asset(Path(p): Path<String>, headers: axum::http::HeaderMap) -> Response {
    embedded(&format!("assets/{p}"), headers[header::HOST].to_str().expect("validated host"))
}

async fn art(State(st): State<AppState>, Path(key): Path<String>) -> Response {
    match st.hub.art(&key) {
        Some(a) => (
            [
                (header::CONTENT_TYPE, a.mime),
                (header::CACHE_CONTROL, "max-age=86400".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            ],
            a.bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn now_playing_line(track: &crate::model::Track) -> String {
    let title = track.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let artist = track.artist.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() { return String::new(); }
    if artist.is_empty() { title } else { format!("{artist} - {title}") }
}

async fn nowplaying_text(State(st): State<AppState>) -> Response {
    let text = st.hub.current().now_playing
        .map(|np| now_playing_line(&np.track))
        .unwrap_or_default();
    ([(header::CACHE_CONTROL, "no-store")], text).into_response()
}

/// Select the lyric at the overlay's effective position, without clock easing.
pub(crate) fn current_line_index(snapshot: &crate::hub::Snapshot, now_ms: i64) -> Option<usize> {
    use crate::lyrics::LyricsStatus;
    use crate::model::LyricsResult;
    if snapshot.lyrics_hidden { return None; }
    snapshot.now_playing.as_ref()?;
    let LyricsStatus::Ready(LyricsResult::Synced(lines)) = &snapshot.lyrics else { return None; };
    let position = playback_position(snapshot, now_ms)?
        + i128::from(snapshot.global_offset_ms) + i128::from(snapshot.track_offset_ms);
    lines.iter().rposition(|line| i128::from(line.time_ms) <= position)
}

pub(crate) fn playback_position(snapshot: &crate::hub::Snapshot, now_ms: i64) -> Option<i128> {
    let np = snapshot.now_playing.as_ref()?;
    let elapsed = if np.is_playing {
        (i128::from(now_ms) - i128::from(np.sampled_at)).max(0)
    } else { 0 };
    Some(i128::from(np.position_ms) + elapsed)
}

fn current_line(snapshot: &crate::hub::Snapshot, now_ms: i64) -> String {
    let Some(index) = current_line_index(snapshot, now_ms) else { return String::new(); };
    let crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::Synced(lines)) = &snapshot.lyrics else { return String::new(); };
    lines[index].text.split_whitespace().collect::<Vec<_>>().join(" ")
}

async fn currentline_text(State(st): State<AppState>) -> Response {
    let snapshot = st.hub.current();
    let text = current_line(&snapshot, crate::playback::system::now_unix_ms());
    ([(header::CACHE_CONTROL, "no-store")], text).into_response()
}

async fn nowplaying_json(State(st): State<AppState>) -> Response {
    let data = st.hub.current().now_playing.map(|np| {
        let elapsed = if np.is_playing {
            crate::playback::system::now_unix_ms().saturating_sub(np.sampled_at).max(0) as u64
        } else { 0 };
        let position = np.position_ms.saturating_add(elapsed);
        let position = np.track.duration_ms.map_or(position, |d| position.min(d));
        serde_json::json!({
            "title": np.track.title, "artist": np.track.artist, "album": np.track.album,
            "isPlaying": np.is_playing, "positionMs": position, "durationMs": np.track.duration_ms,
        })
    });
    ([(header::CACHE_CONTROL, "no-store")], axum::Json(data)).into_response()
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn spotify_callback(State(st): State<AppState>, Query(q): Query<CallbackQuery>) -> Html<String> {
    Html(st.oauth.handle(q.code, q.state, q.error).await)
}

fn frame(s: &crate::hub::Snapshot) -> Message {
    let v = serde_json::json!({ "type": "snapshot", "data": s });
    Message::Text(v.to_string().into())
}

async fn ws(State(st): State<AppState>, headers: axum::http::HeaderMap, up: WebSocketUpgrade) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|h| h.to_str().ok());
    if !origin_allowed(origin, st.port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    up.on_upgrade(move |socket| pump(socket, st.hub, st.shutdown))
}

#[derive(Deserialize)]
struct ApiQuery { token: Option<String> }

async fn api_ws(State(st): State<AppState>, headers: axum::http::HeaderMap, Query(query): Query<ApiQuery>, up: WebSocketUpgrade) -> Response {
    let auth = match query.token.as_deref().filter(|token| !token.is_empty()) {
        Some(token) => match st.hub.authenticate_api_token(token) {
            Some(rx) => Some(rx),
            None => return StatusCode::FORBIDDEN.into_response(),
        },
        None if headers.contains_key(header::ORIGIN) => return StatusCode::FORBIDDEN.into_response(),
        None => None,
    };
    let Ok(permit) = st.api_slots.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    up.max_message_size(4096).max_frame_size(4096).write_buffer_size(0)
        .max_write_buffer_size(crate::api_ws::MAX_EVENT_BYTES + 1024)
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            crate::api_ws::pump(socket, st.hub, format!("http://127.0.0.1:{}", st.port), auth, st.shutdown).await;
        })
}

async fn pump(mut socket: WebSocket, hub: Arc<Hub>, mut shutdown: watch::Receiver<bool>) {
    tokio::select! {
        biased;
        _ = cancelled(&mut shutdown) => {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(1), socket.send(Message::Close(None))).await;
        }
        _ = pump_events(&mut socket, hub) => {}
    }
}

async fn pump_events(socket: &mut WebSocket, hub: Arc<Hub>) {
    let mut rx = hub.subscribe();
    let first = frame(&rx.borrow_and_update());
    if socket.send(first).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            changed = rx.changed() => {
                if changed.is_err() { return; }
                let msg = frame(&rx.borrow_and_update());
                if socket.send(msg).await.is_err() { return; }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                    _ => {}
                }
            }
        }
    }
}

pub fn router(hub: Arc<Hub>, oauth: Arc<dyn OAuthCallback>, port: u16) -> Router {
    router_with_shutdown(hub, oauth, port, watch::Sender::new(false).subscribe())
}

fn router_with_shutdown(hub: Arc<Hub>, oauth: Arc<dyn OAuthCallback>, port: u16, shutdown: watch::Receiver<bool>) -> Router {
    let state = AppState { hub, oauth, port, api_slots: Arc::new(Semaphore::new(32)), shutdown };
    Router::new()
        .route("/", get(|| async { Redirect::temporary("/overlay") }))
        .route("/overlay", get(overlay))
        .route("/assets/{*path}", get(asset))
        .route("/art/{key}", get(art))
        .route("/ws", get(ws))
        .route("/api/v1/ws", get(api_ws))
        .route("/nowplaying.txt", get(nowplaying_text))
        .route("/api/nowplaying", get(nowplaying_json))
        .route("/currentline.txt", get(currentline_text))
        .route("/spotify/callback", get(spotify_callback))
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard_host))
        .with_state(state)
}

/// Serve on an already-bound listener (used by tests and by `start_server`).
pub fn start_on(listener: tokio::net::TcpListener, hub: Arc<Hub>, oauth: Arc<dyn OAuthCallback>) -> Shutdown {
    let (tx, mut rx) = watch::channel(false);
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let app = router_with_shutdown(hub, oauth, port, rx.clone());
    tokio::spawn(async move {
        let r = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                cancelled(&mut rx).await;
            })
            .await;
        if let Err(e) = r {
            tracing::error!("overlay server error: {e}");
        }
    });
    Shutdown(tx)
}

fn bind_error(port: u16, error: std::io::Error) -> ServerStatus {
    match error.kind() {
        std::io::ErrorKind::AddrInUse => ServerStatus::PortInUse { port },
        std::io::ErrorKind::PermissionDenied => ServerStatus::Failed {
            port,
            message: format!("Port {port} is reserved by the OS, needs elevated rights, or is held exclusively by another program."),
        },
        _ => ServerStatus::Failed { port, message: error.to_string() },
    }
}

/// Bind 127.0.0.1:`port`. The port is fixed: a busy port is reported, never switched.
pub async fn start_server(port: u16, hub: Arc<Hub>, oauth: Arc<dyn OAuthCallback>) -> (ServerStatus, Option<Shutdown>) {
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => (ServerStatus::Running { port }, Some(start_on(l, hub, oauth))),
        Err(e) => (bind_error(port, e), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn shutdown_closes_upgraded_sockets() {
        let (_hub, port, sd) = boot().await;
        let mut sockets = Vec::new();
        for route in ["/ws", "/api/v1/ws"] {
            let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{route}")).await.unwrap();
            socket.next().await.unwrap().unwrap();
            sockets.push(socket);
        }
        drop(sd);
        for mut socket in sockets {
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                loop {
                    match socket.next().await {
                        Some(Ok(TMsg::Close(_))) | None => break,
                        Some(Err(e)) => panic!("socket should close cleanly: {e}"),
                        _ => {}
                    }
                }
            }).await.expect("shutdown closes upgraded socket");
        }
    }
    use crate::hub::{Hub, Snapshot};
    use crate::settings::Mode;
    use futures_util::StreamExt;
    use std::sync::Arc;
    use tokio_tungstenite::tungstenite::Message as TMsg;

    #[tokio::test]
    async fn public_api_auth_host_rotation_and_initial_events() {
        use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Error};
        let (hub, port, _sd) = boot().await;
        hub.set_api_token("a".repeat(64));
        let mut snapshot = synced_snapshot();
        snapshot.now_playing.as_mut().unwrap().is_playing = false;
        hub.modify(|s| *s = snapshot);
        for (origin, token, host, allowed) in [
            (None, "", false, true),
            (Some("https://foreign.example"), "", false, false),
            (Some("https://foreign.example"), "wrong", false, false),
            (Some("http://tauri.localhost"), "", false, false),
            (Some("null"), "a", false, true),
            (Some("https://foreign.example"), "a", false, true),
            (None, "", true, false),
        ] {
            let token = if token == "a" { "a".repeat(64) } else { token.into() };
            let mut req = format!("ws://127.0.0.1:{port}/api/v1/ws?token={token}").into_client_request().unwrap();
            if let Some(origin) = origin { req.headers_mut().insert("origin", origin.parse().unwrap()); }
            if host { req.headers_mut().insert("host", "evil.example".parse().unwrap()); }
            let result = tokio_tungstenite::connect_async(req).await;
            if allowed {
                let (mut ws, _) = result.unwrap();
                for expected in ["hello", "track", "playback", "lyrics"] {
                    assert_eq!(next_json(&mut ws).await["type"], expected);
                }
            } else {
                match result { Err(Error::Http(response)) => assert_eq!(response.status(), 403), _ => panic!("expected 403") }
            }
        }
        hub.set_api_token("b".repeat(64));
        let mut req = format!("ws://127.0.0.1:{port}/api/v1/ws?token={}", "a".repeat(64)).into_client_request().unwrap();
        req.headers_mut().insert("origin", "https://foreign.example".parse().unwrap());
        assert!(matches!(tokio_tungstenite::connect_async(req).await, Err(Error::Http(r)) if r.status() == 403));
        let mut req = format!("ws://127.0.0.1:{port}/api/v1/ws?token={}", "b".repeat(64)).into_client_request().unwrap();
        req.headers_mut().insert("origin", "https://foreign.example".parse().unwrap());
        assert!(tokio_tungstenite::connect_async(req).await.is_ok());
    }

    #[tokio::test]
    async fn public_api_connection_limit_rejects_33rd_and_releases_disconnected_slot() {
        use tokio_tungstenite::tungstenite::Error;
        let (_hub, port, _sd) = boot().await;
        let url = format!("ws://127.0.0.1:{port}/api/v1/ws");
        let mut sockets = Vec::new();
        for _ in 0..32 {
            let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
            assert_eq!(next_json(&mut ws).await["type"], "hello");
            sockets.push(ws);
        }
        assert!(matches!(tokio_tungstenite::connect_async(&url).await, Err(Error::Http(r)) if r.status() == 503));
        let (mut internal, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws")).await.unwrap();
        assert_eq!(next_json(&mut internal).await["type"], "snapshot");
        sockets.pop().unwrap().close(None).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                match tokio_tungstenite::connect_async(&url).await {
                    Ok((mut ws, _)) => { assert_eq!(next_json(&mut ws).await["type"], "hello"); break; }
                    Err(Error::Http(r)) if r.status() == 503 => tokio::task::yield_now().await,
                    _ => panic!("unexpected connection failure"),
                }
            }
        }).await.unwrap();
    }

    #[tokio::test]
    async fn public_api_rotation_closes_token_clients_but_keeps_tokenless_clients() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let (hub, port, _sd) = boot().await;
        hub.set_api_token("a".repeat(64));
        let url = format!("ws://127.0.0.1:{port}/api/v1/ws");
        let mut authenticated = Vec::new();
        for origin in [None, Some("https://foreign.example")] {
            let mut req = format!("{url}?token={}", "a".repeat(64)).into_client_request().unwrap();
            if let Some(origin) = origin { req.headers_mut().insert("origin", origin.parse().unwrap()); }
            let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
            assert_eq!(next_json(&mut ws).await["type"], "hello");
            assert_eq!(next_json(&mut ws).await["type"], "idle");
            authenticated.push(ws);
        }
        let (mut tokenless, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
        next_json(&mut tokenless).await;
        next_json(&mut tokenless).await;
        hub.set_api_token("b".repeat(64));
        for mut ws in authenticated {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await.unwrap();
            assert!(matches!(frame, Some(Ok(TMsg::Close(_)))));
        }
        hub.modify(|s| *s = synced_snapshot());
        assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(2), next_json(&mut tokenless)).await.unwrap()["type"], "track");
    }

    #[tokio::test]
    async fn public_api_oversized_event_closes_instead_of_buffering() {
        let (hub, port, _sd) = boot().await;
        let mut snapshot = synced_snapshot();
        snapshot.lyrics = crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::PlainOnly("x".repeat(crate::api_ws::MAX_EVENT_BYTES)));
        hub.modify(|s| *s = snapshot);
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/api/v1/ws")).await.unwrap();
        for expected in ["hello", "track", "playback"] { assert_eq!(next_json(&mut ws).await["type"], expected); }
        let closed = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next()).await.unwrap();
        assert!(!matches!(closed, Some(Ok(TMsg::Text(_)))));
    }

    #[tokio::test]
    async fn public_api_timer_seek_pause_offset_hide_idle_and_read_only() {
        use std::time::Duration;
        use futures_util::SinkExt;
        let (hub, port, _sd) = boot().await;
        let mut s = synced_snapshot();
        if let crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::Synced(lines)) = &mut s.lyrics {
            lines[0].time_ms = 100; lines[1].time_ms = 500;
        }
        s.now_playing.as_mut().unwrap().sampled_at = crate::playback::system::now_unix_ms();
        hub.modify(|snap| *snap = s);
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/api/v1/ws")).await.unwrap();
        for expected in ["hello", "track", "playback", "lyrics", "line"] {
            let event = tokio::time::timeout(Duration::from_secs(2), next_json(&mut ws)).await.unwrap();
            assert_eq!(event["type"], expected);
        }
        hub.modify(|s| { let np = s.now_playing.as_mut().unwrap(); np.is_playing = false; np.position_ms = 0; });
        assert_eq!(next_json(&mut ws).await["type"], "playback");
        assert!(tokio::time::timeout(Duration::from_millis(550), ws.next()).await.is_err());
        hub.modify(|s| s.global_offset_ms = 500);
        assert_eq!(next_json(&mut ws).await["type"], "lyrics");
        assert_eq!(next_json(&mut ws).await["index"], 1);
        hub.modify(|s| s.lyrics_hidden = true);
        assert_eq!(next_json(&mut ws).await["kind"], "hidden");
        assert!(tokio::time::timeout(Duration::from_millis(50), ws.next()).await.is_err());
        hub.modify(|s| s.now_playing = None);
        assert_eq!(next_json(&mut ws).await["type"], "idle");
        ws.send(TMsg::Text("{\"type\":\"play\"}".into())).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(2), ws.next()).await.is_ok());
        assert!(hub.current().now_playing.is_none());
    }

    #[test]
    fn bind_errors_distinguish_permissions_from_busy_ports() {
        use std::io::{Error, ErrorKind};
        assert_eq!(bind_error(80, Error::from(ErrorKind::PermissionDenied)), ServerStatus::Failed {
            port: 80, message: "Port 80 is reserved by the OS, needs elevated rights, or is held exclusively by another program.".into(),
        });
        assert_eq!(bind_error(80, Error::from(ErrorKind::AddrInUse)), ServerStatus::PortInUse { port: 80 });
        assert!(matches!(bind_error(80, Error::from(ErrorKind::Other)), ServerStatus::Failed { .. }));
    }

    async fn boot() -> (Arc<Hub>, u16, Shutdown) {
        let hub = Arc::new(Hub::new(Snapshot::default()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let sd = start_on(listener, hub.clone(), Arc::new(NoSpotify));
        (hub, port, sd)
    }
    async fn next_json(ws: &mut (impl StreamExt<Item = Result<TMsg, tokio_tungstenite::tungstenite::Error>> + Unpin)) -> serde_json::Value {
        loop {
            if let TMsg::Text(t) = ws.next().await.unwrap().unwrap() {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn ws_sends_initial_snapshot() {
        let (_h, port, _sd) = boot().await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws")).await.unwrap();
        let v = next_json(&mut ws).await;
        assert_eq!(v["type"], "snapshot");
        assert_eq!(v["data"]["mode"], "focus");
    }

    #[tokio::test]
    async fn ws_pushes_on_change() {
        let (h, port, _sd) = boot().await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws")).await.unwrap();
        next_json(&mut ws).await;
        h.modify(|s| s.mode = Mode::Widget);
        assert_eq!(next_json(&mut ws).await["data"]["mode"], "widget");
    }

    #[tokio::test]
    async fn art_404_then_200() {
        let (h, port, _sd) = boot().await;
        let url = format!("http://127.0.0.1:{port}/art/x");
        assert_eq!(reqwest::get(&url).await.unwrap().status(), 404);
        let bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        let art = crate::playback::system::art_from_bytes(bytes.clone(), "text/html").unwrap();
        let url = format!("http://127.0.0.1:{port}/art/{}", art.key);
        h.set_art(Some(art));
        let r = reqwest::get(&url).await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-type"], "image/png");
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
        assert_eq!(r.bytes().await.unwrap().as_ref(), bytes.as_slice());
    }

    #[tokio::test]
    async fn port_in_use_reported() {
        let blocker = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = blocker.local_addr().unwrap().port();
        let hub = Arc::new(Hub::new(Snapshot::default()));
        let (status, sd) = start_server(port, hub, Arc::new(NoSpotify)).await;
        assert_eq!(status, ServerStatus::PortInUse { port });
        assert!(sd.is_none());
    }

    /// Requires `npm run build` first (the overlay page is embedded from ../dist).
    #[tokio::test]
    async fn overlay_served() {
        let (_h, port, _sd) = boot().await;
        let r = reqwest::get(format!("http://127.0.0.1:{port}/overlay")).await.unwrap();
        assert_eq!(r.status(), 200);
        assert!(r.text().await.unwrap().contains("<div id=\"app\""));
    }

    #[tokio::test]
    async fn overlay_csp_restricts_resources_and_websocket_to_serving_host() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let (hub, port, _sd) = boot().await;
        let client = reqwest::Client::new();
        let art = crate::playback::system::art_from_bytes(b"\x89PNG\r\n\x1a\n".to_vec(), "image/png").unwrap();
        let art_path = format!("/art/{}", art.key);
        hub.set_art(Some(art));
        let font = Assets::iter().find(|path| path.ends_with(".woff2")).unwrap();
        let scripts = regex::Regex::new(r"(?s)<script\b([^>]*)>(.*?)</script>").unwrap();
        let src = regex::Regex::new(r#"\bsrc="(/assets/[^" ]+)""#).unwrap();
        let css = regex::Regex::new(r#"href="(/assets/[^" ]+\.css)""#).unwrap();
        for name in ["127.0.0.1", "localhost", LOOPBACK_DOMAIN] {
            let authority = format!("{name}:{port}");
            let response = client.get(format!("http://127.0.0.1:{port}/overlay"))
                .header(header::HOST, &authority).send().await.unwrap();
            assert_eq!(response.status(), 200);
            let expected = format!("default-src 'self'; img-src 'self' data: https://i.scdn.co; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' ws://{authority}; base-uri 'none'; object-src 'none'");
            assert_eq!(response.headers()[header::CONTENT_SECURITY_POLICY], expected);
            let html = response.text().await.unwrap();
            let tags: Vec<_> = scripts.captures_iter(&html).collect();
            assert!(!tags.is_empty());
            for script in tags {
                assert!(script[2].trim().is_empty(), "CSP forbids inline scripts");
                let captures = src.captures(&script[1]).expect("same-origin external script");
                let path = &captures[1];
                let response = client.get(format!("http://127.0.0.1:{port}{path}"))
                    .header(header::HOST, &authority).send().await.unwrap();
                assert_eq!(response.status(), 200);
            }
            assert!(css.is_match(&html));
            for path in css.captures_iter(&html).map(|cap| cap[1].to_string())
                .chain([format!("/{font}"), art_path.clone()]) {
                let response = client.get(format!("http://127.0.0.1:{port}{path}"))
                    .header(header::HOST, &authority).send().await.unwrap();
                assert_eq!(response.status(), 200, "same-origin asset: {path}");
            }
            let mut request = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
            request.headers_mut().insert(header::HOST, authority.parse().unwrap());
            request.headers_mut().insert(header::ORIGIN, format!("http://{authority}").parse().unwrap());
            let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            assert_eq!(next_json(&mut socket).await["type"], "snapshot");
        }
    }

    #[test]
    fn overlay_csp_supports_bare_port_80_authorities_and_embedded_html() {
        for authority in own_authorities(80) {
            let response = embedded("overlay.html", &authority);
            assert_eq!(response.headers()[header::CONTENT_SECURITY_POLICY], overlay_csp(&authority));
            assert!(overlay_csp(&authority).contains(&format!("connect-src 'self' ws://{authority};")));
        }
    }

    async fn ws_with_origin(port: u16, origin: &str) -> bool {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut req = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(req).await.is_ok()
    }

    #[tokio::test]
    async fn ws_rejects_foreign_origin() {
        let (_h, port, _sd) = boot().await;
        assert!(!ws_with_origin(port, "https://evil.example").await);
        assert!(!ws_with_origin(port, "http://127.0.0.1:1").await);
    }

    #[tokio::test]
    async fn ws_allows_overlay_and_app_origins() {
        let (_h, port, _sd) = boot().await;
        assert!(ws_with_origin(port, &format!("http://127.0.0.1:{port}")).await);
        assert!(ws_with_origin(port, "http://tauri.localhost").await);
    }

    #[tokio::test]
    async fn rejects_foreign_host_header() {
        let (_h, port, _sd) = boot().await;
        let c = reqwest::Client::new();
        let r = c.get(format!("http://127.0.0.1:{port}/overlay")).header("host", format!("evil.example:{port}")).send().await.unwrap();
        assert_eq!(r.status(), 403);
        let ok = c.get(format!("http://127.0.0.1:{port}/overlay")).header("host", format!("localhost:{port}")).send().await.unwrap();
        assert_eq!(ok.status(), 200);
        let tiktok = c.get(format!("http://127.0.0.1:{port}/overlay")).header("host", format!("localtest.me:{port}")).send().await.unwrap();
        assert_eq!(tiktok.status(), 200);
        let sub = c.get(format!("http://127.0.0.1:{port}/overlay")).header("host", format!("x.localtest.me:{port}")).send().await.unwrap();
        assert_eq!(sub.status(), 403);
    }

    #[test]
    fn port_80_allows_bare_names() {
        assert!(host_allowed(Some("localtest.me"), 80));
        assert!(!host_allowed(Some("localtest.me"), 7878));
        assert!(origin_allowed(Some("http://localtest.me"), 80));
        assert!(origin_allowed(Some("http://localtest.me:7878"), 7878));
        assert!(!origin_allowed(Some("http://localtest.me"), 7878));
    }

    #[tokio::test]
    async fn spotify_callback_uses_handler() {
        let (_h, port, _sd) = boot().await;
        let r = reqwest::get(format!("http://127.0.0.1:{port}/spotify/callback?code=abc&state=s")).await.unwrap();
        assert!(r.text().await.unwrap().contains("Spotify is not set up"));
    }

    #[tokio::test]
    async fn nowplaying_live_position_advances_and_caps_at_duration() {
        use crate::model::{NowPlaying, Source, Track};
        let (h, port, _sd) = boot().await;
        let url = format!("http://127.0.0.1:{port}/api/nowplaying");
        for position_ms in [199000, 200100] {
            h.modify(|s| s.now_playing = Some(NowPlaying {
                track: Track { title: "Song".into(), artist: "Artist".into(), duration_ms: Some(200000), ..Default::default() },
                position_ms, sampled_at: crate::playback::system::now_unix_ms() - 5000,
                is_playing: true, source: Source::System,
            }));
            let json = reqwest::get(&url).await.unwrap().json::<serde_json::Value>().await.unwrap();
            assert_eq!(json["isPlaying"], true);
            assert_eq!(json["positionMs"], json["durationMs"]);
            assert_eq!(json["durationMs"], 200000);
        }
        h.modify(|s| {
            let np = s.now_playing.as_mut().unwrap();
            np.position_ms = 1000;
            np.track.duration_ms = None;
        });
        let json = reqwest::get(&url).await.unwrap().json::<serde_json::Value>().await.unwrap();
        assert!(json["positionMs"].as_u64().unwrap() >= 6000);
        assert!(json["durationMs"].is_null());
    }

    fn synced_snapshot() -> Snapshot {
        use crate::lyrics::LyricsStatus;
        use crate::model::{LyricLine, LyricsResult, NowPlaying, Source, Track};
        Snapshot {
            now_playing: Some(NowPlaying {
                track: Track::default(), position_ms: 0, sampled_at: 10000,
                is_playing: true, source: Source::System,
            }),
            lyrics: LyricsStatus::Ready(LyricsResult::Synced(vec![
                LyricLine { time_ms: 1000, text: "First".into(), words: vec![] },
                LyricLine { time_ms: 2000, text: " Second\n line\t here ".into(), words: vec![] },
            ])),
            ..Default::default()
        }
    }

    #[test]
    fn current_line_follows_playback_and_offsets() {
        let mut s = synced_snapshot();
        assert_eq!(current_line(&s, 10999), "");
        assert_eq!(current_line(&s, 11000), "First");
        assert_eq!(current_line(&s, 11500), "First");
        assert_eq!(current_line(&s, 12000), "Second line here");
        // A future clock sample must not move playback backwards.
        s.now_playing.as_mut().unwrap().position_ms = 1000;
        assert_eq!(current_line(&s, 9000), "First");
        s.now_playing.as_mut().unwrap().is_playing = false;
        assert_eq!(current_line(&s, 99999), "First");
        s.track_offset_ms = 1000;
        assert_eq!(current_line(&s, 10000), "Second line here");
        s.track_offset_ms = 0;
        s.global_offset_ms = 1000;
        assert_eq!(current_line(&s, 10000), "Second line here");
        s.track_offset_ms = -10000;
        assert_eq!(current_line(&s, 10000), "");
        if let crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::Synced(lines)) = &mut s.lyrics {
            lines[0].time_ms = 0;
        }
        assert_eq!(current_line(&s, 10000), "");
        s.now_playing.as_mut().unwrap().position_ms = u64::MAX;
        s.now_playing.as_mut().unwrap().is_playing = true;
        s.global_offset_ms = i32::MAX;
        s.track_offset_ms = i32::MAX;
        assert_eq!(current_line(&s, i64::MAX), "Second line here");
    }

    #[test]
    fn current_line_at_zero_waits_for_negative_offsets() {
        let mut s = synced_snapshot();
        if let crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::Synced(lines)) = &mut s.lyrics {
            lines[0].time_ms = 0;
        }
        for (global, track) in [(-100, 0), (0, -100), (50, -150)] {
            s.global_offset_ms = global;
            s.track_offset_ms = track;
            assert_eq!(current_line(&s, 10000), "");
            assert_eq!(current_line(&s, 10099), "");
            assert_eq!(current_line(&s, 10100), "First");
        }
    }

    #[test]
    fn current_line_requires_visible_synced_lyrics_and_a_track() {
        use crate::lyrics::LyricsStatus;
        use crate::model::LyricsResult;
        let mut s = synced_snapshot();
        s.lyrics_hidden = true;
        assert_eq!(current_line(&s, 12000), "");
        s.lyrics_hidden = false;
        s.now_playing = None;
        assert_eq!(current_line(&s, 12000), "");
        for lyrics in [
            LyricsStatus::Loading, LyricsStatus::Error,
            LyricsStatus::Ready(LyricsResult::PlainOnly("Plain".into())),
            LyricsStatus::Ready(LyricsResult::Instrumental),
            LyricsStatus::Ready(LyricsResult::NotFound),
            LyricsStatus::Ready(LyricsResult::Synced(vec![])),
        ] {
            let s = Snapshot { lyrics, ..synced_snapshot() };
            assert_eq!(current_line(&s, 12000), "");
        }
    }

    #[tokio::test]
    async fn currentline_text_is_uncached_utf8_and_guarded() {
        let (hub, port, _sd) = boot().await;
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/currentline.txt");
        let response = client.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.text().await.unwrap(), "");
        let mut snapshot = synced_snapshot();
        let np = snapshot.now_playing.as_mut().unwrap();
        np.is_playing = false;
        np.position_ms = 2000;
        hub.modify(|s| *s = snapshot);
        let response = client.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.headers()["content-type"], "text/plain; charset=utf-8");
        assert!(!response.headers().contains_key("access-control-allow-origin"));
        assert_eq!(response.text().await.unwrap(), "Second line here");
        let response = client.get(&url).header("host", "evil.example").send().await.unwrap();
        assert_eq!(response.status(), 403);
        hub.modify(|s| s.now_playing = None);
        assert_eq!(client.get(&url).send().await.unwrap().text().await.unwrap(), "");
    }

    #[test]
    fn now_playing_text_is_one_readable_line() {
        for (artist, title, expected) in [
            ("", "Title", "Title"), ("  ", "Title", "Title"),
            ("Artist", "Title", "Artist - Title"),
            (" A\t B ", " Song\r\n title ", "A B - Song title"),
            ("Artist", " \n ", ""),
        ] {
            let track = crate::model::Track { title: title.into(), artist: artist.into(), ..Default::default() };
            assert_eq!(now_playing_line(&track), expected);
        }
    }

    #[tokio::test]
    async fn nowplaying_text_without_artist() {
        let (hub, port, _sd) = boot().await;
        hub.modify(|s| s.now_playing = Some(crate::model::NowPlaying {
            track: crate::model::Track { title: "Song\nTitle".into(), ..Default::default() },
            position_ms: 0, sampled_at: 0, is_playing: false, source: crate::model::Source::System,
        }));
        let response = reqwest::get(format!("http://127.0.0.1:{port}/nowplaying.txt")).await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.text().await.unwrap(), "Song Title");
    }

    #[tokio::test]
    async fn nowplaying_endpoints_are_uncached_utf8_and_guarded() {
        use crate::model::{NowPlaying, Source, Track};
        let (h, port, _sd) = boot().await;
        let c = reqwest::Client::new();
        let base = format!("http://127.0.0.1:{port}");
        for path in ["/nowplaying.txt", "/api/nowplaying"] {
            let r = c.get(format!("{base}{path}")).send().await.unwrap();
            assert_eq!(r.status(), 200);
            assert_eq!(r.headers()["cache-control"], "no-store");
            assert_eq!(r.text().await.unwrap(), if path.ends_with(".txt") { "" } else { "null" });
            let r = c.get(format!("{base}{path}")).header("host", "evil.example").send().await.unwrap();
            assert_eq!(r.status(), 403);
        }
        h.modify(|s| s.now_playing = Some(NowPlaying {
            track: Track { title: "夜に駆ける".into(), artist: "A".into(), album: Some("Album".into()), duration_ms: Some(200000), art_url: None },
            position_ms: 12000, sampled_at: 0, is_playing: false, source: Source::System,
        }));
        let r = c.get(format!("{base}/nowplaying.txt")).send().await.unwrap();
        assert_eq!(r.headers()["content-type"], "text/plain; charset=utf-8");
        assert_eq!(r.text().await.unwrap(), "A - 夜に駆ける");
        let r = c.get(format!("{base}/api/nowplaying")).send().await.unwrap();
        assert_eq!(r.headers()["content-type"], "application/json");
        assert_eq!(r.json::<serde_json::Value>().await.unwrap(), serde_json::json!({
            "title": "夜に駆ける", "artist": "A", "album": "Album", "isPlaying": false,
            "positionMs": 12000, "durationMs": 200000,
        }));
    }
}
