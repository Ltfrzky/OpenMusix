//! Source precedence: the PC wins; Spotify refines the same track or fills in when the PC is idle.
use super::SourceSnapshot;
use crate::lyrics::matching::artists_overlap;
use crate::model::{NowPlaying, Source};
use crate::normalize::{clean_artist, clean_title, match_key, track_key};

const DURATION_TOLERANCE_MS: u64 = 3000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub now: Option<NowPlaying>,
    /// Whether Spotify's data is on screen (drives its poll cadence).
    pub spotify_used: bool,
}

fn from(s: &SourceSnapshot, source: Source) -> NowPlaying {
    NowPlaying {
        track: s.track.clone(),
        position_ms: s.position_ms,
        sampled_at: s.sampled_at,
        is_playing: s.is_playing,
        source,
    }
}

pub fn merge(win: Option<&SourceSnapshot>, sp: Option<&SourceSnapshot>) -> Merged {
    let sp_playing = sp.filter(|s| s.is_playing);
    if let Some(w) = win.filter(|w| w.is_playing) {
        if let Some(s) = sp_playing.filter(|s| {
            match (s.track.duration_ms, w.track.duration_ms) {
                (Some(a), Some(b)) if a.abs_diff(b) > DURATION_TOLERANCE_MS => return false,
                _ => {}
            }
            track_key(&s.track) == track_key(&w.track)
                || (match_key(&clean_title(&s.track.title, &s.track.artist))
                    == match_key(&clean_title(&w.track.title, &w.track.artist))
                    && artists_overlap(&match_key(&clean_artist(&s.track.artist)),
                        &match_key(&clean_artist(&w.track.artist))))
        }) {
            let mut n = from(w, Source::Spotify);
            n.position_ms = s.position_ms;
            n.sampled_at = s.sampled_at;
            n.track.duration_ms = s.track.duration_ms.or(w.track.duration_ms);
            n.track.art_url = s.track.art_url.clone().or_else(|| w.track.art_url.clone());
            if n.track.album.is_none() {
                n.track.album = s.track.album.clone();
            }
            return Merged { now: Some(n), spotify_used: true };
        }
        return Merged { now: Some(from(w, Source::System)), spotify_used: false };
    }
    if let Some(s) = sp_playing {
        return Merged { now: Some(from(s, Source::Spotify)), spotify_used: true };
    }
    if let Some(w) = win {
        return Merged { now: Some(from(w, Source::System)), spotify_used: false };
    }
    Merged { now: sp.map(|s| from(s, Source::Spotify)), spotify_used: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;
    fn snap(title: &str, playing: bool, pos: u64, dur: Option<u64>) -> SourceSnapshot {
        SourceSnapshot { track: Track { title: title.into(), artist: "A".into(), duration_ms: dur, ..Default::default() },
            position_ms: pos, sampled_at: 1000, is_playing: playing }
    }
    #[test] fn windows_only() {
        let m = merge(Some(&snap("S", true, 5, None)), None);
        assert_eq!(m.now.unwrap().source, Source::System); assert!(!m.spotify_used);
    }
    #[test] fn spotify_refines_same_track() {
        let mut sp = snap("S - Remastered", true, 61_000, Some(200_000));
        sp.track.art_url = Some("https://i.scdn.co/x".into());
        let m = merge(Some(&snap("S", true, 60_500, None)), Some(&sp));
        let n = m.now.unwrap();
        assert_eq!(n.position_ms, 61_000); assert_eq!(n.source, Source::Spotify);
        assert_eq!(n.track.duration_ms, Some(200_000)); assert_eq!(n.track.art_url.as_deref(), Some("https://i.scdn.co/x"));
        assert_eq!(n.track.title, "S"); assert!(m.spotify_used);
    }
    #[test] fn pc_wins_on_conflicting_durations_with_equal_keys() {
        let mut pc = snap("Song", true, 5, Some(240_000)); pc.track.art_url = Some("pc-art".into());
        let mut sp = snap("Song", true, 10, Some(200_000)); sp.track.art_url = Some("spotify-art".into());
        sp.sampled_at = 2000;
        assert_eq!(track_key(&pc.track), track_key(&sp.track));
        let m = merge(Some(&pc), Some(&sp));
        assert_eq!(m.now.unwrap(), from(&pc, Source::System)); assert!(!m.spotify_used);
    }
    #[test] fn pc_wins_on_conflicting_durations_with_cleaned_title_and_overlapping_artist() {
        let pc = snap("Song (Official Video)", true, 5, Some(240_000));
        let mut sp = snap("Song - Remastered", true, 10, Some(200_000)); sp.track.artist = "A, B".into();
        assert_ne!(track_key(&pc.track), track_key(&sp.track));
        let m = merge(Some(&pc), Some(&sp));
        assert_eq!(m.now.unwrap(), from(&pc, Source::System)); assert!(!m.spotify_used);
    }
    #[test] fn spotify_refinement_duration_boundary() {
        for artist in ["A", "A, B"] {
            for (duration, refines) in [(203_000, true), (203_001, false), (197_000, true), (196_999, false)] {
                let pc = snap("Song", true, 5, Some(200_000));
                let mut sp = snap("Song", true, 10, Some(duration)); sp.track.artist = artist.into();
                let m = merge(Some(&pc), Some(&sp));
                assert_eq!(m.spotify_used, refines, "{artist} / {duration}");
                if refines {
                    let n = m.now.unwrap(); assert_eq!(n.source, Source::Spotify);
                    assert_eq!(n.position_ms, sp.position_ms); assert_eq!(n.track.duration_ms, Some(duration));
                } else {
                    assert_eq!(m.now.unwrap(), from(&pc, Source::System));
                }
            }
        }
    }
    #[test] fn spotify_refines_with_unknown_duration() {
        for (pc_dur, sp_dur) in [(Some(200_000), None), (None, Some(200_000)), (None, None)] {
            let pc = snap("Song", true, 5, pc_dur); let sp = snap("Song", true, 10, sp_dur);
            let m = merge(Some(&pc), Some(&sp)); let n = m.now.unwrap();
            assert_eq!(n.source, Source::Spotify); assert!(m.spotify_used);
            assert_eq!(n.position_ms, sp.position_ms); assert_eq!(n.track.duration_ms, sp_dur.or(pc_dur));
        }
    }
    #[test] fn spotify_when_pc_paused_or_idle_despite_conflicting_duration() {
        let pc = snap("Song", false, 5, Some(240_000)); let sp = snap("Song", true, 10, Some(200_000));
        for win in [Some(&pc), None] {
            let m = merge(win, Some(&sp));
            assert_eq!(m.now.unwrap(), from(&sp, Source::Spotify)); assert!(m.spotify_used);
        }
    }
    #[test] fn pc_wins_on_different_track() {
        let m = merge(Some(&snap("A", true, 0, None)), Some(&snap("B", true, 0, None)));
        let n = m.now.unwrap(); assert_eq!(n.track.title, "A"); assert_eq!(n.source, Source::System); assert!(!m.spotify_used);
    }
    #[test] fn spotify_refines_multi_artist_tracks() {
        for (pc_artist, sp_artist, pc_title, sp_title) in [("A", "A, B", "Song", "Song"),
            ("A, B", "A", "Song", "Song"), ("A - Topic", "a, B", "Song (Official Video)", "song - Remastered")] {
            let mut pc = snap(pc_title, true, 60_500, Some(199_000));
            pc.track.artist = pc_artist.into(); pc.track.album = Some("PC album".into());
            pc.track.art_url = Some("pc-art".into());
            let mut sp = snap(sp_title, true, 61_000, Some(200_000));
            sp.track.artist = sp_artist.into(); sp.track.album = Some("Spotify album".into());
            sp.track.art_url = Some("spotify-art".into()); sp.sampled_at = 2000;
            let m = merge(Some(&pc), Some(&sp)); let n = m.now.unwrap();
            assert_eq!(n.source, Source::Spotify, "{pc_artist} / {sp_artist}"); assert!(m.spotify_used);
            assert_eq!(n.position_ms, sp.position_ms); assert_eq!(n.sampled_at, sp.sampled_at);
            assert_eq!(n.track.duration_ms, sp.track.duration_ms); assert_eq!(n.track.art_url, sp.track.art_url);
            assert_eq!(n.track.album, pc.track.album);
            assert_eq!(n.track.title, pc.track.title); assert_eq!(n.track.artist, pc.track.artist);
            assert_eq!(track_key(&n.track), track_key(&pc.track));
        }
    }
    #[test] fn multi_artist_metadata_fallbacks() {
        let mut pc = snap("Song", true, 5, Some(200_000)); pc.track.art_url = Some("pc-art".into());
        let mut sp = snap("Song", true, 10, None); sp.track.artist = "A, B".into();
        sp.track.album = Some("Spotify album".into());
        let m = merge(Some(&pc), Some(&sp)); let n = m.now.unwrap();
        assert_eq!(n.source, Source::Spotify); assert!(m.spotify_used);
        assert_eq!(n.track.duration_ms, pc.track.duration_ms); assert_eq!(n.track.art_url, pc.track.art_url);
        assert_eq!(n.track.album, sp.track.album);
    }
    #[test] fn pc_wins_on_different_cleaned_titles() {
        let pc = snap("Song (Official Video)", true, 5, None);
        let mut sp = snap("Other - Remastered", true, 10, Some(200_000)); sp.track.artist = "A, B".into();
        let m = merge(Some(&pc), Some(&sp));
        assert_eq!(m.now.unwrap(), from(&pc, Source::System)); assert!(!m.spotify_used);
    }
    #[test] fn pc_wins_on_unrelated_artists() {
        let pc = snap("Song", true, 5, None);
        let mut sp = snap("Song", true, 10, Some(200_000)); sp.track.artist = "B, C".into();
        let m = merge(Some(&pc), Some(&sp));
        assert_eq!(m.now.unwrap(), from(&pc, Source::System)); assert!(!m.spotify_used);
    }
    #[test] fn pc_wins_on_artist_substrings_inside_words() {
        for (pc_artist, sp_artist) in [("Sia", "Asia"), ("Asia", "Sia"), ("Artist", "Artist_name")] {
            let mut pc = snap("Song", true, 5, None); pc.track.artist = pc_artist.into();
            let mut sp = snap("Song", true, 10, Some(200_000)); sp.track.artist = sp_artist.into();
            let m = merge(Some(&pc), Some(&sp));
            assert_eq!(m.now.unwrap(), from(&pc, Source::System)); assert!(!m.spotify_used);
        }
    }
    #[test] fn spotify_still_refines_equal_keys_with_empty_artists() {
        let mut pc = snap("Song", true, 5, None); pc.track.artist.clear();
        let mut sp = snap("Song - Remastered", true, 10, Some(200_000)); sp.track.artist.clear();
        let m = merge(Some(&pc), Some(&sp)); let n = m.now.unwrap();
        assert_eq!(n.source, Source::Spotify); assert!(m.spotify_used);
        assert_eq!(n.position_ms, sp.position_ms); assert_eq!(track_key(&n.track), track_key(&pc.track));
    }
    #[test] fn spotify_when_pc_paused() {
        let m = merge(Some(&snap("A", false, 0, None)), Some(&snap("B", true, 0, None)));
        let n = m.now.unwrap(); assert_eq!(n.track.title, "B"); assert_eq!(n.source, Source::Spotify); assert!(m.spotify_used);
    }
    #[test] fn paused_fallbacks() {
        assert_eq!(merge(Some(&snap("A", false, 0, None)), Some(&snap("B", false, 0, None))).now.unwrap().track.title, "A");
        assert_eq!(merge(None, Some(&snap("B", false, 0, None))).now.unwrap().source, Source::Spotify);
    }
    #[test] fn nothing() { assert!(merge(None, None).now.is_none()); }
}
