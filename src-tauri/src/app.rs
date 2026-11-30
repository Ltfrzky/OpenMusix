//! Shared app context and the playback → lyrics → hub pipeline.
use crate::commands::project_settings;
use crate::hub::Hub;
use crate::lyrics::{LyricsService, LyricsStatus};
use crate::normalize::track_key;
use crate::playback::{merger::merge, PlaybackEvent, SourceSnapshot};
use crate::roman::packs::PackManager;
use crate::roman::{apply_roman, roman_input, Romanizer};
use crate::server::{start_server, OAuthCallback, ServerStatus, Shutdown};
use crate::settings::SettingsStore;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, watch, Mutex, Notify};

pub struct AppCtx {
    pub settings: SettingsStore,
    pub hub: Arc<Hub>,
    pub lyrics: Arc<LyricsService>,
    pub server: Mutex<(ServerStatus, Option<Shutdown>)>,
    pub oauth: Arc<dyn OAuthCallback>,
    pub spotify: Arc<crate::spotify_auth::SpotifyAuth>,
    pub playback_tx: mpsc::Sender<PlaybackEvent>,
    /// Whether Spotify data is on screen; read by the Spotify poller for its cadence.
    pub spotify_used: watch::Sender<bool>,
    /// Poked whenever the OS media source reports a change so Spotify re-polls at once.
    pub system_changed: Arc<Notify>,
    pub roman: Arc<Romanizer>,
    pub packs: Arc<PackManager>,
}

impl AppCtx {
    /// Re-project settings into the hub (mode, styles, offsets, flags).
    pub fn sync_settings(&self) {
        self.settings.with_current(|s| {
            self.hub.set_api_token(s.api_token.clone());
            self.hub.modify(|snap| project_settings(s, snap));
        });
    }

    /// Recompute romanization for what the hub shows now. The original lyrics are already on screen;
    /// the result is dropped if the track or lines changed meanwhile.
    pub fn refresh_roman(self: &Arc<Self>) {
        let snap = self.hub.current();
        let key = snap.track_key.clone();
        let Some(input) = roman_input(&snap) else {
            self.hub.modify(|s| {
                s.roman = None;
                s.roman_missing.clear();
            });
            return;
        };
        let ctx = self.clone();
        tauri::async_runtime::spawn(async move {
            let roman = ctx.roman.clone();
            let lines = input.clone();
            let Ok(out) = tokio::task::spawn_blocking(move || {
                let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
                roman.romanize(&refs)
            })
            .await
            else {
                return;
            };
            ctx.hub.modify(|s| {
                apply_roman(s, &key, &input, out);
            });
        });
    }

    /// (Re)start the overlay server on the configured port and broadcast its status.
    pub async fn restart_server(&self, app: &AppHandle) -> ServerStatus {
        let mut guard = self.server.lock().await;
        let status = self.rebind(&mut guard).await;
        let _ = app.emit("server-status", &status);
        status
    }

    /// Rebind while the caller holds the server lock, including any settings rollback.
    pub(crate) async fn rebind(&self, guard: &mut (ServerStatus, Option<Shutdown>)) -> ServerStatus {
        self.rebind_on_port(guard, self.settings.get().port).await
    }

    pub(crate) async fn rebind_on_port(&self, guard: &mut (ServerStatus, Option<Shutdown>), port: u16) -> ServerStatus {
        guard.1.take(); // dropping the Shutdown stops the old listener
        // Give the OS a moment to release the old socket before rebinding the same port.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (status, sd) = start_server(port, self.hub.clone(), self.oauth.clone()).await;
        *guard = (status.clone(), sd);
        status
    }
}

const DURATION_TOLERANCE_MS: u64 = 3000;
/// Backoff between lyrics retries after a network error (Wi-Fi not up yet, LRCLIB timeout).
const RETRY_DELAYS: [Duration; 3] = [Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(45)];
/// Bounded, slower recovery checks after publishing Lyrics offline.
const ERROR_RECHECK: Duration = Duration::from_secs(60);
const ERROR_RECHECK_LIMIT: usize = 20;

/// Whether the playing track needs a (new) lyrics lookup: a new track, or the same track
/// whose duration just became known or changed beyond the guard (late GSMTC/Spotify data).
pub fn needs_resolve(prev: Option<&(String, Option<u64>)>, key: &str, dur: Option<u64>) -> bool {
    match prev {
        None => true,
        Some((k, d)) => {
            k != key
                || match (d, dur) {
                    (None, Some(_)) => true,
                    (Some(a), Some(b)) => a.abs_diff(b) > DURATION_TOLERANCE_MS,
                    _ => false,
                }
        }
    }
}

/// Consume playback events forever, keeping the hub's now-playing and lyrics current.
pub async fn run_pipeline(ctx: Arc<AppCtx>, rx: mpsc::Receiver<PlaybackEvent>) {
    run_pipeline_with_delays(ctx, rx, &RETRY_DELAYS, ERROR_RECHECK, ERROR_RECHECK_LIMIT).await;
}

async fn run_pipeline_with_delays(
    ctx: Arc<AppCtx>,
    mut rx: mpsc::Receiver<PlaybackEvent>,
    retry_delays: &'static [Duration],
    error_recheck: Duration,
    error_recheck_limit: usize,
) {
    let mut win: Option<SourceSnapshot> = None;
    let mut sp: Option<SourceSnapshot> = None;
    let mut sp_generation = 0;
    let mut resolved: Option<(String, Option<u64>)> = None;
    // Bumped for every lookup; a lookup may publish only while it is still the latest.
    let generation = Arc::new(AtomicU64::new(0));
    while let Some(ev) = rx.recv().await {
        let mut reload_key = None;
        let auth_generation = ctx.spotify.generation();
        if sp_generation != *auth_generation { sp = None; }
        match ev {
            PlaybackEvent::System(s) => {
                win = s;
                ctx.system_changed.notify_one();
            }
            PlaybackEvent::Spotify { generation, snapshot } => {
                if generation != *auth_generation { continue; }
                sp_generation = generation;
                sp = snapshot;
            }
            PlaybackEvent::ReloadLyrics { track_key } => reload_key = Some(track_key),
        }
        let merged = merge(win.as_ref(), sp.as_ref());
        let _ = ctx.spotify_used.send(merged.spotify_used);
        let key = merged.now.as_ref().map(|n| track_key(&n.track));
        let duration = merged.now.as_ref().and_then(|n| n.track.duration_ms);
        let reload = reload_key.is_some() && reload_key == key;
        let lookup = match &key {
            Some(k) => reload || needs_resolve(resolved.as_ref(), k, duration),
            None => false,
        };
        if key.is_none() {
            resolved = None;
        }
        // Invalidate before changing the snapshot, including transitions to idle.
        let my_gen = if lookup || ctx.hub.current().track_key != key {
            generation.fetch_add(1, Ordering::SeqCst) + 1
        } else {
            generation.load(Ordering::SeqCst)
        };
        if reload
            && let Err(e) = ctx.lyrics.invalidate(key.as_deref().expect("reload track")) {
                tracing::warn!("lyrics cache invalidation failed: {e}");
                ctx.hub.modify(|s| s.lyrics = LyricsStatus::Error);
                continue;
            }
        ctx.settings.with_current(|settings| ctx.hub.modify(|snap| {
            snap.now_playing = merged.now.clone();
            if snap.track_key != key || lookup {
                snap.track_key = key.clone();
                snap.lyrics = LyricsStatus::Loading;
                snap.roman = None;
                snap.roman_missing.clear();
            }
            project_settings(settings, snap);
        }));
        drop(auth_generation);
        if lookup {
            let (Some(now), Some(key)) = (merged.now, key) else { continue };
            resolved = Some((key, duration));
            let c = ctx.clone();
            let lyrics = ctx.lyrics.clone();
            let latest = generation.clone();
            tokio::spawn(async move {
                let is_current = || latest.load(Ordering::SeqCst) == my_gen;
                let mut result = lyrics.resolve_until(&now.track, is_current, retry_delays).await;
                let mut rechecks = 0;
                while let Some(status) = result {
                    if !is_current() { return; }
                    let offline = status == LyricsStatus::Error;
                    c.hub.modify(|s| {
                        if is_current() {
                            s.lyrics = status;
                            s.roman = None;
                            s.roman_missing.clear();
                        }
                    });
                    if is_current() { c.refresh_roman(); }
                    if !offline || rechecks == error_recheck_limit { return; }
                    tokio::time::sleep(error_recheck).await;
                    if !is_current() { return; }
                    rechecks += 1;
                    // One attempt per interval; resolve_until also checks the generation after I/O.
                    result = lyrics.resolve_until(&now.track, is_current, &[]).await;
                }
            });
        }
    }
}

/// Mirror every hub change to the control panel as a Tauri event.
pub async fn forward_to_panel(app: AppHandle, hub: Arc<Hub>) {
    let mut rx = hub.subscribe();
    loop {
        let snap = rx.borrow_and_update().clone();
        let _ = app.emit("snapshot", &snap);
        if rx.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn disconnected_session_cannot_publish_queued_playback() {
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), "http://127.0.0.1:9");
        let old = *ctx.spotify.generation();
        let current = ctx.spotify.disconnect();
        let (tx, rx) = mpsc::channel(16);
        tx.send(PlaybackEvent::Spotify { generation: current, snapshot: None }).await.unwrap();
        tx.send(PlaybackEvent::Spotify { generation: old, snapshot: Some(song("Stale")) }).await.unwrap();
        drop(tx);
        run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::ZERO, 0).await;
        assert!(ctx.hub.current().now_playing.is_none());
        ctx.spotify.begin("new-client", 7878);
        let fresh = *ctx.spotify.generation();
        let (tx, rx) = mpsc::channel(16);
        tx.send(PlaybackEvent::Spotify { generation: fresh, snapshot: Some(song("Fresh")) }).await.unwrap();
        tx.send(PlaybackEvent::Spotify { generation: current, snapshot: None }).await.unwrap();
        drop(tx);
        run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::ZERO, 0).await;
        assert_eq!(ctx.hub.current().now_playing.unwrap().track.title, "Fresh");
    }
    fn prev(k: &str, d: Option<u64>) -> (String, Option<u64>) { (k.to_string(), d) }
    #[test] fn first_track_resolves() { assert!(needs_resolve(None, "a|b", None)); }
    #[test] fn same_track_same_duration_does_not() { assert!(!needs_resolve(Some(&prev("a|b", Some(200_000))), "a|b", Some(201_000))); }
    #[test] fn key_change_resolves() { assert!(needs_resolve(Some(&prev("a|b", Some(200_000))), "a|c", Some(200_000))); }
    #[test] fn late_duration_resolves() { assert!(needs_resolve(Some(&prev("a|b", None)), "a|b", Some(200_000))); }
    #[test] fn duration_jump_resolves() { assert!(needs_resolve(Some(&prev("a|b", Some(200_000))), "a|b", Some(262_000))); }
    #[test] fn losing_duration_does_not() { assert!(!needs_resolve(Some(&prev("a|b", Some(200_000))), "a|b", None)); }
    fn test_ctx(root: &std::path::Path, base: &str) -> Arc<AppCtx> {
        let (tx, _) = mpsc::channel(16);
        let roman = Arc::new(Romanizer::new());
        Arc::new(AppCtx {
            settings: SettingsStore::load(root.join("settings.json")),
            hub: Arc::new(Hub::new(Default::default())),
            lyrics: Arc::new(LyricsService::new(root.join("lyrics"), root.join("cache"),
                crate::lyrics::LrclibClient::new(url::Url::parse(base).unwrap()))),
            server: Mutex::new((ServerStatus::Running { port: 7878 }, None)),
            oauth: Arc::new(crate::server::NoSpotify),
            spotify: Arc::new(crate::spotify_auth::SpotifyAuth::with_keyring_user(&format!("reload-test-{}", root.display()))),
            playback_tx: tx,
            spotify_used: watch::channel(false).0,
            system_changed: Arc::new(Notify::new()),
            packs: Arc::new(PackManager::new(root.join("packs"), vec![], roman.clone())),
            roman,
        })
    }

    #[test]
    fn forgetting_current_song_persists_and_broadcasts_cleared_adjustments() {
        let d = tempfile::tempdir().unwrap();
        let ctx = test_ctx(d.path(), "http://127.0.0.1:9");
        ctx.settings.update(|s| {
            s.track_offsets_ms.insert("artist|song".into(), 250);
            s.track_offsets_ms.insert("other|song".into(), -100);
            s.hidden_tracks.push("artist|song".into());
            s.hidden_tracks.push("other|song".into());
        }).unwrap();
        ctx.hub.modify(|s| s.track_key = Some("artist|song".into()));
        ctx.sync_settings();
        let mut rx = ctx.hub.subscribe();
        rx.borrow_and_update();
        let saved = crate::commands::forget_track_inner(&ctx, "artist|song").unwrap();
        assert!(rx.has_changed().unwrap());
        let snap = ctx.hub.current();
        assert_eq!(snap.track_offset_ms, 0);
        assert!(!snap.lyrics_hidden);
        assert_eq!(saved.track_offsets_ms.get("other|song"), Some(&-100));
        assert_eq!(saved.hidden_tracks, ["other|song"]);
        assert_eq!(SettingsStore::load(d.path().join("settings.json")).get(), saved);
        // A normal settings patch after removal must keep it removed.
        ctx.settings.update(|s| *s = crate::commands::apply_patch(s, serde_json::json!({"port":9000})).unwrap()).unwrap();
        assert!(!ctx.settings.get().track_offsets_ms.contains_key("artist|song"));
    }

    #[test]
    fn failed_forget_does_not_publish_or_change_settings() {
        let d = tempfile::tempdir().unwrap();
        let ctx = test_ctx(d.path(), "http://127.0.0.1:9");
        ctx.settings.update(|s| { s.track_offsets_ms.insert("artist|song".into(), 250); }).unwrap();
        ctx.hub.modify(|s| s.track_key = Some("artist|song".into()));
        ctx.sync_settings();
        let before = ctx.settings.get();
        let snapshot = ctx.hub.current();
        std::fs::create_dir(d.path().join("settings.json.tmp")).unwrap();
        assert!(crate::commands::forget_track_inner(&ctx, "artist|song").is_err());
        assert_eq!(ctx.settings.get(), before);
        assert_eq!(ctx.hub.current(), snapshot);
        assert_eq!(SettingsStore::load(d.path().join("settings.json")).get(), before);
    }

    fn song(title: &str) -> SourceSnapshot {
        SourceSnapshot {
            track: crate::model::Track { title: title.into(), artist: "Artist".into(), duration_ms: Some(200_000), ..Default::default() },
            position_ms: 0, sampled_at: 0, is_playing: true,
        }
    }

    async fn wait_for(hub: &Hub, predicate: impl Fn(&crate::hub::Snapshot) -> bool) {
        let mut rx = hub.subscribe();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if predicate(&rx.borrow_and_update()) { return; }
                rx.changed().await.unwrap();
            }
        }).await.expect("pipeline snapshot");
    }

    fn recovered_response() -> wiremock::ResponseTemplate {
        wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id":1, "trackName":"Song", "artistName":"Artist", "duration":200.0,
            "instrumental":false, "syncedLyrics":"[00:01.00]recovered"
        }))
    }

    #[tokio::test]
    async fn reload_after_error_publishes_ready() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
        let server = MockServer::start().await;
        Mock::given(path("/api/get")).respond_with(ResponseTemplate::new(503)).mount(&server).await;
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), &server.uri());
        let (tx, rx) = mpsc::channel(16);
        let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::ZERO, 0));
        tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
        wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Error).await;
        server.reset().await;
        Mock::given(path("/api/get")).respond_with(recovered_response()).expect(1).mount(&server).await;
        tx.send(PlaybackEvent::ReloadLyrics { track_key: "artist|song".into() }).await.unwrap();
        wait_for(&ctx.hub, |s| matches!(s.lyrics, LyricsStatus::Ready(_))).await;
        assert!(matches!(ctx.hub.current().lyrics, LyricsStatus::Ready(crate::model::LyricsResult::Synced(_))));
        drop(tx);
        pipeline.await.unwrap();
    }

    #[tokio::test]
    async fn reload_invalidates_only_current_cache_and_reads_new_local_file() {
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), "http://127.0.0.1:9");
        let now = std::time::SystemTime::now();
        ctx.lyrics.cache.put("artist|song", &crate::model::LyricsResult::NotFound, Some(200_000), now);
        ctx.lyrics.cache.put("other", &crate::model::LyricsResult::NotFound, None, now);
        let (tx, rx) = mpsc::channel(16);
        let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::ZERO, 0));
        tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
        wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Ready(crate::model::LyricsResult::NotFound)).await;
        std::fs::create_dir_all(root.path().join("lyrics")).unwrap();
        std::fs::write(root.path().join("lyrics/Artist - Song.lrc"), "[00:01.00]local").unwrap();
        tx.send(PlaybackEvent::ReloadLyrics { track_key: "artist|song".into() }).await.unwrap();
        wait_for(&ctx.hub, |s| matches!(s.lyrics, LyricsStatus::Ready(crate::model::LyricsResult::Synced(_)))).await;
        assert!(ctx.lyrics.cache.get("artist|song", Some(200_000), now).is_none());
        assert!(ctx.lyrics.cache.get("other", None, now).is_some());
        drop(tx);
        pipeline.await.unwrap();
    }

    #[tokio::test]
    async fn stale_reload_cannot_replace_new_track_or_idle() {
        use wiremock::{Mock, MockServer, matchers::path};
        for idle in [false, true] {
            let server = MockServer::start().await;
            let root = tempfile::tempdir().unwrap();
            let ctx = test_ctx(root.path(), &server.uri());
            ctx.lyrics.cache.put("artist|song", &crate::model::LyricsResult::NotFound, Some(200_000), std::time::SystemTime::now());
            std::fs::create_dir_all(root.path().join("lyrics")).unwrap();
            std::fs::write(root.path().join("lyrics/Artist - Other.lrc"), "[00:01.00]other").unwrap();
            let (tx, rx) = mpsc::channel(16);
            let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::ZERO, 0));
            tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
            wait_for(&ctx.hub, |s| matches!(s.lyrics, LyricsStatus::Ready(_))).await;
            Mock::given(path("/api/get")).respond_with(recovered_response().set_delay(Duration::from_millis(100))).mount(&server).await;
            tx.send(PlaybackEvent::ReloadLyrics { track_key: "artist|song".into() }).await.unwrap();
            wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Loading).await;
            tokio::time::timeout(Duration::from_secs(3), async {
                while server.received_requests().await.unwrap().is_empty() { tokio::task::yield_now().await; }
            }).await.unwrap();
            tx.send(PlaybackEvent::System(if idle { None } else { Some(song("Other")) })).await.unwrap();
            wait_for(&ctx.hub, |s| if idle { s.now_playing.is_none() } else {
                s.track_key.as_deref() == Some("artist|other") && matches!(s.lyrics, LyricsStatus::Ready(_))
            }).await;
            let expected = ctx.hub.current();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(ctx.hub.current(), expected);
            // A queued request for the old track must not reload the new track.
            tx.send(PlaybackEvent::ReloadLyrics { track_key: "artist|song".into() }).await.unwrap();
            drop(tx);
            pipeline.await.unwrap();
            assert_eq!(ctx.hub.current(), expected);
        }
    }

    #[tokio::test]
    async fn offline_lyrics_recover_without_playback_event() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
        let server = MockServer::start().await;
        Mock::given(path("/api/get")).respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1).expect(1).mount(&server).await;
        Mock::given(path("/api/get")).respond_with(recovered_response())
            .expect(1).mount(&server).await;
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), &server.uri());
        let (tx, rx) = mpsc::channel(16);
        let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::from_millis(60), 3));
        tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
        wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Error).await;
        wait_for(&ctx.hub, |s| matches!(s.lyrics, LyricsStatus::Ready(_))).await;
        assert!(matches!(ctx.hub.current().lyrics, LyricsStatus::Ready(crate::model::LyricsResult::Synced(_))));
        drop(tx);
        pipeline.await.unwrap();
    }

    #[tokio::test]
    async fn offline_rechecks_stop_on_track_change_or_idle() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::{path, query_param}};
        for idle in [false, true] {
            let server = MockServer::start().await;
            Mock::given(path("/api/get")).and(query_param("track_name", "Song"))
                .respond_with(ResponseTemplate::new(503)).expect(1).mount(&server).await;
            let root = tempfile::tempdir().unwrap();
            let ctx = test_ctx(root.path(), &server.uri());
            std::fs::create_dir_all(root.path().join("lyrics")).unwrap();
            std::fs::write(root.path().join("lyrics/Artist - Other.lrc"), "[00:01.00]other").unwrap();
            let (tx, rx) = mpsc::channel(16);
            let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::from_millis(100), 3));
            tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
            wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Error).await;
            tx.send(PlaybackEvent::System(if idle { None } else { Some(song("Other")) })).await.unwrap();
            wait_for(&ctx.hub, |s| if idle { s.now_playing.is_none() } else {
                s.track_key.as_deref() == Some("artist|other") && matches!(s.lyrics, LyricsStatus::Ready(_))
            }).await;
            let expected = ctx.hub.current();
            tokio::time::sleep(Duration::from_millis(250)).await;
            assert_eq!(ctx.hub.current(), expected);
            assert_eq!(server.received_requests().await.unwrap().len(), 1);
            drop(tx);
            pipeline.await.unwrap();
        }
    }

    #[tokio::test]
    async fn stale_in_flight_recheck_cannot_replace_reloaded_lyrics() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
        let server = MockServer::start().await;
        Mock::given(path("/api/get")).respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1).expect(1).mount(&server).await;
        Mock::given(path("/api/get")).respond_with(recovered_response().set_delay(Duration::from_millis(200)))
            .expect(1).mount(&server).await;
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), &server.uri());
        let (tx, rx) = mpsc::channel(16);
        let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, &[], Duration::from_millis(60), 3));
        tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
        wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Error).await;
        tokio::time::timeout(Duration::from_secs(3), async {
            while server.received_requests().await.unwrap().len() < 2 { tokio::task::yield_now().await; }
        }).await.unwrap();
        std::fs::create_dir_all(root.path().join("lyrics")).unwrap();
        std::fs::write(root.path().join("lyrics/Artist - Song.lrc"), "[00:01.00]new local lyrics").unwrap();
        tx.send(PlaybackEvent::ReloadLyrics { track_key: "artist|song".into() }).await.unwrap();
        wait_for(&ctx.hub, |s| matches!(s.lyrics, LyricsStatus::Ready(_))).await;
        let expected = ctx.hub.current();
        assert_eq!(expected.lyrics, LyricsStatus::Ready(crate::model::LyricsResult::Synced(vec![
            crate::model::LyricLine { time_ms: 1000, text: "new local lyrics".into(), words: vec![] },
        ])));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(ctx.hub.current(), expected);
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
        drop(tx);
        pipeline.await.unwrap();
    }

    #[tokio::test]
    async fn offline_rechecks_respect_cap() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
        const RETRIES: &[Duration] = &[Duration::from_millis(1), Duration::from_millis(1)];
        let server = MockServer::start().await;
        Mock::given(path("/api/get")).respond_with(ResponseTemplate::new(503)).expect(5).mount(&server).await;
        let root = tempfile::tempdir().unwrap();
        let ctx = test_ctx(root.path(), &server.uri());
        let (tx, rx) = mpsc::channel(16);
        let pipeline = tokio::spawn(run_pipeline_with_delays(ctx.clone(), rx, RETRIES, Duration::from_millis(10), 2));
        tx.send(PlaybackEvent::System(Some(song("Song")))).await.unwrap();
        wait_for(&ctx.hub, |s| s.lyrics == LyricsStatus::Error).await;
        tokio::time::timeout(Duration::from_secs(3), async {
            while server.received_requests().await.unwrap().len() < 5 { tokio::task::yield_now().await; }
        }).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(server.received_requests().await.unwrap().len(), 5);
        assert_eq!(ctx.hub.current().lyrics, LyricsStatus::Error);
        drop(tx);
        pipeline.await.unwrap();
    }

}
