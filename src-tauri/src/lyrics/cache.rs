//! On-disk lyrics cache: one JSON file per track key, TTL by result kind.
use crate::model::LyricsResult;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const NOT_FOUND_TTL: Duration = Duration::from_secs(7 * 86_400);
const DURATION_TOLERANCE_MS: u64 = 3000;
const FOUND_TTL: Duration = Duration::from_secs(30 * 86_400);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    /// Unix seconds.
    stored_at: u64,
    /// Duration (ms) of the track the lookup was made for. Entries only answer for
    /// tracks within the 3 s guard, so live/remastered versions never share lyrics.
    #[serde(default)]
    duration_ms: Option<u64>,
    result: LyricsResult,
}

impl Entry {
    fn expired(&self, now: SystemTime) -> bool {
        let ttl = if self.result == LyricsResult::NotFound { NOT_FOUND_TTL } else { FOUND_TTL };
        secs(now).saturating_sub(self.stored_at) > ttl.as_secs()
    }
}

pub struct LyricsCache {
    dir: PathBuf,
    mutation: Mutex<State>,
}

#[derive(Default)]
struct State {
    epoch: u64,
    invalidations: HashMap<String, u64>,
    next_sequence: u64,
    last_writes: HashMap<String, u64>,
}

/// Captured before a lookup; invalidation, clear, or a newer successful write revokes it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CacheToken {
    epoch: u64,
    invalidations: u64,
    sequence: u64,
}

impl State {
    fn token(&mut self, key: &str) -> CacheToken {
        self.next_sequence += 1;
        CacheToken { epoch: self.epoch, invalidations: self.invalidations.get(key).copied().unwrap_or(0), sequence: self.next_sequence }
    }
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl LyricsCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, mutation: Mutex::new(State::default()) }
    }

    pub(super) fn token(&self, key: &str) -> CacheToken {
        self.mutation.lock().expect("lyrics cache mutation lock").token(key)
    }

    fn path(&self, key: &str) -> PathBuf {
        let h = Sha256::digest(key.as_bytes());
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(format!("{hex}.json"))
    }

    pub fn get(&self, key: &str, duration_ms: Option<u64>, now: SystemTime) -> Option<LyricsResult> {
        let bytes = std::fs::read(self.path(key)).ok()?;
        let e: Entry = serde_json::from_slice(&bytes).ok()?;
        match (e.duration_ms, duration_ms) {
            (Some(a), Some(b)) if a.abs_diff(b) > DURATION_TOLERANCE_MS => return None,
            // Stored without a duration (name-only match); re-check now that we know it.
            (None, Some(_)) => return None,
            _ => {}
        }
        (!e.expired(now)).then_some(e.result)
    }

    /// Remove expired or unreadable JSON entries; leave in-progress writes alone.
    pub fn prune(&self, now: SystemTime) -> usize {
        self.prune_with(now, || {})
    }

    fn prune_with(&self, now: SystemTime, mut after_read: impl FnMut()) -> usize {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound { tracing::warn!("lyrics cache prune failed: {e}"); }
                return 0;
            }
        };
        let mut removed = 0;
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => { tracing::warn!("lyrics cache entry unreadable: {e}"); continue; }
            };
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let _guard = self.mutation.lock().expect("lyrics cache mutation lock");
            let expired = std::fs::read(&path).ok()
                .and_then(|bytes| serde_json::from_slice::<Entry>(&bytes).ok())
                .is_none_or(|entry| entry.expired(now));
            after_read();
            if expired {
                match std::fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(e) => tracing::warn!("lyrics cache prune could not remove {}: {e}", path.display()),
                }
            }
        }
        removed
    }

    #[cfg(test)]
    pub fn put(&self, key: &str, r: &LyricsResult, duration_ms: Option<u64>, now: SystemTime) {
        self.put_if_valid(key, self.token(key), r, duration_ms, now);
    }

    /// Check and write under the same lock so invalidated or older lookups cannot restore old lyrics.
    /// Best effort: failures are logged and ignored (the cache is an optimisation).
    pub(super) fn put_if_valid(&self, key: &str, token: CacheToken, r: &LyricsResult, duration_ms: Option<u64>, now: SystemTime) {
        let mut state = self.mutation.lock().expect("lyrics cache mutation lock");
        if state.epoch != token.epoch
            || state.invalidations.get(key).copied().unwrap_or(0) != token.invalidations
            || state.last_writes.get(key).is_some_and(|&sequence| sequence > token.sequence) { return; }
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            let path = self.path(key);
            let tmp = path.with_extension("tmp");
            let data = serde_json::to_vec(&Entry { stored_at: secs(now), duration_ms, result: r.clone() })?;
            std::fs::write(&tmp, data)?;
            std::fs::rename(&tmp, &path)
        };
        if let Err(e) = write() {
            tracing::warn!("lyrics cache write failed: {e}");
        } else {
            state.last_writes.insert(key.to_owned(), token.sequence);
        }
    }

    pub fn remove(&self, key: &str) -> std::io::Result<()> {
        let mut state = self.mutation.lock().expect("lyrics cache mutation lock");
        // Revoke in-flight writes even if removing the file fails.
        *state.invalidations.entry(key.to_owned()).or_default() += 1;
        state.last_writes.remove(key);
        match std::fs::remove_file(self.path(key)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    pub fn clear(&self) -> std::io::Result<()> {
        let mut state = self.mutation.lock().expect("lyrics cache mutation lock");
        state.epoch += 1;
        state.invalidations.clear();
        state.last_writes.clear();
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LyricLine;
    use std::time::Duration;
    const DAY: u64 = 86_400;
    fn t0() -> SystemTime { SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000) }

    #[test] fn not_found_expires_after_7_days() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        c.put("k", &LyricsResult::NotFound, None, t0());
        assert!(c.get("k", None, t0() + Duration::from_secs(6 * DAY)).is_some());
        assert!(c.get("k", None, t0() + Duration::from_secs(7 * DAY + 1)).is_none());
    }
    #[test] fn synced_survives_7_days() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        let r = LyricsResult::Synced(vec![LyricLine { time_ms: 1, text: "a".into(), words: vec![] }]);
        c.put("k", &r, Some(200_000), t0());
        assert_eq!(c.get("k", Some(200_000), t0() + Duration::from_secs(8 * DAY)), Some(r));
    }
    #[test] fn corrupt_entry_is_miss() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        c.put("k", &LyricsResult::NotFound, None, t0());
        for e in std::fs::read_dir(d.path()).unwrap() { std::fs::write(e.unwrap().path(), "{oops").unwrap(); }
        assert!(c.get("k", None, t0()).is_none());
    }
    #[test] fn different_duration_is_a_miss() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        let r = LyricsResult::Synced(vec![LyricLine { time_ms: 1, text: "a".into(), words: vec![] }]);
        c.put("k", &r, Some(200_000), t0());
        assert!(c.get("k", Some(262_000), t0()).is_none(), "live version must not reuse studio lyrics");
        assert_eq!(c.get("k", Some(202_500), t0()), Some(r.clone()));
        assert_eq!(c.get("k", None, t0()), Some(r));
    }
    #[test] fn not_found_for_one_version_does_not_block_another() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        c.put("k", &LyricsResult::NotFound, Some(262_000), t0());
        assert!(c.get("k", Some(200_000), t0()).is_none());
    }
    #[test] fn entry_without_duration_is_rechecked_once_duration_known() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        c.put("k", &LyricsResult::NotFound, None, t0());
        assert!(c.get("k", Some(200_000), t0()).is_none());
    }
    #[test] fn prune_uses_result_ttls_and_preserves_survivors_and_temporary_files() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        let now = t0() + Duration::from_secs(40 * DAY);
        let synced = LyricsResult::Synced(vec![LyricLine { time_ms: 1, text: "hi".into(), words: vec![] }]);
        for (key, result, age) in [
            ("miss-old", &LyricsResult::NotFound, 8), ("miss-new", &LyricsResult::NotFound, 6),
            ("sync-old", &synced, 31), ("sync-new", &synced, 29),
            ("miss-boundary", &LyricsResult::NotFound, 7), ("sync-boundary", &synced, 30),
        ] { c.put(key, result, Some(200_000), now - Duration::from_secs(age * DAY)); }
        std::fs::write(d.path().join("corrupt.json"), "oops").unwrap();
        std::fs::write(d.path().join("fresh.tmp"), "pending").unwrap();
        assert_eq!(c.prune(now), 3);
        for key in ["miss-old", "sync-old"] { assert!(!c.path(key).exists()); }
        assert!(!d.path().join("corrupt.json").exists());
        assert!(d.path().join("fresh.tmp").exists());
        for key in ["miss-new", "miss-boundary"] { assert_eq!(c.get(key, Some(200_000), now), Some(LyricsResult::NotFound)); }
        for key in ["sync-new", "sync-boundary"] { assert_eq!(c.get(key, Some(200_000), now), Some(synced.clone())); }
        assert_eq!(c.prune(now), 0);
        assert_eq!(LyricsCache::new(d.path().join("missing")).prune(now), 0);
    }
    #[test] fn prune_never_removes_a_concurrent_put() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().into());
        c.put("k", &LyricsResult::NotFound, None, t0());
        let now = t0() + Duration::from_secs(8 * DAY);
        let fresh = LyricsResult::Synced(vec![LyricLine { time_ms: 1, text: "fresh".into(), words: vec![] }]);
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                barrier.wait();
                c.put("k", &fresh, None, now);
            });
            assert_eq!(c.prune_with(now, || {
                // Pause after reading the expired entry, then start the competing write.
                let locked = c.mutation.try_lock().is_err();
                barrier.wait();
                assert!(locked, "prune must hold the write lock from read through removal");
            }), 1);
            writer.join().unwrap();
        });
        assert_eq!(c.get("k", None, now), Some(fresh));
        assert_eq!(c.prune(now), 0);
    }
    #[test] fn clear_empties() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().join("sub"));
        c.put("k", &LyricsResult::NotFound, None, t0()); c.clear().unwrap();
        assert!(c.get("k", None, t0()).is_none());
    }
    #[test] fn failed_newer_write_allows_older_write() {
        let d = tempfile::tempdir().unwrap(); let c = LyricsCache::new(d.path().join("cache"));
        let old = c.token("k");
        let newer = c.token("k");
        // A file at the cache directory path makes the later write fail deterministically.
        std::fs::write(&c.dir, "blocked").unwrap();
        c.put_if_valid("k", newer, &LyricsResult::NotFound, Some(210_000), t0());
        std::fs::remove_file(&c.dir).unwrap();
        let result = LyricsResult::PlainOnly("old".into());
        c.put_if_valid("k", old, &result, Some(200_000), t0());
        assert_eq!(c.get("k", Some(200_000), t0()), Some(result));
    }
}
