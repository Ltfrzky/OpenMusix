//! Persistent settings (JSON in the app data dir). Every struct defaults field-by-field.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

pub const MAX_CUSTOM_CSS_BYTES: usize = 32 * 1024;

/// 256 random bits from the operating system; never include this value in logs.
pub fn new_api_token() -> String {
    use rand::TryRngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.try_fill_bytes(&mut bytes).expect("OS random source unavailable");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn deserialize_api_token<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let token = String::deserialize(d)?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(serde::de::Error::custom("invalid API token"));
    }
    Ok(token)
}

pub const DEFAULT_PORT: u16 = 7878;
pub const OFFSET_LIMIT_MS: i32 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Focus,
    Widget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextEffect {
    None,
    Outline,
    #[default]
    Shadow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Background {
    #[default]
    Transparent,
    Panel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Karaoke {
    #[default]
    Off,
    Words,
    Estimated,
}

/// Where romanized text goes relative to the original line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RomanDisplay {
    #[default]
    Below,
    Replace,
}

/// Romanization of Chinese, Japanese and Korean lyrics. Off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Romanize {
    pub enabled: bool,
    pub display: RomanDisplay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub preset: String,
    pub font_family: String,
    pub font_size_px: u16,
    pub text_color: String,
    pub highlight_color: String,
    pub dim_color: String,
    pub effect: TextEffect,
    pub align: Align,
    pub line_count: u8,
    pub show_art: bool,
    pub background: Background,
    #[serde(default)]
    pub karaoke: Karaoke,
    #[serde(default, deserialize_with = "deserialize_custom_css")]
    pub custom_css: String,
}

fn deserialize_custom_css<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let css = String::deserialize(d)?;
    if css.len() > MAX_CUSTOM_CSS_BYTES {
        return Err(serde::de::Error::custom("custom CSS exceeds 32 KB"));
    }
    Ok(css)
}

impl Style {
    /// Must equal `PRESETS.spotlight` in `src/lib/presets.ts`.
    pub fn spotlight() -> Self {
        Self {
            preset: "spotlight".into(),
            font_family: "Outfit".into(),
            font_size_px: 44,
            text_color: "#FFFFFF".into(),
            highlight_color: "#FFFFFF".into(),
            dim_color: "rgba(255,255,255,0.45)".into(),
            effect: TextEffect::Shadow,
            align: Align::Center,
            line_count: 7,
            show_art: false,
            background: Background::Transparent,
            karaoke: Karaoke::Off,
            custom_css: String::new(),
        }
    }
    /// Must equal `PRESETS.glass` in `src/lib/presets.ts`.
    pub fn glass() -> Self {
        Self {
            preset: "glass".into(),
            font_family: "Inter".into(),
            font_size_px: 22,
            text_color: "#F4F4F5".into(),
            highlight_color: "#FFFFFF".into(),
            dim_color: "rgba(244,244,245,0.55)".into(),
            effect: TextEffect::None,
            align: Align::Left,
            line_count: 3,
            show_art: true,
            background: Background::Panel,
            karaoke: Karaoke::Off,
            custom_css: String::new(),
        }
    }
    fn clamp(&mut self) {
        if self.custom_css.len() > MAX_CUSTOM_CSS_BYTES { self.custom_css.clear(); }
        self.line_count = self.line_count.clamp(1, 9);
        self.font_size_px = self.font_size_px.clamp(10, 160);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Styles {
    pub focus: Style,
    pub widget: Style,
}

impl Default for Styles {
    fn default() -> Self {
        Self { focus: Style::spotlight(), widget: Style::glass() }
    }
}

/// Overlay a partial JSON object onto a default value, field by field.
fn merge_onto<T: Serialize + serde::de::DeserializeOwned>(base: T, patch: Option<serde_json::Value>) -> T {
    let Some(serde_json::Value::Object(patch)) = patch else { return base };
    let mut v = serde_json::to_value(&base).expect("serializable");
    for (key, value) in patch {
        let mut candidate = v.clone();
        candidate[&key] = value;
        if serde_json::from_value::<T>(candidate.clone()).is_ok() {
            v = candidate;
        }
    }
    serde_json::from_value(v).unwrap_or(base)
}

impl<'de> Deserialize<'de> for Styles {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            focus: Option<serde_json::Value>,
            widget: Option<serde_json::Value>,
        }
        let r = Raw::deserialize(d)?;
        Ok(Styles { focus: merge_onto(Style::spotlight(), r.focus), widget: merge_onto(Style::glass(), r.widget) })
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(deserialize_with = "deserialize_api_token")]
    pub api_token: String,
    pub port: u16,
    pub hotkey: String,
    pub nudge_earlier_hotkey: String,
    pub nudge_later_hotkey: String,
    pub hide_lyrics_hotkey: String,
    pub mode: Mode,
    pub global_offset_ms: i32,
    pub track_offsets_ms: HashMap<String, i32>,
    pub hidden_tracks: Vec<String>,
    // Legacy files default to false; fresh settings need no migration.
    #[serde(default)]
    pub track_keys_migrated: bool,
    #[serde(default)]
    pub nested_bracket_keys_version: u8,
    pub styles: Styles,
    pub show_plain_lyrics: bool,
    pub hide_when_idle: bool,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub floating_window: bool,
    pub spotify_client_id: Option<String>,
    pub romanize: Romanize,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut value = serde_json::to_value(self).map_err(|_| std::fmt::Error)?;
        value["apiToken"] = serde_json::Value::String("[REDACTED]".into());
        f.debug_tuple("Settings").field(&value).finish()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_token: new_api_token(),
            port: DEFAULT_PORT,
            hotkey: "Ctrl+Alt+L".into(),
            nudge_earlier_hotkey: String::new(),
            nudge_later_hotkey: String::new(),
            hide_lyrics_hotkey: String::new(),
            mode: Mode::Focus,
            global_offset_ms: 0,
            track_offsets_ms: HashMap::new(),
            hidden_tracks: Vec::new(),
            track_keys_migrated: true,
            nested_bracket_keys_version: 1,
            styles: Styles::default(),
            show_plain_lyrics: false,
            hide_when_idle: false,
            start_with_windows: false,
            minimize_to_tray: true,
            floating_window: false,
            spotify_client_id: None,
            romanize: Romanize::default(),
        }
    }
}

impl Settings {
    fn migrate_track_keys(&mut self) {
        if self.track_keys_migrated { return; }
        use crate::normalize::clean_stored_track_key;
        let mut legacy: Vec<_> = self.track_offsets_ms.keys()
            .filter(|key| clean_stored_track_key(key) != **key).cloned().collect();
        legacy.sort();
        for key in legacy {
            let offset = self.track_offsets_ms.remove(&key).unwrap();
            self.track_offsets_ms.entry(clean_stored_track_key(&key)).or_insert(offset);
        }
        self.hidden_tracks = self.hidden_tracks.iter().map(|key| clean_stored_track_key(key)).collect();
        self.track_keys_migrated = true;
    }

    fn migrate_nested_bracket_keys(&mut self) -> bool {
        if self.nested_bracket_keys_version >= 1 { return false; }
        use crate::normalize::repair_nested_bracket_key;
        let mut legacy: Vec<_> = self.track_offsets_ms.keys()
            .filter(|key| repair_nested_bracket_key(key) != **key).cloned().collect();
        legacy.sort();
        let mut changed = !legacy.is_empty();
        for key in legacy {
            let offset = self.track_offsets_ms.remove(&key).unwrap();
            self.track_offsets_ms.entry(repair_nested_bracket_key(&key)).or_insert(offset);
        }
        for key in &mut self.hidden_tracks {
            let repaired = repair_nested_bracket_key(key);
            changed |= repaired != *key;
            *key = repaired;
        }
        // Leave valid existing files byte-for-byte intact when there is nothing to repair.
        self.nested_bracket_keys_version = 1;
        changed
    }

    fn clamp(&mut self) {
        self.global_offset_ms = self.global_offset_ms.clamp(-OFFSET_LIMIT_MS, OFFSET_LIMIT_MS);
        for v in self.track_offsets_ms.values_mut() {
            *v = (*v).clamp(-OFFSET_LIMIT_MS, OFFSET_LIMIT_MS);
        }
        self.hidden_tracks.retain(|key| !key.is_empty());
        self.hidden_tracks.sort();
        self.hidden_tracks.dedup();
        self.styles.focus.clamp();
        self.styles.widget.clamp();
        if self.port == 0 {
            self.port = DEFAULT_PORT;
        }
    }
}

/// Used only after normal deserialization fails. Keep the original missing-field semantics,
/// including the legacy migration marker, by building a partial JSON object.
fn salvage_settings(bytes: &[u8]) -> Option<Settings> {
    fn field(base: &mut serde_json::Value, path: &mut Vec<String>, value: serde_json::Value) {
        let mut candidate = base.clone();
        let mut slot = &mut candidate;
        for key in path.iter() { slot = &mut slot[key]; }
        *slot = value.clone();
        if serde_json::from_value::<Settings>(candidate.clone()).is_ok() {
            *base = candidate;
        } else if let serde_json::Value::Object(fields) = value {
            for (key, value) in fields {
                path.push(key);
                field(base, path, value);
                path.pop();
            }
        } else if let serde_json::Value::Array(values) = value {
            let mut slot = &mut candidate;
            for key in path.iter() { slot = &mut slot[key]; }
            *slot = serde_json::json!([]);
            if serde_json::from_value::<Settings>(candidate.clone()).is_err() {
                tracing::warn!("invalid settings field {}; using its default", path.join("."));
                return;
            }
            let mut dropped = 0;
            for value in values {
                let mut next = candidate.clone();
                let mut slot = &mut next;
                for key in path.iter() { slot = &mut slot[key]; }
                slot.as_array_mut().expect("array field").push(value);
                if serde_json::from_value::<Settings>(next.clone()).is_ok() {
                    candidate = next;
                } else {
                    dropped += 1;
                }
            }
            *base = candidate;
            tracing::warn!("invalid settings array {}; dropped {} elements", path.join("."), dropped);
        } else {
            tracing::warn!("invalid settings field {}; using its default", path.join("."));
        }
    }
    let serde_json::Value::Object(fields) = serde_json::from_slice(bytes).ok()? else { return None };
    let mut base = serde_json::json!({});
    for (key, value) in fields { field(&mut base, &mut vec![key], value); }
    serde_json::from_value(base).ok()
}

pub struct SettingsStore {
    path: PathBuf,
    current: RwLock<Settings>,
    backup_before_update: AtomicBool,
}

impl SettingsStore {
    /// Recover readable startup settings and determine whether they need persisting.
    fn recover_readable(path: &Path, bytes: &[u8]) -> (Settings, bool) {
        let mut rewrite = serde_json::from_slice::<serde_json::Value>(bytes).ok()
            .is_none_or(|v| v.get("apiToken").is_none());
        let mut settings = match serde_json::from_slice::<Settings>(bytes) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("settings unreadable ({e}); backing up and salvaging valid fields");
                let mut bak = path.as_os_str().to_os_string();
                bak.push(".bak");
                let _ = std::fs::write(PathBuf::from(bak), bytes);
                salvage_settings(bytes).inspect(|_| { rewrite = true; }).unwrap_or_default()
            }
        };
        rewrite |= !settings.track_keys_migrated;
        settings.migrate_track_keys();
        rewrite |= settings.migrate_nested_bracket_keys();
        settings.clamp();
        (settings, rewrite)
    }

    /// Never fails: a missing file gives defaults; a corrupt one is copied to `.bak` first.
    pub fn load(path: PathBuf) -> Self {
        let mut read = std::fs::read(&path);
        // Allow about one second for an AV/sync sharing lock to clear at startup.
        // Keep the same retry branches fast in unit tests.
        let retry_delay = std::time::Duration::from_millis(if cfg!(test) { 1 } else { 100 });
        for _ in 0..10 {
            match &read {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    std::thread::sleep(retry_delay);
                    read = std::fs::read(&path);
                }
                _ => break,
            }
        }
        let mut backup_before_update = false;
        let (settings, rewrite) = match read {
            Ok(bytes) => Self::recover_readable(&path, &bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), true),
            Err(e) => {
                tracing::warn!("could not read settings after retries ({e}); using defaults in memory and deferring backup until update");
                backup_before_update = true;
                (Settings::default(), false)
            }
        };
        let store = Self { path, current: RwLock::new(settings), backup_before_update: AtomicBool::new(backup_before_update) };
        if rewrite
            && let Err(e) = store.update(|_| {}) {
                tracing::warn!("could not persist settings recovery or migration: {e}");
            }
        store
    }

    pub fn get(&self) -> Settings {
        self.current.read().expect("settings lock").clone()
    }

    /// Keep projections serialized with mutations, including API token rotation.
    pub fn with_current<T>(&self, f: impl FnOnce(&Settings) -> T) -> T {
        f(&self.current.read().expect("settings lock"))
    }

    pub fn update(&self, f: impl FnOnce(&mut Settings)) -> std::io::Result<Settings> {
        let mut guard = self.current.write().expect("settings lock");
        let mut next = guard.clone();
        f(&mut next);
        next.clamp();
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&next)?)?;
        // The settings write lock serializes this flag with the replacement below.
        // Keep it set on failure so a later update can still preserve the original.
        if self.backup_before_update.load(Ordering::Relaxed) {
            let mut bak = self.path.clone().into_os_string();
            bak.push(".bak");
            if let Err(e) = std::fs::copy(&self.path, PathBuf::from(bak))
                && e.kind() != std::io::ErrorKind::NotFound {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
        }
        std::fs::rename(&tmp, &self.path)?;
        self.backup_before_update.store(false, Ordering::Relaxed);
        *guard = next.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn failed_deferred_backup_preserves_original_and_allows_retry() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        let current = store.get();
        std::fs::remove_dir(&p).unwrap();
        let original = br#"{"port":9000,"hiddenTracks":["artist|song"]}"#;
        std::fs::write(&p, original).unwrap();
        let backup = p.with_extension("json.bak");
        std::fs::create_dir(&backup).unwrap();

        assert!(store.update(|s| s.port = 8000).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), original);
        assert_eq!(store.get(), current);
        assert!(!p.with_extension("json.tmp").exists());

        std::fs::remove_dir(&backup).unwrap();
        let saved = store.update(|s| s.port = 8000).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), original);
        assert_eq!(saved, Settings { port: 8000, ..current });
        assert_eq!(store.get(), saved);
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&p).unwrap()).unwrap(), saved);
    }

    #[test] fn update_after_failed_read_uses_current_settings() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        let current = store.get();
        std::fs::remove_dir(&p).unwrap();
        let original = br#"{"port":9000,"hiddenTracks":["artist|song"],"hotkey":"Ctrl+Alt+K"}"#;
        std::fs::write(&p, original).unwrap();
        let saved = store.update(|s| {
            assert_eq!(*s, current);
            s.mode = Mode::Widget;
        }).unwrap();
        let expected = Settings { mode: Mode::Widget, ..current };
        assert_eq!(saved, expected);
        assert_eq!(store.get(), expected);
        assert_eq!(SettingsStore::load(p.clone()).get(), expected);
        assert_eq!(std::fs::read(p.with_extension("json.bak")).unwrap(), original);
    }

    #[test] fn failed_update_after_failed_read_does_not_change_current() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        let current = store.get();
        std::fs::remove_dir(&p).unwrap();
        let original = br#"{"port":9000,"hiddenTracks":["artist|song"]}"#;
        std::fs::write(&p, original).unwrap();
        let tmp = p.with_extension("json.tmp");
        std::fs::create_dir(&tmp).unwrap();
        assert!(store.update(|s| s.mode = Mode::Widget).is_err());
        assert_eq!(store.get(), current);
        assert_eq!(std::fs::read(&p).unwrap(), original);
        std::fs::remove_dir(&tmp).unwrap();
        let saved = store.update(|s| s.mode = Mode::Widget).unwrap();
        assert_eq!(saved, Settings { mode: Mode::Widget, ..current });
        assert_eq!(std::fs::read(p.with_extension("json.bak")).unwrap(), original);
    }

    #[test] fn failed_read_leaves_directory_and_disk_untouched() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("keep"), "original").unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved, Settings { api_token: saved.api_token.clone(), ..Settings::default() });
        assert!(p.is_dir());
        assert_eq!(std::fs::read(p.join("keep")).unwrap(), b"original");
        assert!(!p.with_extension("json.tmp").exists());
        assert!(!p.with_extension("json.bak").exists());
    }

    #[test] fn failed_read_backs_up_recovered_original_only_on_first_update() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        // A failed replacement must not consume the deferred backup.
        assert!(store.update(|s| s.port = 8000).is_err());
        std::fs::remove_dir(&p).unwrap();
        let original = br#"{"port":9000,"hiddenTracks":["artist|song"]}"#;
        std::fs::write(&p, original).unwrap();
        let saved = store.update(|s| s.port = 8000).unwrap();
        let backup = p.with_extension("json.bak");
        assert_eq!(std::fs::read(&backup).unwrap(), original);
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&p).unwrap()).unwrap(), saved);
        store.update(|s| s.port = 8001).unwrap();
        assert_eq!(std::fs::read(backup).unwrap(), original);
    }

    #[test] fn failed_read_update_succeeds_when_original_cannot_be_copied() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::create_dir(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        std::fs::remove_dir(&p).unwrap();
        let saved = store.update(|s| s.port = 8000).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), saved);
        assert!(!p.with_extension("json.bak").exists());
    }

    #[test] fn missing_file_is_created_with_defaults() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved, Settings { api_token: saved.api_token.clone(), ..Settings::default() });
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&p).unwrap()).unwrap(), saved);
        assert!(!p.with_extension("json.bak").exists());
    }

    #[cfg(windows)]
    #[test] fn sharing_violation_preserves_original_for_deferred_backup() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let original = br#"{"port":9000,"hiddenTracks":["artist|song"]}"#;
        std::fs::write(&p, original).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        let store = SettingsStore::load(p.clone());
        drop(lock);
        assert_eq!(std::fs::read(&p).unwrap(), original);
        assert!(!p.with_extension("json.tmp").exists());
        assert!(!p.with_extension("json.bak").exists());
        let saved = store.update(|s| s.port = 8000).unwrap();
        assert!(saved.hidden_tracks.is_empty());
        assert_eq!(saved.port, 8000);
        assert_eq!(std::fs::read(p.with_extension("json.bak")).unwrap(), original);
    }

    #[test] fn projection_serializes_rotation_and_token_publication() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(SettingsStore::load(dir.path().join("settings.json")));
        let hub = std::sync::Arc::new(crate::hub::Hub::new(Default::default()));
        let old = store.get().api_token;
        let writer = store.with_current(|settings| {
            assert!(store.current.try_write().is_err());
            let next = store.clone();
            let target = hub.clone();
            let writer = std::thread::spawn(move || {
                next.update(|s| { s.api_token = "b".repeat(64); s.global_offset_ms = 123; }).unwrap();
                next.with_current(|s| {
                    target.set_api_token(s.api_token.clone());
                    target.modify(|snap| crate::commands::project_settings(s, snap));
                });
            });
            hub.set_api_token(settings.api_token.clone());
            hub.modify(|snap| crate::commands::project_settings(settings, snap));
            writer
        });
        writer.join().unwrap();
        assert!(hub.authenticate_api_token(&old).is_none());
        assert!(hub.authenticate_api_token(&store.get().api_token).is_some());
        assert_eq!(hub.current().global_offset_ms, 123);
    }
    #[test] fn nested_bracket_keys_migrate_once_even_after_the_old_migration() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let json = serde_json::json!({
            "trackKeysMigrated": true,
            "trackOffsetsMs": {
                "artist|song )": 100, "artist|song)": 200, "artist|song": 250,
                "other|曲名））": -100, "a|song (live)": 75,
                "a|song (live) )": 150, "a|(intro)": 50,
                "a|song (": 60, "invalid )": 70
            },
            "hiddenTracks": ["artist|song )", "artist|song", "other|曲名））", "a|(intro)"]
        });
        std::fs::write(&p, serde_json::to_vec(&json).unwrap()).unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved.track_offsets_ms, HashMap::from([
            ("artist|song".into(), 250), ("other|曲名".into(), -100),
            ("a|song (live)".into(), 75), ("a|(intro)".into(), 50),
            ("a|song (".into(), 60), ("invalid )".into(), 70),
            ("artist|song )".into(), 100), ("a|song (live) )".into(), 150),
        ]));
        assert_eq!(saved.hidden_tracks, ["artist|song", "artist|song )", "a|(intro)", "other|曲名"]);
        let mut bytes = std::fs::read(&p).unwrap();
        let persisted: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(persisted["nestedBracketKeysVersion"], 1);
        bytes.push(b'\n');
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), saved);
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        // Once marked, even a newly saved literal unmatched closer must survive.
        let store = SettingsStore::load(p.clone());
        let updated = store.update(|s| { s.track_offsets_ms.insert("literal|song )".into(), 200); }).unwrap();
        assert_eq!(SettingsStore::load(p).get(), updated);
    }
    #[test] fn clean_upgrade_does_not_migrate_new_literal_closers_after_save() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let bytes = br#"{ "apiToken":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "trackKeysMigrated": true }"#;
        std::fs::write(&p, bytes).unwrap();
        let store = SettingsStore::load(p.clone());
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        let saved = store.update(|s| {
            for key in ["a|love song :)", "a|song )", "a|literal)"] {
                s.track_offsets_ms.insert(key.into(), 100);
                s.hidden_tracks.push(key.into());
            }
        }).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), saved);
        assert_eq!(std::fs::read(p).unwrap(), bytes);
    }
    #[test] fn fresh_settings_need_no_nested_bracket_key_migration() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let store = SettingsStore::load(p.clone());
        assert!(p.exists()); // The per-install API token is persisted on first load.
        let saved = store.update(|s| {
            s.track_offsets_ms.insert("literal|song )".into(), 100);
            s.hidden_tracks.push("literal|song )".into());
        }).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), saved);
        assert_eq!(std::fs::read(p).unwrap(), bytes);
    }

    #[test] fn api_token_persists_salvages_and_rotates_without_losing_fields() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let store = SettingsStore::load(p.clone());
        let first = store.get();
        assert_eq!(first.api_token.len(), 64);
        assert_eq!(SettingsStore::load(p.clone()).get(), first);
        assert!(!format!("{first:?}").contains(&first.api_token));
        let rotated = store.update(|s| s.api_token = new_api_token()).unwrap();
        assert_ne!(rotated.api_token, first.api_token);
        assert_eq!(SettingsStore::load(p.clone()).get(), rotated);
        for bad in [serde_json::json!(42), serde_json::json!("short"), serde_json::Value::Null] {
            std::fs::write(&p, serde_json::to_vec(&serde_json::json!({"apiToken":bad,"port":9000})).unwrap()).unwrap();
            let recovered = SettingsStore::load(p.clone()).get();
            assert_eq!(recovered.port, 9000);
            assert_eq!(recovered.api_token.len(), 64);
            assert_eq!(SettingsStore::load(p.clone()).get(), recovered);
        }
        std::fs::write(&p, serde_json::to_vec(&serde_json::json!({"apiToken":first.api_token,"port":"bad"})).unwrap()).unwrap();
        assert_eq!(SettingsStore::load(p).get().api_token, first.api_token);
    }

    #[test] fn missing_file_gives_defaults() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(SettingsStore::load(d.path().join("settings.json")).get().port, 7878);
    }
    #[test] fn missing_fields_default() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, r#"{"port":9000,"styles":{"widget":{"fontSizePx":30}}}"#).unwrap();
        let s = SettingsStore::load(p).get();
        assert_eq!(s.port, 9000);
        assert_eq!(s.hotkey, "Ctrl+Alt+L");
        assert!(s.hidden_tracks.is_empty());
        assert_eq!(s.styles.focus.line_count, 7);
        assert_eq!(s.styles.widget.font_size_px, 30);
        assert_eq!(s.styles.widget.preset, "glass");
    }
    #[test] fn legacy_bracketed_track_keys_migrate_without_overwriting_current_offsets() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let legacy = crate::normalize::match_key("artist|夜に駆ける（TV Size）");
        let json = serde_json::json!({
            "trackOffsetsMs": {
                legacy.clone(): 100,
                "artist|夜に駆ける": 250,
                "other|a  ［live］ b": -100,
                "artist|(intro)": 50,
                "invalid": 75,
            },
            "hiddenTracks": [legacy, "artist|夜に駆ける", "other|a  ［live］ b", "artist|(intro)"]
        });
        std::fs::write(&p, serde_json::to_vec(&json).unwrap()).unwrap();
        let store = SettingsStore::load(p.clone());
        let s = store.get();
        assert_eq!(s.track_offsets_ms, HashMap::from([
            ("artist|夜に駆ける".into(), 250), ("other|a b".into(), -100),
            ("artist|(intro)".into(), 50), ("invalid".into(), 75),
        ]));
        assert_eq!(s.hidden_tracks, ["artist|(intro)", "artist|夜に駆ける", "other|a b"]);
        store.update(|_| {}).unwrap();
        assert_eq!(SettingsStore::load(p).get(), s);
    }

    #[test] fn migration_preserves_fallback_titles_and_runs_once_across_loads() {
        use crate::normalize::track_key;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let keys: Vec<_> = ["(Intro) - Remastered 2011", "Artist - (Intro)", "(Intro) feat. X"]
            .into_iter().map(|title| track_key(&crate::model::Track {
                title: title.into(), artist: "Artist".into(), ..Default::default()
            })).collect();
        let offsets: HashMap<_, _> = keys.iter().cloned().map(|key| (key, 100)).collect();
        let mut legacy = serde_json::json!({ "trackOffsetsMs": offsets, "hiddenTracks": keys });
        legacy["trackOffsetsMs"]["artist|夜に駆ける(tv size)"] = serde_json::json!(250);
        legacy["hiddenTracks"].as_array_mut().unwrap().push(serde_json::json!("artist|夜に駆ける(tv size)"));
        std::fs::write(&p, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let store = SettingsStore::load(p.clone());
        let s = store.get();
        for key in keys {
            assert_eq!(s.track_offsets_ms.get(&key), Some(&100), "{key}");
            assert!(s.hidden_tracks.contains(&key), "{key}");
        }
        assert_eq!(s.track_offsets_ms.get("artist|夜に駆ける"), Some(&250));
        assert!(s.hidden_tracks.contains(&"artist|夜に駆ける".into()));
        // Loading alone must persist the migration marker, without a settings edit.
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(saved["trackKeysMigrated"], true);
        assert_eq!(SettingsStore::load(p.clone()).get(), s);
        // Keys written after migration (including ambiguous artist separators) stay untouched.
        let saved = store.update(|s| {
            s.track_offsets_ms.insert("artist|part|(intro) tail".into(), 75);
            s.hidden_tracks.push("artist|part|(intro) tail".into());
        }).unwrap();
        assert_eq!(SettingsStore::load(p).get(), saved);
    }

    #[test] fn salvage_unknown_enum_preserves_saved_songs_and_migration_marker() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let bytes = br#"{"mode":"grid","port":9000,"trackOffsetsMs":{"artist|song(tv size)":150},"hiddenTracks":["artist|song(tv size)"],"trackKeysMigrated":true}"#;
        std::fs::write(&p, bytes).unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved.mode, Mode::Focus);
        assert_eq!(saved.port, 9000);
        assert_eq!(saved.track_offsets_ms, HashMap::from([("artist|song(tv size)".into(), 150)]));
        assert_eq!(saved.hidden_tracks, ["artist|song(tv size)"]);
        assert!(saved.track_keys_migrated);
        let backup = d.path().join("settings.json.bak");
        assert_eq!(std::fs::read(&backup).unwrap(), bytes);
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&p).unwrap()).unwrap(), saved);
        assert_eq!(SettingsStore::load(p).get(), saved);
        assert_eq!(std::fs::read(backup).unwrap(), bytes);
    }
    #[test] fn salvage_wrong_type_keeps_other_fields_and_runs_legacy_migration() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let bytes = br#"{"port":"abc","hotkey":"Ctrl+Alt+K","trackOffsetsMs":{"artist|song(tv size)":200},"hiddenTracks":["artist|song(tv size)"]}"#;
        std::fs::write(&p, bytes).unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved.port, DEFAULT_PORT);
        assert_eq!(saved.hotkey, "Ctrl+Alt+K");
        assert_eq!(saved.track_offsets_ms, HashMap::from([("artist|song".into(), 200)]));
        assert_eq!(saved.hidden_tracks, ["artist|song"]);
        assert!(saved.track_keys_migrated);
        assert_eq!(std::fs::read(d.path().join("settings.json.bak")).unwrap(), bytes);
        assert_eq!(SettingsStore::load(p).get(), saved);
    }
    #[test] fn valid_legacy_file_uses_the_original_deserialization_and_migration() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let mut legacy = serde_json::to_value(Settings {
            port: 9000, hotkey: "Ctrl+Alt+K".into(), mode: Mode::Widget,
            spotify_client_id: Some("client".into()),
            romanize: Romanize { enabled: true, display: RomanDisplay::Replace },
            track_offsets_ms: HashMap::from([("artist|song(tv size)".into(), -150)]),
            hidden_tracks: vec!["artist|song(tv size)".into()], ..Default::default()
        }).unwrap();
        legacy.as_object_mut().unwrap().remove("trackKeysMigrated");
        legacy["styles"] = serde_json::json!({"widget":{"fontSizePx":31}});
        let bytes = serde_json::to_vec(&legacy).unwrap();
        let mut expected: Settings = serde_json::from_slice(&bytes).unwrap();
        expected.migrate_track_keys();
        expected.clamp();
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), expected);
        assert_eq!(SettingsStore::load(p).get(), expected);
        assert!(!d.path().join("settings.json.bak").exists());
    }
    #[test] fn valid_current_file_is_not_rewritten_but_migration_is_marked_in_memory() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let bytes = br#"{ "apiToken":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "trackKeysMigrated": true, "port": 9000, "trackOffsetsMs": {"artist|song":123}, "hiddenTracks":["artist|song"], "romanize":{"enabled":true} }"#;
        let mut expected: Settings = serde_json::from_slice(bytes).unwrap();
        expected.nested_bracket_keys_version = 1;
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), expected);
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        assert!(!d.path().join("settings.json.bak").exists());
    }
    #[test] fn salvage_preserves_valid_nested_fields_and_map_entries() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, br#"{"romanize":{"enabled":true,"display":"future"},"trackOffsetsMs":{"a|b":100,"c|d":"bad"},"trackKeysMigrated":true,"hiddenTracks":["a|b"]}"#).unwrap();
        let saved = SettingsStore::load(p).get();
        assert_eq!(saved.romanize, Romanize { enabled: true, display: RomanDisplay::Below });
        assert_eq!(saved.track_offsets_ms, HashMap::from([("a|b".into(), 100)]));
        assert_eq!(saved.hidden_tracks, ["a|b"]);
    }

    #[test] fn salvage_hidden_tracks_keeps_valid_elements_and_rewrites_once() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let bytes = br#"{"port":9000,"hiddenTracks":["a|b",5,null,"c|d"],"trackOffsetsMs":{"a|b":100,"bad":"oops","c|d":-200},"trackKeysMigrated":true}"#;
        std::fs::write(&p, bytes).unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved.hidden_tracks, ["a|b", "c|d"]);
        assert_eq!(saved.port, 9000);
        assert_eq!(saved.track_offsets_ms, HashMap::from([("a|b".into(), 100), ("c|d".into(), -200)]));
        assert!(saved.track_keys_migrated);
        let backup = d.path().join("settings.json.bak");
        assert_eq!(std::fs::read(&backup).unwrap(), bytes);
        let mut rewritten = std::fs::read(&p).unwrap();
        assert_eq!(serde_json::from_slice::<Settings>(&rewritten).unwrap(), saved);
        assert_ne!(rewritten, bytes);
        // Whitespace makes a second rewrite observable without relying on timestamps.
        rewritten.push(b'\n');
        std::fs::write(&p, &rewritten).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), saved);
        assert_eq!(std::fs::read(&p).unwrap(), rewritten);
        assert_eq!(std::fs::read(backup).unwrap(), bytes);
    }
    #[test] fn salvage_hidden_tracks_with_no_valid_elements_uses_empty_list() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, br#"{"port":9000,"hiddenTracks":[5,null,{}],"trackKeysMigrated":true}"#).unwrap();
        let saved = SettingsStore::load(p).get();
        assert!(saved.hidden_tracks.is_empty());
        assert_eq!(saved.port, 9000);
    }
    #[test] fn salvage_array_in_scalar_field_keeps_other_settings() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, br#"{"port":[5,null],"hiddenTracks":["a|b"],"trackOffsetsMs":{"a|b":150},"trackKeysMigrated":true}"#).unwrap();
        let saved = SettingsStore::load(p).get();
        assert_eq!(saved.port, DEFAULT_PORT);
        assert_eq!(saved.hidden_tracks, ["a|b"]);
        assert_eq!(saved.track_offsets_ms, HashMap::from([("a|b".into(), 150)]));
    }
    #[test] fn salvage_hidden_tracks_still_runs_legacy_migration() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, br#"{"hiddenTracks":["artist|song(tv size)",5,null,"c|d"],"trackOffsetsMs":{"artist|song(tv size)":150}}"#).unwrap();
        let saved = SettingsStore::load(p.clone()).get();
        assert_eq!(saved.hidden_tracks, ["artist|song", "c|d"]);
        assert_eq!(saved.track_offsets_ms, HashMap::from([("artist|song".into(), 150)]));
        assert!(saved.track_keys_migrated);
        assert_eq!(SettingsStore::load(p).get(), saved);
    }
    #[test] fn invalid_style_field_preserves_other_fields_and_widget() {
        for (field, bad) in [("effect", serde_json::json!("glow")), ("fontSizePx", serde_json::json!("big"))] {
            let mut focus = Style::spotlight();
            focus.font_family = "Custom font".into();
            focus.font_size_px = 60;
            focus.line_count = 5;
            focus.text_color = "#123456".into();
            focus.highlight_color = "#ABCDEF".into();
            focus.effect = TextEffect::Outline;
            let mut widget = Style::glass();
            widget.font_family = "Custom widget".into();
            widget.font_size_px = 35;
            let mut json = serde_json::json!({"styles":{"focus":focus,"widget":widget}});
            json["styles"]["focus"][field] = bad;
            if field == "effect" { focus.effect = Style::spotlight().effect; }
            else { focus.font_size_px = Style::spotlight().font_size_px; }
            let saved: Settings = serde_json::from_value(json).unwrap();
            assert_eq!(saved.styles.focus, focus, "{field}");
            assert_eq!(saved.styles.widget, widget, "{field}");
        }
    }
    #[test] fn non_object_focus_style_uses_default() {
        for focus in [serde_json::json!(5), serde_json::json!(null), serde_json::json!([]), serde_json::json!("bad")] {
            let saved: Settings = serde_json::from_value(serde_json::json!({"styles":{"focus":focus,"widget":{"fontSizePx":35}}})).unwrap();
            assert_eq!(saved.styles.focus, Style::spotlight());
            assert_eq!(saved.styles.widget, Style { font_size_px: 35, ..Style::glass() });
        }
    }
    #[test] fn valid_arrays_and_styles_roundtrip_without_recovery_or_rewrite() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let expected = Settings {
            port: 9000,
            hidden_tracks: vec!["a|b".into(), "c|d".into()],
            track_offsets_ms: HashMap::from([("a|b".into(), 150)]),
            styles: Styles {
                focus: Style { font_family: "Custom font".into(), font_size_px: 60, line_count: 5,
                    effect: TextEffect::Outline, ..Style::spotlight() },
                widget: Style { font_size_px: 35, ..Style::glass() },
            },
            ..Default::default()
        };
        let mut bytes = serde_json::to_vec(&expected).unwrap();
        bytes.push(b'\n');
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(SettingsStore::load(p.clone()).get(), expected);
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        assert!(!d.path().join("settings.json.bak").exists());
        assert_eq!(serde_json::from_slice::<Settings>(&bytes).unwrap(), expected);
    }

    #[test] fn corrupt_file_backed_up() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        std::fs::write(&p, "{not json").unwrap();
        let s = SettingsStore::load(p.clone()).get();
        assert_eq!(s, Settings { api_token: s.api_token.clone(), ..Settings::default() });
        assert_eq!(std::fs::read_to_string(d.path().join("settings.json.bak")).unwrap(), "{not json");
    }
    #[test] fn offset_clamped() {
        let d = tempfile::tempdir().unwrap();
        let st = SettingsStore::load(d.path().join("settings.json"));
        assert_eq!(st.update(|s| s.global_offset_ms = 5000).unwrap().global_offset_ms, 2000);
        assert_eq!(st.update(|s| s.styles.focus.line_count = 0).unwrap().styles.focus.line_count, 1);
    }
    #[test] fn roundtrip() {
        let d = tempfile::tempdir().unwrap(); let p = d.path().join("settings.json");
        let st = SettingsStore::load(p.clone());
        let saved = st.update(|s| { s.mode = Mode::Widget; s.track_offsets_ms.insert("a|b".into(), 300); }).unwrap();
        assert_eq!(SettingsStore::load(p).get(), saved);
    }
    #[test] fn romanize_defaults_off_below() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.romanize, Romanize { enabled: false, display: RomanDisplay::Below });
    }
    #[test] fn romanize_partial_patch_keeps_display() {
        let s: Settings = serde_json::from_str(r#"{"romanize":{"enabled":true}}"#).unwrap();
        assert!(s.romanize.enabled);
        assert_eq!(s.romanize.display, RomanDisplay::Below);
    }
    #[test] fn romanize_json_shape() {
        let v = serde_json::to_value(Romanize { enabled: true, display: RomanDisplay::Replace }).unwrap();
        assert_eq!(v, serde_json::json!({"enabled": true, "display": "replace"}));
    }

    #[test] fn nudge_hotkeys_default_disabled_and_persist() {
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.nudge_earlier_hotkey, "");
        assert_eq!(defaults.nudge_later_hotkey, "");
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let st = SettingsStore::load(p.clone());
        let saved = st.update(|s| {
            s.nudge_earlier_hotkey = "Ctrl+Alt+F7".into();
            s.nudge_later_hotkey = "Ctrl+Alt+F8".into();
        }).unwrap();
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["nudgeEarlierHotkey"], "Ctrl+Alt+F7");
        assert_eq!(json["nudgeLaterHotkey"], "Ctrl+Alt+F8");
        assert_eq!(SettingsStore::load(p).get(), saved);
    }
    #[test] fn hide_lyrics_hotkey_defaults_disabled_and_persists() {
        let old: Settings = serde_json::from_str(r#"{"hotkey":"Ctrl+Alt+K"}"#).unwrap();
        assert_eq!(old.hide_lyrics_hotkey, "");
        assert_eq!(Settings::default().hide_lyrics_hotkey, "");
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let st = SettingsStore::load(p.clone());
        let saved = st.update(|s| s.hide_lyrics_hotkey = "Ctrl+Alt+F9".into()).unwrap();
        assert_eq!(serde_json::to_value(&saved).unwrap()["hideLyricsHotkey"], "Ctrl+Alt+F9");
        assert_eq!(SettingsStore::load(p).get(), saved);
    }
    #[test] fn custom_css_defaults_and_roundtrips_per_layout() {
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.styles.focus.custom_css, "");
        assert_eq!(defaults.styles.widget.custom_css, "");
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.json");
        let store = SettingsStore::load(path.clone());
        let saved = store.update(|s| {
            s.styles.focus.custom_css = ".om-line { color: red }".into();
            s.styles.widget.custom_css = ".om-word { letter-spacing: 1px }".into();
        }).unwrap();
        assert_eq!(SettingsStore::load(path).get(), saved);
    }

    #[test] fn custom_css_invalid_or_oversized_salvaged_per_field() {
        for bad in [serde_json::json!("x".repeat(MAX_CUSTOM_CSS_BYTES + 1)),
                    serde_json::json!("é".repeat(MAX_CUSTOM_CSS_BYTES / 2 + 1)),
                    serde_json::json!(42), serde_json::json!(null), serde_json::json!({})] {
            let json = serde_json::json!({"styles": {
                "focus": {"customCss": bad, "fontSizePx": 60, "effect": "outline", "karaoke": "words"},
                "widget": {"customCss": "/* kept */", "fontSizePx": 35}
            }});
            let d = tempfile::tempdir().unwrap();
            let path = d.path().join("settings.json");
            std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
            let saved = SettingsStore::load(path).get();
            assert_eq!(saved.styles.focus.custom_css, "");
            assert_eq!(saved.styles.focus.font_size_px, 60);
            assert_eq!(saved.styles.focus.effect, TextEffect::Outline);
            assert_eq!(saved.styles.focus.karaoke, Karaoke::Words);
            assert_eq!(saved.styles.widget.custom_css, "/* kept */");
            assert_eq!(saved.styles.widget.font_size_px, 35);
            let mut corrupt = json;
            corrupt["port"] = serde_json::json!("bad");
            let recovered = salvage_settings(&serde_json::to_vec(&corrupt).unwrap()).unwrap();
            assert_eq!(recovered.styles, saved.styles);
        }
    }

    #[test] fn custom_css_byte_cap_applies_to_updates() {
        let d = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(d.path().join("settings.json"));
        let saved = store.update(|s| s.styles.focus.custom_css = "x".repeat(MAX_CUSTOM_CSS_BYTES)).unwrap();
        assert_eq!(saved.styles.focus.custom_css.len(), MAX_CUSTOM_CSS_BYTES);
        let saved = store.update(|s| {
            s.styles.focus.custom_css.push('x');
            s.styles.focus.font_size_px = 60;
        }).unwrap();
        assert!(saved.styles.focus.custom_css.is_empty());
        assert_eq!(saved.styles.focus.font_size_px, 60);
    }

    #[test] fn karaoke_defaults_roundtrips_and_salvages_per_field() {
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.styles.focus.karaoke, Karaoke::Off);
        assert_eq!(defaults.styles.widget.karaoke, Karaoke::Off);
        for mode in [Karaoke::Off, Karaoke::Words, Karaoke::Estimated] {
            let d = tempfile::tempdir().unwrap();
            let path = d.path().join("settings.json");
            let store = SettingsStore::load(path.clone());
            let saved = store.update(|s| s.styles.widget.karaoke = mode).unwrap();
            assert_eq!(SettingsStore::load(path).get(), saved);
        }
        for bad in [serde_json::json!("future"), serde_json::json!(5), serde_json::json!(null)] {
            let json = serde_json::json!({"port":"bad","styles":{
                "focus":{"karaoke":bad,"fontSizePx":60,"effect":"outline"},
                "widget":{"karaoke":"estimated","fontSizePx":35}
            }});
            let saved = salvage_settings(&serde_json::to_vec(&json).unwrap()).unwrap();
            assert_eq!(saved.styles.focus.karaoke, Karaoke::Off);
            assert_eq!(saved.styles.focus.font_size_px, 60);
            assert_eq!(saved.styles.focus.effect, TextEffect::Outline);
            assert_eq!(saved.styles.widget.karaoke, Karaoke::Estimated);
            assert_eq!(saved.styles.widget.font_size_px, 35);
        }
    }

}
