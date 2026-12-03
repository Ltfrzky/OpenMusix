pub mod merger;
pub mod spotify;
pub mod system;
pub mod mpris_parse;
pub mod macos_parse;
#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;

use crate::hub::Hub;
use crate::model::Track;
use std::sync::Arc;
use tokio::sync::mpsc;

/// One reading from a playback source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSnapshot {
    pub track: Track,
    pub position_ms: u64,
    pub sampled_at: i64,
    pub is_playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackEvent {
    /// The OS media session.
    System(Option<SourceSnapshot>),
    Spotify { generation: u64, snapshot: Option<SourceSnapshot> },
    /// Retry lyrics only if this track is still current when the request is handled.
    ReloadLyrics { track_key: String },
}

/// Start the OS media source for this platform. It sends `PlaybackEvent::System` on change.
#[cfg(windows)]
pub fn spawn_system_source(tx: mpsc::Sender<PlaybackEvent>, hub: Arc<Hub>) {
    windows::spawn_windows_source(tx, hub);
}

#[cfg(target_os = "linux")]
pub fn spawn_system_source(tx: mpsc::Sender<PlaybackEvent>, hub: Arc<Hub>) {
    linux::spawn_linux_source(tx, hub);
}

#[cfg(target_os = "macos")]
pub fn spawn_system_source(tx: mpsc::Sender<PlaybackEvent>, hub: Arc<Hub>) {
    macos::spawn_macos_source(tx, hub);
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn spawn_system_source(_tx: mpsc::Sender<PlaybackEvent>, _hub: Arc<Hub>) {
    tracing::warn!("no OS media source on this platform yet; only Spotify is available");
}

/// Return the blind retry count after a thumbnail read, or None to skip it.
/// A new track always starts at one, even if the hub still has the previous art.
/// Property changes bypass the five-attempt blind budget without spending it.
pub fn next_thumbnail_attempt(track_changed: bool, has_art: bool, props_changed: bool, tries: u8) -> Option<u8> {
    if track_changed {
        Some(1)
    } else if !has_art && props_changed {
        Some(tries)
    } else if !has_art && tries < 5 {
        Some(tries + 1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::next_thumbnail_attempt;

    #[test]
    fn thumbnail_retries_until_delayed_art_arrives() {
        let first = next_thumbnail_attempt(true, false, false, 0).unwrap();
        assert_eq!(first, 1);
        // The first read had no thumbnail (or failed); the next reading has art.
        let second = next_thumbnail_attempt(false, false, false, first).unwrap();
        assert_eq!(second, 2);
        assert_eq!(next_thumbnail_attempt(false, true, false, second), None);
    }

    #[test]
    fn thumbnail_retries_are_bounded_and_reset_on_track_change() {
        let mut tries = 0;
        for expected in 1..=5 {
            tries = next_thumbnail_attempt(expected == 1, false, false, tries).unwrap();
            assert_eq!(tries, expected);
        }
        assert_eq!(next_thumbnail_attempt(false, false, false, tries), None);
        assert_eq!(next_thumbnail_attempt(false, false, false, u8::MAX), None);
        // Reset despite an exhausted budget or the previous track's art.
        assert_eq!(next_thumbnail_attempt(true, false, false, tries), Some(1));
        tries = next_thumbnail_attempt(true, true, false, tries).unwrap();
        assert_eq!(tries, 1);
        assert_eq!(next_thumbnail_attempt(false, false, false, tries), Some(2));
    }

    #[test]
    fn thumbnail_with_existing_art_never_retries() {
        for tries in 0..=5 {
            assert_eq!(next_thumbnail_attempt(false, true, false, tries), None);
        }
    }

    #[test]
    fn thumbnail_property_events_bypass_exhausted_budget_without_spending_it() {
        for tries in [0, 2, 5, u8::MAX] {
            assert_eq!(next_thumbnail_attempt(false, false, true, tries), Some(tries));
            assert_eq!(next_thumbnail_attempt(false, true, true, tries), None);
        }
    }

    #[test]
    fn thumbnail_new_subscription_checks_missing_art_even_for_same_track() {
        // Each new subscription starts with a pending property read, including
        // a session switch whose title/artist/album match the previous session.
        let tries = next_thumbnail_attempt(false, false, true, 5).unwrap();
        assert_eq!(tries, 5);
        // After consuming the flag, unrelated wakes still respect the budget.
        assert_eq!(next_thumbnail_attempt(false, false, false, tries), None);
        // A different track resets the budget, including on a property event.
        assert_eq!(next_thumbnail_attempt(true, true, true, tries), Some(1));
    }
}
