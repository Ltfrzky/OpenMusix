//! Tauri IPC commands plus the pure helpers they rely on.
use crate::hub::Snapshot;
use crate::settings::{Settings, OFFSET_LIMIT_MS};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::app::AppCtx;
use crate::server::ServerStatus;
use crate::settings::Mode;
use crate::roman::packs::PackInfo;
use crate::roman::RomanLang;
use crate::shell;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

/// Add `delta` to a per-track offset, clamped to ±2000; zero removes the entry.
pub fn apply_nudge(map: &mut HashMap<String, i32>, key: &str, delta: i32) -> i32 {
    let v = map.get(key).copied().unwrap_or(0).saturating_add(delta).clamp(-OFFSET_LIMIT_MS, OFFSET_LIMIT_MS);
    if v == 0 {
        map.remove(key);
    } else {
        map.insert(key.to_string(), v);
    }
    v
}

/// Forget both kinds of saved adjustments for a song.
pub fn forget_track_in(settings: &mut Settings, key: &str) {
    settings.track_offsets_ms.remove(key);
    settings.hidden_tracks.retain(|saved| saved != key);
}

/// Change one song only, so callers never send back a whole (possibly stale) list.
fn set_hidden_in(settings: &mut Settings, key: &str, hidden: bool) {
    settings.hidden_tracks.retain(|saved| saved != key);
    if hidden {
        settings.hidden_tracks.push(key.to_string());
    }
}

/// Merge `patch` (partial camelCase JSON) onto `current`, recursing into objects.
/// Fields the patch doesn't name are kept, so backend-side changes are never clobbered.
pub fn apply_patch(current: &Settings, patch: serde_json::Value) -> Result<Settings, String> {
    fn merge(base: &mut serde_json::Value, patch: serde_json::Value) {
        match (base, patch) {
            (serde_json::Value::Object(b), serde_json::Value::Object(p)) => {
                for (k, v) in p {
                    match b.get_mut(&k) {
                        Some(slot) if v.is_object() && slot.is_object() => merge(slot, v),
                        _ => {
                            b.insert(k, v);
                        }
                    }
                }
            }
            (b, p) => *b = p,
        }
    }
    let mut v = serde_json::to_value(current).map_err(err)?;
    merge(&mut v, patch);
    serde_json::from_value(v).map_err(err)
}

/// Copy the overlay-relevant settings into the snapshot.
pub fn project_settings(s: &Settings, snap: &mut Snapshot) {
    snap.mode = s.mode;
    snap.styles = s.styles.clone();
    snap.global_offset_ms = s.global_offset_ms;
    snap.show_plain_lyrics = s.show_plain_lyrics;
    snap.hide_when_idle = s.hide_when_idle;
    snap.lyrics_hidden = snap.track_key.as_ref().is_some_and(|key| s.hidden_tracks.contains(key));
    snap.romanize = s.romanize;
    if !s.romanize.enabled {
        snap.roman = None;
        snap.roman_missing.clear();
    }
    snap.track_offset_ms = snap.track_key.as_ref().and_then(|k| s.track_offsets_ms.get(k)).copied().unwrap_or(0);
}

/// Roll back only the failed field, preserving other settings in a multi-field patch.
fn apply_toggle(
    store: &crate::settings::SettingsStore,
    old: bool,
    new: bool,
    field: fn(&mut Settings) -> &mut bool,
    effect: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // Showing an enabled window must also restore it if it was hidden.
    if (old != new || new)
        && let Err(e) = effect() {
            store.update(|s| *field(s) = old).map_err(err)?;
            return Err(e);
        }
    Ok(())
}

/// Restore the persisted binding if its replacement could not be registered.
fn apply_hotkey(
    store: &crate::settings::SettingsStore,
    old: &str,
    new: &str,
    retry: bool,
    field: fn(&mut Settings) -> &mut String,
    effect: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if (old != new || retry)
        && let Err(e) = effect() {
            store.update(|s| *field(s) = old.to_string()).map_err(err)?;
            return Err(format!("Hotkey not available: {e}"));
        }
    Ok(())
}

fn collect_effect_errors(effects: impl IntoIterator<Item = Result<(), String>>) -> Result<(), String> {
    let errors: Vec<_> = effects.into_iter().filter_map(Result::err).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn apply_port_restart(
    result: Result<(), String>,
    status: ServerStatus,
    floating: bool,
    reconnect: impl FnOnce(u16) -> Result<(), String>,
) -> Result<(), String> {
    let status_result = match &status {
        ServerStatus::Running { .. } => Ok(()),
        ServerStatus::PortInUse { port } => Err(format!("Port {port} is already in use.")),
        ServerStatus::Failed { message, .. } => Err(message.clone()),
    };
    let refresh = if floating && let ServerStatus::Running { port } = status { reconnect(port) } else { Ok(()) };
    collect_effect_errors([result, status_result, refresh])
}

/// The server lock serializes saves and keeps failed intermediate statuses private.
async fn rebind_port(
    ctx: &AppCtx,
    server: &mut (ServerStatus, Option<crate::server::Shutdown>),
    old_port: u16,
) -> Result<(), String> {
    let status = ctx.rebind(server).await;
    if let Err(e) = apply_port_restart(Ok(()), status, false, |_| Ok(())) {
        let rollback = ctx.settings.update(|s| s.port = old_port).map(|_| ()).map_err(|e| format!("Could not restore port setting: {e}"));
        let restored = ctx.rebind_on_port(server, old_port).await;
        let recovery = match restored {
            ServerStatus::Running { .. } => format!("{e} Staying on {old_port}."),
            _ => format!("{e} Could not restore port {old_port}: {restored:?}"),
        };
        return collect_effect_errors([Err(recovery), rollback]);
    }
    Ok(())
}

type Ctx<'a> = State<'a, Arc<AppCtx>>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_snapshot(ctx: Ctx<'_>) -> Snapshot {
    ctx.hub.current()
}

#[tauri::command]
pub fn get_settings(ctx: Ctx<'_>) -> Settings {
    ctx.settings.get()
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, ctx: Ctx<'_>, patch: serde_json::Value) -> Result<Settings, String> {
    // Hold through rollback so an older save cannot overwrite a newer port.
    let mut server = ctx.server.lock().await;
    let old = ctx.settings.get();
    let requested_hotkeys = ["hotkey", "nudgeEarlierHotkey", "nudgeLaterHotkey", "hideLyricsHotkey"].map(|key| patch.get(key).is_some());
    let mut bad = None;
    let new = ctx
        .settings
        .update(|s| match apply_patch(s, patch) {
            Ok(next) => *s = next,
            Err(e) => bad = Some(e),
        })
        .map_err(err)?;
    if let Some(e) = bad {
        return Err(format!("Invalid setting: {e}"));
    }
    ctx.sync_settings();
    if new.romanize != old.romanize || new.show_plain_lyrics != old.show_plain_lyrics {
        ctx.refresh_roman();
    }
    use shell::HotkeyAction;
    type HotkeyField = fn(&mut Settings) -> &mut String;
    let bindings: [(&str, &str, HotkeyField, HotkeyAction); 4] = [
        (&old.hotkey, &new.hotkey, |s| &mut s.hotkey, HotkeyAction::ToggleMode),
        (&old.nudge_earlier_hotkey, &new.nudge_earlier_hotkey, |s| &mut s.nudge_earlier_hotkey, HotkeyAction::NudgeEarlier),
        (&old.nudge_later_hotkey, &new.nudge_later_hotkey, |s| &mut s.nudge_later_hotkey, HotkeyAction::NudgeLater),
        (&old.hide_lyrics_hotkey, &new.hide_lyrics_hotkey, |s| &mut s.hide_lyrics_hotkey, HotkeyAction::ToggleHidden),
    ];
    let mut effects = Vec::new();
    for ((old, new, field, action), retry) in bindings.into_iter().zip(requested_hotkeys) {
        effects.push(apply_hotkey(&ctx.settings, old, new, retry, field, || shell::register_hotkey(&app, Some(old), new, action)));
    }
    if new.start_with_windows != old.start_with_windows {
        effects.push(apply_toggle(&ctx.settings, old.start_with_windows, new.start_with_windows, |s| &mut s.start_with_windows, || {
            let al = app.autolaunch();
            if new.start_with_windows { al.enable() } else { al.disable() }.map_err(err)
        }));
    }
    if new.floating_window != old.floating_window {
        effects.push(apply_toggle(&ctx.settings, old.floating_window, new.floating_window, |s| &mut s.floating_window, || {
            shell::floating_window(&app, new.floating_window, new.port).map_err(err)
        }));
    }
    if new.port != old.port {
        let result = rebind_port(&ctx, &mut server, old.port).await;
        let _ = app.emit("server-status", &server.0);
        effects.push(apply_port_restart(result, server.0.clone(), ctx.settings.get().floating_window, |port| {
            shell::refresh_floating_window(&app, port).map_err(err)
        }));
    }
    collect_effect_errors(effects)?;
    Ok(ctx.settings.get())
}

#[tauri::command]
pub fn list_packs(ctx: Ctx<'_>) -> Vec<PackInfo> {
    ctx.packs.list()
}

#[derive(Clone, serde::Serialize)]
struct PackProgress {
    id: RomanLang,
    pct: u8,
}

/// Download and install a pack; emits `pack-progress` while downloading and `packs-changed` at the end.
#[tauri::command]
pub async fn install_pack(app: AppHandle, ctx: Ctx<'_>, id: RomanLang) -> Result<(), String> {
    let ctx = ctx.inner().clone();
    let h = app.clone();
    // The first progress event (0%) arrives once the pack is registered as installing.
    let res = ctx.packs.install(id, move |pct| {
        let _ = h.emit("pack-progress", PackProgress { id, pct });
    }).await;
    let _ = app.emit("packs-changed", ctx.packs.list());
    ctx.refresh_roman();
    res.map_err(err)
}

#[tauri::command]
pub fn remove_pack(app: AppHandle, ctx: Ctx<'_>, id: RomanLang) -> Result<(), String> {
    let res = ctx.packs.remove(id);
    let _ = app.emit("packs-changed", ctx.packs.list());
    ctx.inner().refresh_roman();
    res.map_err(err)
}

#[tauri::command]
pub fn cancel_pack_install(ctx: Ctx<'_>, id: RomanLang) {
    ctx.packs.cancel(id);
}

pub fn set_mode_inner(ctx: &AppCtx, mode: Mode) -> Result<(), String> {
    ctx.settings.update(|s| s.mode = mode).map_err(err)?;
    ctx.sync_settings();
    Ok(())
}

pub fn toggle_mode_inner(ctx: &AppCtx) -> Result<Mode, String> {
    let next = match ctx.settings.get().mode {
        Mode::Focus => Mode::Widget,
        Mode::Widget => Mode::Focus,
    };
    set_mode_inner(ctx, next)?;
    Ok(next)
}

#[tauri::command]
pub fn set_mode(ctx: Ctx<'_>, mode: Mode) -> Result<(), String> {
    set_mode_inner(&ctx, mode)
}

#[tauri::command]
pub fn toggle_mode(ctx: Ctx<'_>) -> Result<Mode, String> {
    toggle_mode_inner(&ctx)
}

#[tauri::command]
pub fn nudge_track_offset(ctx: Ctx<'_>, delta_ms: i32) -> Result<i32, String> {
    nudge_track_offset_inner(&ctx, delta_ms)
}

pub fn nudge_track_offset_inner(ctx: &AppCtx, delta_ms: i32) -> Result<i32, String> {
    let Some(key) = ctx.hub.current().track_key else { return Ok(0) };
    let mut out = 0;
    ctx.settings.update(|s| out = apply_nudge(&mut s.track_offsets_ms, &key, delta_ms)).map_err(err)?;
    ctx.sync_settings();
    Ok(out)
}

pub fn forget_track_inner(ctx: &AppCtx, key: &str) -> Result<Settings, String> {
    let settings = ctx.settings.update(|s| forget_track_in(s, key)).map_err(err)?;
    ctx.sync_settings();
    Ok(settings)
}

#[tauri::command]
pub fn forget_track(app: AppHandle, ctx: Ctx<'_>, key: String) -> Result<Settings, String> {
    let settings = forget_track_inner(&ctx, &key)?;
    let _ = app.emit(HIDDEN_TRACKS_EVENT, &settings.hidden_tracks);
    Ok(settings)
}

/// The panel keeps its own settings copy, so tell it about every change to the list.
pub const HIDDEN_TRACKS_EVENT: &str = "hidden-tracks";

pub fn set_track_hidden_inner(ctx: &AppCtx, key: &str, hidden: bool) -> Result<Vec<String>, String> {
    let settings = ctx.settings.update(|s| set_hidden_in(s, key, hidden)).map_err(err)?;
    ctx.sync_settings();
    Ok(settings.hidden_tracks)
}

/// Flip the current song; `None` when nothing is playing.
pub fn toggle_hidden_inner(ctx: &AppCtx) -> Result<Option<Vec<String>>, String> {
    let Some(key) = ctx.hub.current().track_key else { return Ok(None) };
    let settings = ctx.settings.update(|s| {
        let hidden = s.hidden_tracks.contains(&key);
        set_hidden_in(s, &key, !hidden);
    }).map_err(err)?;
    ctx.sync_settings();
    Ok(Some(settings.hidden_tracks))
}

#[tauri::command]
pub fn set_track_hidden(app: AppHandle, ctx: Ctx<'_>, key: String, hidden: bool) -> Result<(), String> {
    let list = set_track_hidden_inner(&ctx, &key, hidden)?;
    let _ = app.emit(HIDDEN_TRACKS_EVENT, list);
    Ok(())
}

#[tauri::command]
pub fn reset_track_offset(ctx: Ctx<'_>) -> Result<(), String> {
    let Some(key) = ctx.hub.current().track_key else { return Ok(()) };
    ctx.settings.update(|s| { s.track_offsets_ms.remove(&key); }).map_err(err)?;
    ctx.sync_settings();
    Ok(())
}

#[tauri::command]
pub async fn get_server_status(ctx: Ctx<'_>) -> Result<ServerStatus, String> {
    Ok(ctx.server.lock().await.0.clone())
}

#[tauri::command]
pub async fn restart_server(app: AppHandle, ctx: Ctx<'_>) -> Result<ServerStatus, String> {
    Ok(ctx.restart_server(&app).await)
}

#[tauri::command]
pub async fn reload_lyrics(ctx: Ctx<'_>) -> Result<(), String> {
    let track_key = ctx.hub.current().track_key.ok_or("Nothing is playing.")?;
    ctx.playback_tx.send(crate::playback::PlaybackEvent::ReloadLyrics { track_key }).await.map_err(err)
}

/// Use one hub snapshot so the track and lyrics always belong together.
fn save_snapshot_as_local(lyrics: &crate::lyrics::LyricsService, snapshot: &Snapshot) -> Result<String, String> {
    let playing = snapshot.now_playing.as_ref().ok_or("Nothing is playing.")?;
    let crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::Synced(lines)) = &snapshot.lyrics else {
        return Err("Only synced lyrics can be saved as .lrc.".into());
    };
    let failed = |error: std::io::Error| format!("Could not save lyrics: {error}");
    // Create the folder first, so AlreadyExists below can only mean the .lrc itself.
    std::fs::create_dir_all(lyrics.local_dir()).map_err(failed)?;
    lyrics.export_local(&playing.track, lines).map(|path| path.to_string_lossy().into_owned()).map_err(|error| {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return failed(error);
        }
        let name = crate::lyrics::export::lrc_file_name(&playing.track);
        format!("{name} already exists in the lyrics folder and was left unchanged. Rename or remove it to save again.")
    })
}

#[tauri::command]
pub fn save_lyrics_as_local(ctx: Ctx<'_>) -> Result<String, String> {
    save_snapshot_as_local(&ctx.lyrics, &ctx.hub.current())
}

#[tauri::command]
pub fn clear_lyrics_cache(ctx: Ctx<'_>) -> Result<(), String> {
    ctx.lyrics.clear_cache().map_err(err)
}

#[tauri::command]
pub fn open_lyrics_folder(app: AppHandle, ctx: Ctx<'_>) -> Result<(), String> {
    let dir = ctx.lyrics.local_dir().to_path_buf();
    std::fs::create_dir_all(&dir).map_err(err)?;
    app.opener().open_path(dir.to_string_lossy().to_string(), None::<&str>).map_err(err)
}

#[tauri::command]
pub async fn list_system_fonts() -> Vec<String> {
    static FONTS: OnceLock<Vec<String>> = OnceLock::new();
    if let Some(f) = FONTS.get() {
        return f.clone();
    }
    let list = tauri::async_runtime::spawn_blocking(|| {
        let mut v = font_kit::source::SystemSource::new().all_families().unwrap_or_default();
        v.retain(|f| !f.starts_with('@'));
        v.sort_by_key(|f| f.to_lowercase());
        v.dedup();
        v
    })
    .await
    .unwrap_or_default();
    FONTS.get_or_init(|| list).clone()
}

#[tauri::command]
pub async fn set_floating_window(app: AppHandle, ctx: Ctx<'_>, on: bool) -> Result<(), String> {
    let old = ctx.settings.get();
    let s = ctx.settings.update(|s| s.floating_window = on).map_err(err)?;
    apply_toggle(&ctx.settings, old.floating_window, on, |s| &mut s.floating_window, || {
        shell::floating_window(&app, on, s.port).map_err(err)
    })
}

/// Used by the panel to show the window when launched minimized.
#[tauri::command]
pub fn show_main(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn window_creation_commands_return_futures() {
        fn assert_future(_: impl std::future::Future) {}
        fn check(app: AppHandle, ctx: Ctx<'_>) {
            assert_future(set_floating_window(app.clone(), ctx.clone(), true));
            assert_future(update_settings(app, ctx, serde_json::json!({})));
        }
        let _ = check;
    }
    #[test] fn save_local_uses_snapshot_and_rejects_unsynced_or_idle() {
        use crate::lyrics::{LrclibClient, LyricsService, LyricsStatus};
        use crate::model::{LyricLine, LyricsResult, NowPlaying, Source, Track};
        let d = tempfile::tempdir().unwrap();
        let service = LyricsService::new(d.path().join("lyrics"), d.path().join("cache"), LrclibClient::new(url::Url::parse("http://127.0.0.1:9").unwrap()));
        let mut snapshot = Snapshot {
            now_playing: Some(NowPlaying { track: Track { artist: "Artist".into(), title: "Song".into(), ..Default::default() }, position_ms: 0, sampled_at: 0, is_playing: true, source: Source::System }),
            ..Default::default()
        };
        for status in [
            LyricsStatus::Loading, LyricsStatus::Error,
            LyricsStatus::Ready(LyricsResult::PlainOnly("words".into())),
            LyricsStatus::Ready(LyricsResult::Instrumental),
            LyricsStatus::Ready(LyricsResult::NotFound),
        ] {
            snapshot.lyrics = status;
            assert!(save_snapshot_as_local(&service, &snapshot).is_err());
            assert!(!service.local_dir().exists());
        }
        snapshot.lyrics = LyricsStatus::Ready(LyricsResult::Synced(vec![LyricLine { time_ms: 0, text: "hi".into(), words: vec![] }]));
        let playing = snapshot.now_playing.take();
        assert_eq!(save_snapshot_as_local(&service, &snapshot).unwrap_err(), "Nothing is playing.");
        snapshot.now_playing = playing;
        let path = save_snapshot_as_local(&service, &snapshot).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[00:00.00]hi\n");

        std::fs::write(&path, b"my own edit\r\n").unwrap();
        assert_eq!(
            save_snapshot_as_local(&service, &snapshot).unwrap_err(),
            "Artist - Song.lrc already exists in the lyrics folder and was left unchanged. Rename or remove it to save again."
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"my own edit\r\n");

        // A file where the folder belongs also reports AlreadyExists, but is not a saved .lrc.
        std::fs::remove_dir_all(service.local_dir()).unwrap();
        std::fs::write(service.local_dir(), "not a folder").unwrap();
        let error = save_snapshot_as_local(&service, &snapshot).unwrap_err();
        assert!(error.starts_with("Could not save lyrics: "), "{error}");
        assert!(!error.contains("left unchanged"), "{error}");
        assert_eq!(std::fs::read_to_string(service.local_dir()).unwrap(), "not a folder");
    }

    #[test] fn forget_track_removes_both_adjustments_and_leaves_other_songs() {
        let mut settings = Settings {
            track_offsets_ms: HashMap::from([("a|b".into(), 100), ("c|d".into(), -200)]),
            hidden_tracks: vec!["a|b".into(), "c|d".into()], ..Default::default()
        };
        let before = settings.clone();
        forget_track_in(&mut settings, "unknown");
        assert_eq!(settings, before);
        forget_track_in(&mut settings, "a|b");
        assert_eq!(settings.track_offsets_ms, HashMap::from([("c|d".into(), -200)]));
        assert_eq!(settings.hidden_tracks, ["c|d"]);
        let after = settings.clone();
        forget_track_in(&mut settings, "a|b");
        assert_eq!(settings, after);
    }
    #[tokio::test]
    async fn busy_port_restores_settings_and_serves_on_old_port() {
        use crate::hub::Hub;
        use crate::lyrics::{LrclibClient, LyricsService};
        use crate::roman::{packs::PackManager, Romanizer};
        use crate::settings::SettingsStore;
        use tokio::sync::{mpsc, watch, Mutex, Notify};

        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.json");
        let roman = Arc::new(Romanizer::new());
        let ctx = Arc::new(AppCtx {
            settings: SettingsStore::load(path.clone()),
            hub: Arc::new(Hub::new(Default::default())),
            lyrics: Arc::new(LyricsService::new(d.path().join("lyrics"), d.path().join("cache"),
                LrclibClient::new(url::Url::parse("http://127.0.0.1:9").unwrap()))),
            server: Mutex::new((ServerStatus::Running { port: 7878 }, None)),
            oauth: Arc::new(crate::server::NoSpotify),
            spotify: Arc::new(crate::spotify_auth::SpotifyAuth::with_keyring_user("port-test")),
            playback_tx: mpsc::channel(16).0,
            spotify_used: watch::channel(false).0,
            system_changed: Arc::new(Notify::new()),
            packs: Arc::new(PackManager::new(d.path().join("packs"), vec![], roman.clone())),
            roman,
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let old_port = listener.local_addr().unwrap().port();
        let shutdown = crate::server::start_on(listener, ctx.hub.clone(), ctx.oauth.clone());
        *ctx.server.lock().await = (ServerStatus::Running { port: old_port }, Some(shutdown));
        ctx.settings.update(|s| s.port = old_port).unwrap();
        let busy = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let busy_port = busy.local_addr().unwrap().port();
        let mut server = ctx.server.lock().await;
        ctx.settings.update(|s| { s.port = busy_port; s.global_offset_ms = 300; }).unwrap();
        let reader_ctx = ctx.clone();
        let status_reader = tokio::spawn(async move { reader_ctx.server.lock().await.0.clone() });
        let connect = spotify_connect_url(&ctx);
        tokio::pin!(connect);
        assert!(tokio::time::timeout(std::time::Duration::from_millis(20), &mut connect).await.is_err(), "connect must wait through a settings save");
        ctx.settings.update(|s| s.spotify_client_id = Some("test-client".into())).unwrap();
        let error = rebind_port(&ctx, &mut server, old_port).await.unwrap_err();
        assert!(error.contains(&format!("Staying on {old_port}.")), "{error}");
        assert_eq!(server.0, ServerStatus::Running { port: old_port });
        drop(server);
        let login = connect.await.unwrap();
        let redirect = login.query_pairs().find(|(key, _)| key == "redirect_uri").unwrap().1.into_owned();
        assert_eq!(redirect, crate::spotify_auth::redirect_uri(old_port));
        let saved = SettingsStore::load(path.clone()).get();
        assert_eq!(saved.port, old_port);
        assert_eq!(saved.global_offset_ms, 300);
        // A concurrent get_server_status read waits through recovery and sees only Running.
        assert_eq!(status_reader.await.unwrap(), ServerStatus::Running { port: old_port });
        let client = reqwest::Client::new();
        let response = client.get(format!("http://127.0.0.1:{old_port}/nowplaying.txt")).send().await.unwrap();
        assert!(response.status().is_success());
        assert_eq!(response.text().await.unwrap(), "");

        let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let new_port = free.local_addr().unwrap().port();
        drop(free);
        let mut server = ctx.server.lock().await;
        ctx.settings.update(|s| s.port = new_port).unwrap();
        rebind_port(&ctx, &mut server, old_port).await.unwrap();
        assert_eq!(server.0, ServerStatus::Running { port: new_port });
        assert_eq!(SettingsStore::load(path.clone()).get().port, new_port);
        let response = client.get(format!("http://127.0.0.1:{new_port}/nowplaying.txt")).send().await.unwrap();
        assert!(response.status().is_success());

        // A failed rollback write must not prevent listener recovery.
        ctx.settings.update(|s| s.port = busy_port).unwrap();
        std::fs::create_dir(path.with_extension("json.tmp")).unwrap();
        let error = rebind_port(&ctx, &mut server, new_port).await.unwrap_err();
        assert!(error.contains("already in use"), "{error}");
        assert!(error.contains("Could not restore port setting"), "{error}");
        assert_eq!(server.0, ServerStatus::Running { port: new_port });
        let response = client.get(format!("http://127.0.0.1:{new_port}/nowplaying.txt")).send().await.unwrap();
        assert!(response.status().is_success());
        drop(server);
        let login = spotify_connect_url(&ctx).await.unwrap();
        let redirect = login.query_pairs().find(|(key, _)| key == "redirect_uri").unwrap().1.into_owned();
        assert_eq!(redirect, crate::spotify_auth::redirect_uri(new_port));

        *ctx.server.lock().await = (ServerStatus::PortInUse { port: busy_port }, None);
        assert!(spotify_connect_url(&ctx).await.unwrap_err().contains("local server must be running"));
    }

    #[test] fn port_restart_reconnects_only_enabled_windows_after_success() {
        let mut calls = 0;
        apply_port_restart(Ok(()), ServerStatus::Running { port: 9000 }, true, |_| { calls += 1; Ok(()) }).unwrap();
        assert_eq!(calls, 1);
        apply_port_restart(Ok(()), ServerStatus::Running { port: 9000 }, false, |_| panic!("disabled window")).unwrap();
        for (status, expected) in [
            (ServerStatus::PortInUse { port: 9000 }, "Port 9000 is already in use."),
            (ServerStatus::Failed { port: 9000, message: "Denied".into() }, "Denied"),
        ] {
            assert_eq!(apply_port_restart(Ok(()), status, true, |_| { calls += 1; Ok(()) }), Err(expected.into()));
            assert_eq!(calls, 1, "failed restart must not navigate");
        }
        assert_eq!(apply_port_restart(Ok(()), ServerStatus::Running { port: 9000 }, true,
            |_| Err("Navigation failed".into())), Err("Navigation failed".into()));
    }

    #[test] fn failed_port_change_refreshes_enabled_window_on_restored_port() {
        let mut navigated = None;
        let result = apply_port_restart(Err("Port 9000 is already in use.".into()),
            ServerStatus::Running { port: 7878 }, true, |port| { navigated = Some(port); Ok(()) });
        assert_eq!(navigated, Some(7878));
        assert!(result.unwrap_err().contains("Port 9000"));
        let result = apply_port_restart(Err("Port busy".into()),
            ServerStatus::Running { port: 7878 }, true, |_| Err("Navigation failed".into()));
        let error = result.unwrap_err();
        assert!(error.contains("Port busy"));
        assert!(error.contains("Navigation failed"));
        assert!(apply_port_restart(Err("Port busy".into()),
            ServerStatus::Running { port: 7878 }, false, |_| panic!("disabled window")).is_err());
    }

    #[test] fn effects_all_run_and_report_each_failure() {
        let mut calls = Vec::new();
        let effects = [Err("autostart failed".to_string()), Ok(()), Err("port failed".to_string())]
            .into_iter().enumerate().map(|(i, result)| { calls.push(i); result });
        assert_eq!(collect_effect_errors(effects), Err("autostart failed; port failed".into()));
        assert_eq!(calls, [0, 1, 2]);
        assert_eq!(collect_effect_errors([Ok(())]), Ok(()));
    }

    #[test] fn showing_an_enabled_floating_window_runs_the_effect_and_reports_failure() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.json");
        let store = crate::settings::SettingsStore::load(path.clone());
        store.update(|s| s.floating_window = true).unwrap();
        let mut called = false;
        let result = apply_toggle(&store, true, true, |s| &mut s.floating_window, || {
            called = true;
            Err("cannot show".into())
        });
        assert!(called);
        assert_eq!(result, Err("cannot show".into()));
        assert!(crate::settings::SettingsStore::load(path).get().floating_window);
    }

    #[test] fn failed_toggles_restore_persisted_value() {
        for field in [
            (|s: &mut Settings| &mut s.start_with_windows) as fn(&mut Settings) -> &mut bool,
            |s: &mut Settings| &mut s.floating_window,
        ] {
            for old in [false, true] {
                let d = tempfile::tempdir().unwrap();
                let path = d.path().join("settings.json");
                let store = crate::settings::SettingsStore::load(path.clone());
                store.update(|s| { *field(s) = !old; s.global_offset_ms = 300; }).unwrap();
                assert_eq!(apply_toggle(&store, old, !old, field, || Err("failed".into())), Err("failed".into()));
                let mut loaded = crate::settings::SettingsStore::load(path).get();
                assert_eq!(*field(&mut loaded), old);
                assert_eq!(loaded.global_offset_ms, 300);
            }
        }
    }
    #[test] fn hidden_tracks_persist_and_project_without_changing_lyrics() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.json");
        let store = crate::settings::SettingsStore::load(path.clone());
        store.update(|s| *s = apply_patch(s, serde_json::json!({ "hiddenTracks": ["a|b", "a|b", ""] })).unwrap()).unwrap();
        let settings = crate::settings::SettingsStore::load(path).get();
        assert_eq!(serde_json::to_value(&settings).unwrap()["hiddenTracks"], serde_json::json!(["a|b"]));
        let mut snap = Snapshot { track_key: Some("a|b".into()), lyrics: crate::lyrics::LyricsStatus::Ready(crate::model::LyricsResult::PlainOnly("words".into())), ..Default::default() };
        let lyrics = snap.lyrics.clone();
        project_settings(&settings, &mut snap);
        assert_eq!(serde_json::to_value(&snap).unwrap()["lyricsHidden"], true);
        assert_eq!(snap.lyrics, lyrics);
        for key in [Some("other|song".into()), None, Some("a|b".into())] {
            snap.track_key = key;
            project_settings(&settings, &mut snap);
            assert_eq!(serde_json::to_value(&snap).unwrap()["lyricsHidden"], snap.track_key.as_deref() == Some("a|b"));
        }
        project_settings(&Settings::default(), &mut snap);
        assert_eq!(serde_json::to_value(&snap).unwrap()["lyricsHidden"], false);
        assert_eq!(snap.lyrics, lyrics);
    }
    #[test] fn unchanged_hotkey_can_retry_a_failed_startup_registration() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::settings::SettingsStore::load(d.path().join("settings.json"));
        let mut called = false;
        apply_hotkey(&store, "Ctrl+Alt+F7", "Ctrl+Alt+F7", true, |s| &mut s.nudge_earlier_hotkey, || {
            called = true;
            Ok(())
        }).unwrap();
        assert!(called);
        apply_hotkey(&store, "Ctrl+Alt+F7", "Ctrl+Alt+F7", false, |s| &mut s.nudge_earlier_hotkey,
            || panic!("unrelated settings must not retry shortcuts")).unwrap();
    }

    #[test] fn failed_hotkey_restores_saved_binding_and_keeps_other_settings() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.json");
        let store = crate::settings::SettingsStore::load(path.clone());
        store.update(|s| {
            s.nudge_earlier_hotkey = "Ctrl+Alt+F7".into();
            s.nudge_later_hotkey = "Ctrl+Alt+F8".into();
            s.global_offset_ms = 250;
        }).unwrap();
        let r = apply_hotkey(&store, "Ctrl+Alt+F6", "Ctrl+Alt+F7", false, |s| &mut s.nudge_earlier_hotkey, || Err("conflict".into()));
        assert_eq!(r, Err("Hotkey not available: conflict".into()));
        let saved = crate::settings::SettingsStore::load(path).get();
        assert_eq!(saved.nudge_earlier_hotkey, "Ctrl+Alt+F6");
        assert_eq!(saved.nudge_later_hotkey, "Ctrl+Alt+F8");
        assert_eq!(saved.global_offset_ms, 250);
    }
    fn hidden_ctx(root: &std::path::Path) -> AppCtx {
        use crate::lyrics::{LrclibClient, LyricsService};
        let roman = Arc::new(crate::roman::Romanizer::new());
        AppCtx {
            settings: crate::settings::SettingsStore::load(root.join("settings.json")),
            hub: Arc::new(crate::hub::Hub::new(Default::default())),
            lyrics: Arc::new(LyricsService::new(root.join("lyrics"), root.join("cache"),
                LrclibClient::new(url::Url::parse("http://127.0.0.1:9").unwrap()))),
            server: tokio::sync::Mutex::new((ServerStatus::Running { port: 7878 }, None)),
            oauth: Arc::new(crate::server::NoSpotify),
            spotify: Arc::new(crate::spotify_auth::SpotifyAuth::with_keyring_user("hidden-test")),
            playback_tx: tokio::sync::mpsc::channel(1).0,
            spotify_used: tokio::sync::watch::channel(false).0,
            system_changed: Arc::new(tokio::sync::Notify::new()),
            packs: Arc::new(crate::roman::packs::PackManager::new(root.join("packs"), vec![], roman.clone())),
            roman,
        }
    }

    #[test] fn toggling_hidden_lyrics_persists_and_broadcasts_the_current_song() {
        let d = tempfile::tempdir().unwrap();
        let ctx = hidden_ctx(d.path());
        ctx.settings.update(|s| s.hidden_tracks = vec!["other|song".into()]).unwrap();

        // Nothing playing: nothing changes.
        assert_eq!(toggle_hidden_inner(&ctx).unwrap(), None);
        assert_eq!(ctx.settings.get().hidden_tracks, ["other|song"]);

        ctx.hub.modify(|s| s.track_key = Some("artist|song".into()));
        assert_eq!(toggle_hidden_inner(&ctx).unwrap().unwrap(), ["artist|song", "other|song"]);
        assert!(ctx.hub.current().lyrics_hidden);
        assert_eq!(crate::settings::SettingsStore::load(d.path().join("settings.json")).get().hidden_tracks, ["artist|song", "other|song"]);

        assert_eq!(toggle_hidden_inner(&ctx).unwrap().unwrap(), ["other|song"]);
        assert!(!ctx.hub.current().lyrics_hidden);
        assert_eq!(crate::settings::SettingsStore::load(d.path().join("settings.json")).get().hidden_tracks, ["other|song"]);
    }

    #[test] fn hiding_another_song_keeps_a_hotkey_toggle() {
        let d = tempfile::tempdir().unwrap();
        let ctx = hidden_ctx(d.path());
        ctx.hub.modify(|s| s.track_key = Some("artist|song".into()));
        toggle_hidden_inner(&ctx).unwrap();

        assert_eq!(set_track_hidden_inner(&ctx, "other|song", true).unwrap(), ["artist|song", "other|song"]);
        assert_eq!(set_track_hidden_inner(&ctx, "other|song", true).unwrap(), ["artist|song", "other|song"]);
        assert_eq!(set_track_hidden_inner(&ctx, "other|song", false).unwrap(), ["artist|song"]);
        assert!(ctx.hub.current().lyrics_hidden);
    }

    #[test] fn nudge_extreme_deltas_do_not_overflow() {
        let mut map = HashMap::from([("k".into(), 100)]);
        assert_eq!(apply_nudge(&mut map, "k", i32::MAX), 2000);
        map.insert("k".into(), -100);
        assert_eq!(apply_nudge(&mut map, "k", i32::MIN), -2000);
    }

    #[test] fn nudge_accumulates_and_clamps() {
        let mut m = HashMap::new();
        assert_eq!(apply_nudge(&mut m, "k", 100), 100);
        assert_eq!(apply_nudge(&mut m, "k", 100), 200);
        m.insert("k".into(), 1950);
        assert_eq!(apply_nudge(&mut m, "k", 100), 2000);
        m.insert("k".into(), -1950);
        assert_eq!(apply_nudge(&mut m, "k", -100), -2000);
    }
    #[test] fn zero_offset_removes_key() {
        let mut m = HashMap::from([("k".to_string(), 100)]);
        assert_eq!(apply_nudge(&mut m, "k", -100), 0);
        assert!(!m.contains_key("k"));
    }
    #[test] fn patch_keeps_fields_it_does_not_name() {
        let mut cur = Settings { mode: crate::settings::Mode::Widget, ..Default::default() };
        cur.track_offsets_ms.insert("a|b".into(), 300);
        let next = apply_patch(&cur, serde_json::json!({ "globalOffsetMs": 100 })).unwrap();
        assert_eq!(next.global_offset_ms, 100);
        assert_eq!(next.mode, crate::settings::Mode::Widget);
        assert_eq!(next.track_offsets_ms.get("a|b"), Some(&300));
    }
    #[test] fn patch_merges_nested_styles() {
        let cur = Settings::default();
        let next = apply_patch(&cur, serde_json::json!({ "styles": { "widget": { "fontSizePx": 30 } } })).unwrap();
        assert_eq!(next.styles.widget.font_size_px, 30);
        assert_eq!(next.styles.widget.preset, "glass");
        assert_eq!(next.styles.focus, cur.styles.focus);
    }
    #[test] fn patch_can_clear_client_id() {
        let cur = Settings { spotify_client_id: Some("x".into()), ..Default::default() };
        assert_eq!(apply_patch(&cur, serde_json::json!({ "spotifyClientId": null })).unwrap().spotify_client_id, None);
    }
    #[test] fn bad_patch_is_rejected() { assert!(apply_patch(&Settings::default(), serde_json::json!({ "port": "x" })).is_err()); }
    #[test] fn project_copies_settings_and_track_offset() {
        let mut s = Settings { global_offset_ms: 250, show_plain_lyrics: true, ..Default::default() };
        s.track_offsets_ms.insert("a|b".into(), -300);
        let mut snap = Snapshot { track_key: Some("a|b".into()), ..Default::default() };
        project_settings(&s, &mut snap);
        assert_eq!((snap.global_offset_ms, snap.track_offset_ms, snap.show_plain_lyrics), (250, -300, true));
        snap.track_key = None;
        project_settings(&s, &mut snap);
        assert_eq!(snap.track_offset_ms, 0);
    }
    #[test] fn project_copies_romanize_and_clears_roman_when_disabled() {
        let s = Settings::default();
        let mut snap = Snapshot { roman: Some(vec![Some("x".into())]), roman_missing: vec![crate::roman::RomanLang::Ja], ..Default::default() };
        project_settings(&s, &mut snap);
        assert_eq!(snap.roman, None);
        assert!(snap.roman_missing.is_empty());
        assert!(!snap.romanize.enabled);
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyStatus {
    connected: bool,
    client_id_set: bool,
    redirect_uri: String,
    revoked: bool,
}

#[tauri::command]
pub fn spotify_status(ctx: Ctx<'_>) -> SpotifyStatus {
    let s = ctx.settings.get();
    SpotifyStatus {
        connected: ctx.spotify.is_connected(),
        client_id_set: s.spotify_client_id.as_deref().is_some_and(|c| !c.trim().is_empty()),
        redirect_uri: crate::spotify_auth::redirect_uri(s.port),
        revoked: ctx.spotify.is_revoked(),
    }
}

#[tauri::command]
pub async fn spotify_connect(app: AppHandle, ctx: Ctx<'_>) -> Result<(), String> {
    let url = spotify_connect_url(&ctx).await?;
    app.opener().open_url(url.as_str(), None::<&str>).map_err(err)
}

async fn spotify_connect_url(ctx: &AppCtx) -> Result<url::Url, String> {
    let server = ctx.server.lock().await;
    let s = ctx.settings.get();
    let Some(cid) = s.spotify_client_id.filter(|c| !c.trim().is_empty()) else {
        return Err("Paste your Spotify Client ID first.".into());
    };
    let ServerStatus::Running { port } = server.0 else {
        return Err("The local server must be running to receive Spotify's redirect.".into());
    };
    Ok(ctx.spotify.begin(cid.trim(), port))
}

#[tauri::command]
pub async fn spotify_disconnect(ctx: Ctx<'_>) -> Result<(), String> {
    let generation = ctx.spotify.disconnect();
    let _ = ctx.playback_tx.send(crate::playback::PlaybackEvent::Spotify { generation, snapshot: None }).await;
    Ok(())
}
