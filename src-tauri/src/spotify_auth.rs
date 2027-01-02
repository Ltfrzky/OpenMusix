//! Spotify PKCE auth (no client secret). Refresh token lives in Windows Credential Manager.
use crate::server::OAuthCallback;
use base64::Engine;
use rand::Rng;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, watch};
use url::Url;

pub const SCOPES: &str = "user-read-currently-playing user-read-playback-state";
const AUTHORIZE: &str = "https://accounts.spotify.com/authorize";
const TOKEN: &str = "https://accounts.spotify.com/api/token";
const KEYRING_SERVICE: &str = "OpenMusix";
const KEYRING_USER: &str = "spotify-refresh-token";

pub fn pkce_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn new_verifier() -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::rng();
    (0..64).map(|_| CHARS[rng.random_range(0..CHARS.len())] as char).collect()
}

pub fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}/spotify/callback")
}

pub fn authorize_url(client_id: &str, port: u16, challenge: &str, state: &str) -> Url {
    let mut u = Url::parse(AUTHORIZE).expect("static url");
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect_uri(port))
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", challenge)
        .append_pair("scope", SCOPES)
        .append_pair("state", state);
    u
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Spotify is not connected")]
    NotConnected,
    #[error("Spotify access was revoked; connect again")]
    Revoked,
    #[error("Spotify auth failed: {0}")]
    Other(String),
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

struct Pending {
    verifier: String,
    state: String,
    client_id: String,
    port: u16,
    created: Instant,
}

struct Access {
    token: String,
    expires_at: Instant,
}

pub struct SpotifyAuth {
    generation: Mutex<u64>,
    keyring_user: String,
    http: reqwest::Client,
    #[cfg(test)]
    token_url: String,
    pending: Mutex<Option<Pending>>,
    access: Mutex<Option<Access>>,
    connected: watch::Sender<bool>,
    /// Set when Spotify rejects the saved login, until the user starts over.
    revoked: AtomicBool,
    failures: broadcast::Sender<String>,
}

fn keyring_entry_for(user: &str) -> Result<keyring::Entry, AuthError> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| AuthError::Other(e.to_string()))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn page(title: &str, body: &str) -> String {
    let (title, body) = (escape(title), escape(body));
    format!(
        "<!doctype html><meta charset=utf-8><title>OpenMusix</title>\
         <body style=\"font:15px system-ui;background:#101114;color:#ededef;display:grid;place-items:center;height:100vh;margin:0\">\
         <div style=\"text-align:center\"><h1 style=\"font-size:20px\">{title}</h1><p style=\"color:#a8a9af\">{body}</p></div>"
    )
}

impl SpotifyAuth {
    pub fn new() -> Self {
        Self::with_keyring_user(KEYRING_USER)
    }

    /// Separate credential slot (tests use their own so the real token is never touched).
    pub fn with_keyring_user(user: &str) -> Self {
        let connected = keyring_entry_for(user).and_then(|e| e.get_password().map_err(|e| AuthError::Other(e.to_string()))).is_ok();
        Self {
            generation: Mutex::new(0),
            keyring_user: user.to_string(),
            http: reqwest::Client::builder().timeout(Duration::from_secs(10)).build().expect("http client"),
            #[cfg(test)]
            token_url: TOKEN.into(),
            pending: Mutex::new(None),
            access: Mutex::new(None),
            connected: watch::Sender::new(connected),
            revoked: AtomicBool::new(false),
            failures: broadcast::Sender::new(4),
        }
    }

    fn keyring_entry(&self) -> Result<keyring::Entry, AuthError> {
        keyring_entry_for(&self.keyring_user)
    }

    #[cfg(test)]
    pub fn force_connected(&self) {
        self.connected.send_replace(true);
    }

    /// Why pending logins failed, in words fit for the panel.
    pub fn watch_failures(&self) -> broadcast::Receiver<String> {
        self.failures.subscribe()
    }

    pub fn has_pending(&self) -> bool {
        self.pending.lock().unwrap().is_some()
    }

    pub fn is_connected(&self) -> bool {
        *self.connected.borrow()
    }

    pub fn is_revoked(&self) -> bool {
        self.revoked.load(Ordering::Relaxed)
    }

    pub fn watch_connected(&self) -> watch::Receiver<bool> {
        self.connected.subscribe()
    }

    /// Start a login; returns the URL to open in the browser.
    pub fn begin(&self, client_id: &str, port: u16) -> Url {
        // A new login also supersedes callbacks and polls from the previous session.
        let mut generation = self.generation();
        *generation += 1;
        self.revoked.store(false, Ordering::Relaxed);
        let verifier = new_verifier();
        let state = new_verifier()[..24].to_string();
        let url = authorize_url(client_id, port, &pkce_challenge(&verifier), &state);
        *self.pending.lock().unwrap() =
            Some(Pending { verifier, state, client_id: client_id.to_string(), port, created: Instant::now() });
        url
    }

    pub fn disconnect(&self) -> u64 {
        let mut generation = self.generation.lock().unwrap();
        *generation += 1;
        self.revoked.store(false, Ordering::Relaxed);
        self.disconnect_inner();
        *generation
    }

    fn disconnect_inner(&self) {
        *self.pending.lock().unwrap() = None;
        if let Ok(e) = self.keyring_entry() {
            let _ = e.delete_credential();
        }
        *self.access.lock().unwrap() = None;
        self.connected.send_replace(false);
    }

    pub(crate) fn generation(&self) -> std::sync::MutexGuard<'_, u64> {
        self.generation.lock().unwrap()
    }

    pub(crate) fn disconnect_generation(&self, expected: u64) {
        let mut generation = self.generation();
        if *generation == expected {
            *generation += 1;
            self.disconnect_inner();
        }
    }

    /// Disconnect because Spotify rejected the refresh token, unless that session is already gone.
    fn disconnect_revoked(&self, expected: u64) {
        let mut generation = self.generation();
        if *generation == expected {
            *generation += 1;
            // Before disconnecting: the panel reads this as soon as it hears of the disconnect.
            self.revoked.store(true, Ordering::Relaxed);
            self.disconnect_inner();
        }
    }

    async fn token_request(&self, form: &[(&str, &str)]) -> Result<TokenResponse, AuthError> {
        #[cfg(not(test))]
        let endpoint = TOKEN;
        #[cfg(test)]
        let endpoint = &self.token_url;
        let resp = self.http.post(endpoint).form(form).send().await.map_err(|e| AuthError::Other(e.to_string()))?;
        if resp.status().is_success() {
            return resp.json().await.map_err(|e| AuthError::Other(e.to_string()));
        }
        let text = resp.text().await.unwrap_or_default();
        if text.contains("invalid_grant") {
            return Err(AuthError::Revoked);
        }
        Err(AuthError::Other(text))
    }

    fn store(&self, t: TokenResponse, expected: u64, login: bool) -> Result<String, AuthError> {
        let generation = self.generation();
        if *generation != expected { return Err(AuthError::NotConnected); }
        if let Some(r) = &t.refresh_token {
            self.keyring_entry()?.set_password(r).map_err(|e| AuthError::Other(e.to_string()))?;
        }
        *self.access.lock().unwrap() =
            Some(Access { token: t.access_token.clone(), expires_at: Instant::now() + Duration::from_secs(t.expires_in) });
        if login {
            self.revoked.store(false, Ordering::Relaxed);
            self.connected.send_replace(true);
        }
        Ok(t.access_token)
    }

    /// Tell the panel a login failed, unless a newer login or a disconnect superseded it.
    fn report_failure(&self, expected: u64, reason: &str) {
        let generation = self.generation();
        if *generation == expected { let _ = self.failures.send(reason.to_string()); }
    }

    /// Cached access token, refreshed 60 s before expiry. A revoked grant disconnects.
    pub async fn access_token(&self, client_id: &str) -> Result<String, AuthError> {
        let expected = *self.generation();
        if let Some(a) = self.access.lock().unwrap().as_ref()
            && a.expires_at > Instant::now() + Duration::from_secs(60) {
                return Ok(a.token.clone());
            }
        let refresh = self.keyring_entry()?.get_password().map_err(|_| AuthError::NotConnected)?;
        let form = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", client_id)];
        match self.token_request(&form).await {
            Ok(t) => self.store(t, expected, false),
            Err(AuthError::Revoked) => {
                self.disconnect_revoked(expected);
                Err(AuthError::Revoked)
            }
            Err(e) => Err(e),
        }
    }

    /// Forget the cached access token (after a 401).
    pub fn invalidate(&self, expected: u64) {
        let generation = self.generation();
        if *generation == expected { *self.access.lock().unwrap() = None; }
    }

    pub(crate) async fn finish(&self, code: Option<String>, state: Option<String>, error: Option<String>) -> String {
        // Peek before taking: a forged callback (wrong state) must not cancel the real login.
        let (p, expected) = {
            let generation = self.generation();
            let mut guard = self.pending.lock().unwrap();
            match guard.as_ref() {
                None => return page("Link expired", "Start Connect Spotify again from OpenMusix."),
                Some(p) if p.created.elapsed() >= Duration::from_secs(600) => {
                    *guard = None;
                    return page("Link expired", "Start Connect Spotify again from OpenMusix.");
                }
                Some(p) if state.as_deref() != Some(p.state.as_str()) => {
                    return page("Something didn't match", "Start Connect Spotify again from OpenMusix.");
                }
                Some(_) => (guard.take().expect("checked above"), *generation),
            }
        };
        if let Some(e) = error {
            self.report_failure(expected, if e == "access_denied" {
                "Access was denied on Spotify's page."
            } else {
                "Spotify reported an error."
            });
            return page("Spotify was not connected", &format!("Spotify said: {e}. You can close this tab."));
        }
        let Some(code) = code else {
            self.report_failure(expected, "Spotify returned no authorization code.");
            return page("Spotify was not connected", "No authorization code was returned.");
        };
        let redirect = redirect_uri(p.port);
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("client_id", p.client_id.as_str()),
            ("code_verifier", p.verifier.as_str()),
        ];
        // The panel gets a fixed sentence: errors here can carry the token endpoint's reply.
        let (error, reason) = match self.token_request(&form).await {
            Err(e) => (e, "The sign-in could not be completed. Check the Client ID and your connection."),
            Ok(t) => match self.store(t, expected, true) {
                Ok(_) => return page("Spotify connected", "You can close this tab and go back to OpenMusix."),
                Err(e) => (e, "The login could not be saved to your system's credential store."),
            },
        };
        self.report_failure(expected, reason);
        page("Spotify was not connected", &error.to_string())
    }
}

impl Default for SpotifyAuth {
    fn default() -> Self {
        Self::new()
    }
}

impl OAuthCallback for SpotifyAuth {
    fn handle<'a>(
        &'a self,
        code: Option<String>,
        state: Option<String>,
        error: Option<String>,
    ) -> Pin<Box<dyn Future<Output = String> + Send + 'a>> {
        Box::pin(self.finish(code, state, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test] async fn disconnect_rejects_in_flight_login_and_pending_callback() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({"access_token":"late", "expires_in":3600}))
            .set_delay(Duration::from_millis(100))).mount(&server).await;
        let mut auth = SpotifyAuth::with_keyring_user("test-disconnect-login");
        auth.token_url = server.uri();
        let auth = std::sync::Arc::new(auth);
        let url = auth.begin("cid", 7878);
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
        let task_auth = auth.clone();
        let task = tokio::spawn(async move { task_auth.finish(Some("code".into()), Some(state), None).await });
        tokio::time::timeout(Duration::from_secs(2), async {
            while server.received_requests().await.unwrap().is_empty() { tokio::task::yield_now().await; }
        }).await.unwrap();
        auth.disconnect();
        assert!(task.await.unwrap().contains("not connected"));
        assert!(!auth.is_connected());
        assert!(auth.access.lock().unwrap().is_none());
        auth.begin("cid", 7878);
        auth.disconnect();
        assert!(!auth.has_pending());
        assert!(auth.finish(Some("code".into()), None, None).await.contains("Link expired"));
    }

    #[test] fn disconnect_rejects_late_refresh_and_revocation() {
        let auth = SpotifyAuth::with_keyring_user("test-disconnect-refresh");
        let old = *auth.generation();
        auth.disconnect();
        for login in [false, true] {
            assert!(matches!(auth.store(TokenResponse { access_token: "late".into(), expires_in: 3600,
                refresh_token: Some("must not be stored".into()) }, old, login), Err(AuthError::NotConnected)));
        }
        auth.force_connected();
        auth.disconnect_generation(old);
        assert!(auth.is_connected(), "an old revocation cannot disconnect a newer session");
        assert!(auth.access.lock().unwrap().is_none());
    }
    #[test] fn rfc7636_vector() {
        assert_eq!(pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
    #[test] fn verifier_shape() {
        let v = new_verifier();
        assert_eq!(v.len(), 64);
        assert!(v.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
        assert_ne!(v, new_verifier());
    }
    #[tokio::test] async fn callback_page_escapes_html() {
        let a = SpotifyAuth::with_keyring_user("test-escape");
        let url = a.begin("cid", 7878);
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
        let html = a.finish(None, Some(state), Some("<script>alert(1)</script>".into())).await;
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }
    #[tokio::test] async fn bogus_state_keeps_pending_login() {
        let a = SpotifyAuth::with_keyring_user("test-state");
        a.begin("cid", 7878);
        let html = a.finish(Some("code".into()), Some("wrong".into()), None).await;
        assert!(html.contains("match"));
        assert!(a.has_pending(), "a forged callback must not cancel the real login");
    }

    /// An auth whose token endpoint is a mock, serving its callback on a real local server.
    struct Callback {
        auth: std::sync::Arc<SpotifyAuth>,
        failures: tokio::sync::broadcast::Receiver<String>,
        token: wiremock::MockServer,
        port: u16,
        state: String,
        _server: crate::server::Shutdown,
    }

    async fn callback(user: &str, response: wiremock::ResponseTemplate) -> Callback {
        use wiremock::{Mock, MockServer, matchers::method};
        let token = MockServer::start().await;
        Mock::given(method("POST")).respond_with(response).mount(&token).await;
        let mut auth = SpotifyAuth::with_keyring_user(user);
        auth.token_url = token.uri();
        let auth = std::sync::Arc::new(auth);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = crate::server::start_on(listener, std::sync::Arc::new(crate::hub::Hub::new(Default::default())), auth.clone());
        let failures = auth.watch_failures();
        let url = auth.begin("cid", port);
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
        Callback { auth, failures, token, port, state, _server: server }
    }

    impl Callback {
        async fn get(&self, query: &str) -> String {
            let url = format!("http://127.0.0.1:{}/spotify/callback?{query}", self.port);
            reqwest::get(url).await.unwrap().text().await.unwrap()
        }
    }

    fn ok_token(refresh: Option<&str>) -> wiremock::ResponseTemplate {
        wiremock::ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({"access_token":"access", "expires_in":3600, "refresh_token":refresh}))
    }

    #[tokio::test] async fn denied_login_is_reported_once() {
        let mut c = callback("test-denied", ok_token(None)).await;
        let query = format!("error=access_denied&state={}", c.state);
        assert!(c.get(&query).await.contains("not connected"));
        assert!(c.failures.try_recv().unwrap().contains("denied"));
        assert!(!c.auth.has_pending());
        assert!(c.get(&query).await.contains("Link expired"));
        assert!(c.failures.try_recv().is_err());
    }

    #[tokio::test] async fn missing_code_and_other_errors_are_reported() {
        let mut c = callback("test-no-code", ok_token(None)).await;
        c.get(&format!("state={}", c.state)).await;
        assert!(c.failures.try_recv().unwrap().contains("authorization code"));
        let url = c.auth.begin("cid", c.port);
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
        c.get(&format!("error=server_error&state={state}")).await;
        assert!(c.failures.try_recv().unwrap().contains("reported an error"));
    }

    #[tokio::test] async fn failed_exchange_is_reported_without_the_response_body() {
        for (user, body) in [("test-exchange", "secret-body"), ("test-exchange-grant", "invalid_grant secret-body")] {
            let mut c = callback(user, wiremock::ResponseTemplate::new(400).set_body_string(body)).await;
            c.get(&format!("code=secret-code&state={}", c.state)).await;
            let reason = c.failures.try_recv().unwrap();
            assert!(reason.contains("Client ID"), "{reason}");
            assert!(!reason.contains("secret"), "{reason}");
            assert!(!c.auth.is_connected());
        }
    }

    #[tokio::test] async fn forged_or_missing_state_changes_nothing() {
        let mut c = callback("test-forged", ok_token(None)).await;
        for query in ["error=access_denied", "error=access_denied&state=wrong", "code=x&state=wrong", "code=x", ""] {
            assert!(c.get(query).await.contains("match"), "{query}");
        }
        assert!(c.auth.has_pending());
        assert!(c.failures.try_recv().is_err());
        assert!(c.token.received_requests().await.unwrap().is_empty());
        c.auth.disconnect();
        c.get(&format!("error=access_denied&state={}", c.state)).await;
        assert!(c.failures.try_recv().is_err(), "no pending login, no event");
    }

    #[tokio::test] async fn superseded_attempt_is_not_reported() {
        for (user, disconnect) in [("test-superseded-begin", false), ("test-superseded-disconnect", true)] {
            let response = wiremock::ResponseTemplate::new(500).set_delay(Duration::from_millis(200));
            let mut c = callback(user, response).await;
            let query = format!("code=x&state={}", c.state);
            tokio::join!(c.get(&query), async {
                tokio::time::timeout(Duration::from_secs(2), async {
                    while c.token.received_requests().await.unwrap().is_empty() { tokio::task::yield_now().await; }
                }).await.unwrap();
                if disconnect { c.auth.disconnect(); } else { c.auth.begin("cid", c.port); }
            });
            assert!(c.failures.try_recv().is_err());
        }
    }

    #[tokio::test] async fn successful_login_reports_no_failure() {
        let mut c = callback("test-success", ok_token(None)).await;
        assert!(c.get(&format!("code=x&state={}", c.state)).await.contains("Spotify connected"));
        assert!(c.auth.is_connected());
        assert!(c.failures.try_recv().is_err());
    }

    // Needs a stored refresh token, and only Windows CI is sure to have a credential store.
    #[cfg(windows)]
    #[tokio::test] async fn only_a_rejected_refresh_flags_the_session_as_revoked() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};
        let server = MockServer::start().await;
        let mut auth = SpotifyAuth::with_keyring_user("test-revoked");
        auth.token_url = server.uri();
        let auth = std::sync::Arc::new(auth);
        let connect = || {
            auth.keyring_entry().unwrap().set_password("refresh").unwrap();
            auth.force_connected();
        };
        let reply = async |response: ResponseTemplate| {
            server.reset().await;
            Mock::given(method("POST")).respond_with(response).mount(&server).await;
        };
        let rejected = || ResponseTemplate::new(400).set_body_string(r#"{"error":"invalid_grant"}"#);
        assert!(!auth.is_revoked(), "a fresh start is not a revocation");

        connect();
        reply(ResponseTemplate::new(500)).await;
        assert!(matches!(auth.access_token("cid").await, Err(AuthError::Other(_))));
        assert!(auth.is_connected() && !auth.is_revoked());

        reply(rejected()).await;
        assert!(matches!(auth.access_token("cid").await, Err(AuthError::Revoked)));
        assert!(!auth.is_connected() && auth.is_revoked());

        auth.begin("cid", 7878);
        assert!(!auth.is_revoked(), "a new login clears it");

        connect();
        assert!(auth.access_token("cid").await.is_err());
        auth.disconnect();
        assert!(!auth.is_revoked(), "Disconnect clears it");

        connect();
        assert!(auth.access_token("cid").await.is_err());
        let current = *auth.generation();
        auth.store(TokenResponse { access_token: "new".into(), expires_in: 3600, refresh_token: None }, current, true).unwrap();
        assert!(!auth.is_revoked(), "a successful login clears it");

        auth.disconnect();
        connect();
        reply(rejected().set_delay(Duration::from_millis(200))).await;
        let task_auth = auth.clone();
        let task = tokio::spawn(async move { task_auth.access_token("cid").await });
        tokio::time::timeout(Duration::from_secs(2), async {
            while server.received_requests().await.unwrap().is_empty() { tokio::task::yield_now().await; }
        }).await.unwrap();
        auth.begin("cid", 7878);
        assert!(matches!(task.await.unwrap(), Err(AuthError::Revoked)));
        assert!(!auth.is_revoked(), "a late reply for an older session is ignored");
        auth.disconnect();
    }

    /// Credential Manager rejects secrets over 2560 bytes, which stands in for a failed store.
    #[cfg(windows)]
    #[tokio::test] async fn failed_credential_store_is_reported() {
        let mut c = callback("test-store-failure", ok_token(Some(&"r".repeat(5000)))).await;
        c.get(&format!("code=x&state={}", c.state)).await;
        assert!(c.failures.try_recv().unwrap().contains("could not be saved"));
        assert!(!c.auth.is_connected());
    }
    #[test] fn authorize_url_uses_loopback_ip() {
        let u = authorize_url("cid", 7878, "ch", "st");
        let s = u.as_str();
        assert!(s.starts_with("https://accounts.spotify.com/authorize?"));
        assert!(s.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A7878%2Fspotify%2Fcallback"));
        assert!(s.contains("code_challenge_method=S256"));
        assert!(s.contains("response_type=code"));
        assert!(s.contains("scope=user-read-currently-playing+user-read-playback-state"));
    }
}
