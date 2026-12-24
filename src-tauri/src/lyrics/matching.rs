//! Wrong-lyrics guard: decides whether an LRCLIB record belongs to the playing track.
use crate::lrc::parse_lrc;
use crate::model::{LyricsResult, Track};
use crate::normalize::{clean_artist, clean_title, match_key};
use serde::Deserialize;

/// One record as returned by LRCLIB `/api/get` and `/api/search`. `duration` is seconds.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LrclibRecord {
    pub id: i64,
    pub track_name: String,
    pub artist_name: String,
    pub album_name: Option<String>,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

impl LrclibRecord {
    pub fn from_value(value: &serde_json::Value) -> Option<Self> {
        let mut value = value.clone();
        if let Some(object) = value.as_object_mut()
            && object.get("duration").is_some_and(serde_json::Value::is_null) {
                object.remove("duration");
            }
        match serde_json::from_value(value) {
            Ok(record) => Some(record),
            Err(error) => {
                tracing::debug!(%error, "skipping malformed LRCLIB record");
                None
            }
        }
    }
}

const DURATION_TOLERANCE_MS: f64 = 3000.0;

fn title_key(title: &str, artist: &str) -> String {
    match_key(&clean_title(title, artist))
}
fn artist_key(artist: &str) -> String {
    match_key(&clean_artist(artist))
}

/// Same artist: a shared credited name, or one whole artist string inside the other at
/// whole-word boundaries. Split-off fragments must match exactly, so "the machine" from
/// "Florence and the Machine" never matches "Rage Against the Machine".
pub(crate) fn artists_overlap(qa: &str, ra: &str) -> bool {
    fn names(key: &str) -> impl Iterator<Item = &str> {
        key.split([',', '&', ';'])
            .flat_map(|s| s.split(" x "))
            .flat_map(|s| s.split(" feat. "))
            .flat_map(|s| s.split(" and "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
    fn contains_word(haystack: &str, needle: &str) -> bool {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        haystack.match_indices(needle).any(|(start, _)| {
            !haystack[..start].chars().next_back().is_some_and(is_word)
                && !haystack[start + needle.len()..].chars().next().is_some_and(is_word)
        })
    }
    let (qa, ra) = (qa.trim(), ra.trim());
    if names(qa).next().is_none() || names(ra).next().is_none() {
        return false;
    }
    contains_word(qa, ra) || contains_word(ra, qa) || names(qa).any(|q| names(ra).any(|r| q == r))
}

/// True when `r` may be shown for `q`. See the plan's Task 4 guard rules.
pub fn passes_guard(q: &Track, r: &LrclibRecord, _from_search: bool) -> bool {
    let qt = title_key(&q.title, &q.artist);
    let rt = title_key(&r.track_name, &r.artist_name);
    let qa = artist_key(&q.artist);
    let ra = artist_key(&r.artist_name);
    match q.duration_ms {
        Some(d) => {
            if (r.duration * 1000.0 - d as f64).abs() > DURATION_TOLERANCE_MS {
                return false;
            }
            qt == rt && artists_overlap(&qa, &ra)
        }
        None => qt == rt && qa == ra,
    }
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|s| s.len() <= crate::lrc::MAX_INPUT_BYTES).map(str::trim).filter(|s| !s.is_empty())
}

/// Convert a record to the result it represents.
pub fn to_result(r: &LrclibRecord) -> LyricsResult {
    if let Some(s) = non_empty(&r.synced_lyrics) {
        let lines = parse_lrc(s);
        if !lines.is_empty() {
            return LyricsResult::Synced(lines);
        }
    }
    if let Some(p) = non_empty(&r.plain_lyrics) {
        return LyricsResult::PlainOnly(p.to_string());
    }
    if r.instrumental {
        return LyricsResult::Instrumental;
    }
    LyricsResult::NotFound
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn trk(title: &str, artist: &str, dur: Option<u64>) -> Track {
        Track { title: title.into(), artist: artist.into(), duration_ms: dur, ..Default::default() }
    }
    pub fn rec(title: &str, artist: &str, dur: f64) -> LrclibRecord {
        LrclibRecord { id: 1, track_name: title.into(), artist_name: artist.into(), album_name: None, duration: dur,
            instrumental: false, plain_lyrics: Some("a".into()), synced_lyrics: Some("[00:01.00]a".into()) }
    }

    #[test]
    fn from_value_preserves_normal_record() {
        let value = serde_json::json!({"id": 1, "trackName": "S", "artistName": "A", "albumName": null,
            "duration": 200.0, "instrumental": false, "plainLyrics": "a", "syncedLyrics": "[00:01.00]a"});
        assert_eq!(LrclibRecord::from_value(&value), Some(rec("S", "A", 200.0)));
        assert_eq!(LrclibRecord::from_value(&value), Some(serde_json::from_value(value).unwrap()));
    }

    #[test]
    fn from_value_defaults_missing_or_null_duration() {
        let mut value = serde_json::json!({"id": 1, "trackName": "S", "artistName": "A", "duration": null});
        assert_eq!(LrclibRecord::from_value(&value).unwrap().duration, 0.0);
        value.as_object_mut().unwrap().remove("duration");
        assert_eq!(LrclibRecord::from_value(&value).unwrap().duration, 0.0);
    }

    #[test]
    fn from_value_rejects_null_names() {
        for name in ["trackName", "artistName"] {
            let mut value = serde_json::json!({"id": 1, "trackName": "S", "artistName": "A"});
            value[name] = serde_json::Value::Null;
            assert_eq!(LrclibRecord::from_value(&value), None);
        }
    }

    #[test] fn rejects_4s_off() { assert!(!passes_guard(&trk("Song", "A", Some(200_000)), &rec("Song", "A", 204.5), false)); }
    #[test] fn accepts_3s_off() { assert!(passes_guard(&trk("Song", "A", Some(200_000)), &rec("Song", "A", 203.0), false)); }
    #[test] fn unknown_duration_needs_exact_names() {
        assert!(passes_guard(&trk("Song (Official Video)", "ArtistVEVO", None), &rec("Song", "Artist", 999.0), false));
        assert!(!passes_guard(&trk("Song", "Artist", None), &rec("Song 2", "Artist", 200.0), false));
    }
    #[test] fn get_requires_names_with_known_duration() {
        let q = trk("Song", "Artist", Some(200_000));
        assert!(!passes_guard(&q, &rec("Other", "Artist", 200.0), false));
        assert!(!passes_guard(&q, &rec("Song", "Someone Else", 200.0), false));
        assert!(!passes_guard(&q, &rec("Song", "", 200.0), false));
        assert!(passes_guard(&q, &rec("Song", "Artist, Guest", 200.0), false));
    }
    #[test] fn search_requires_title_match() { assert!(!passes_guard(&trk("Song", "A", Some(200_000)), &rec("Other", "A", 200.0), true)); }
    #[test] fn search_artist_containment() {
        assert!(passes_guard(&trk("Song", "Artist", Some(200_000)), &rec("Song", "Artist, Guest", 200.0), true));
        assert!(!passes_guard(&trk("Song", "Artist", Some(200_000)), &rec("Song", "Someone Else", 200.0), true));
    }
    #[test]
    fn rejects_artist_substrings_inside_words() {
        for (query, record) in [("Sia", "Asia"), ("Ra", "Sara"), ("Eve", "Steve Lacy"),
            ("米津", "米津玄師"), ("Artist", "Artist_name")] {
            for (query, record) in [(query, record), (record, query)] {
                for from_search in [false, true] {
                    assert!(!passes_guard(&trk("Heaven", query, Some(200_000)),
                        &rec("Heaven", record, 200.0), from_search), "{query} / {record}");
                }
            }
        }
    }

    #[test]
    fn accepts_artist_names_and_whole_words() {
        for (query, record) in [("Artist", "Artist, Guest"), ("Simon & Garfunkel", "Simon"),
            ("The Beatles", "Beatles"), ("米津玄師", "米津玄師, Foo"),
            ("Artist; Guest", "Guest"), ("Artist x Guest", "Guest"),
            ("Artist feat. Guest", "Guest"), ("Artist and Guest", "Guest"),
            ("  ARTIST  , Guest", "Artist"), ("Artist (Live)", "Artist")] {
            for (query, record) in [(query, record), (record, query)] {
                for from_search in [false, true] {
                    assert!(passes_guard(&trk("Song", query, Some(200_000)),
                        &rec("Song", record, 200.0), from_search), "{query} / {record}");
                }
            }
        }
    }

    #[test]
    fn split_fragments_of_band_names_do_not_match_other_bands() {
        for (query, record) in [("Florence and the Machine", "Rage Against the Machine"),
            ("Of Monsters and Men", "Men I Trust"), ("Simon & Garfunkel", "Simon Says")] {
            for (query, record) in [(query, record), (record, query)] {
                assert!(!passes_guard(&trk("Song", query, Some(200_000)),
                    &rec("Song", record, 200.0), true), "{query} / {record}");
            }
        }
    }

    #[test]
    fn rejects_empty_artist_names_with_known_duration() {
        for (query, record) in [("", "Artist"), ("Artist", ""), ("", ""),
            ("  ", "Artist"), (", & ;", ", & ;")] {
            assert!(!passes_guard(&trk("Song", query, Some(200_000)),
                &rec("Song", record, 200.0), false));
        }
    }

    #[test]
    fn unknown_duration_rejects_overlapping_artist_names() {
        for (query, record) in [("Artist", "Artist, Guest"), ("The Beatles", "Beatles")] {
            for (query, record) in [(query, record), (record, query)] {
                assert!(!passes_guard(&trk("Song", query, None), &rec("Song", record, 200.0), false));
            }
        }
    }

    #[test] fn to_result_prefers_synced_then_plain() {
        assert!(matches!(to_result(&rec("S", "A", 1.0)), LyricsResult::Synced(_)));
        let mut r = rec("S", "A", 1.0); r.synced_lyrics = Some("  ".into());
        assert_eq!(to_result(&r), LyricsResult::PlainOnly("a".into()));
        r.plain_lyrics = None; r.instrumental = true;
        assert_eq!(to_result(&r), LyricsResult::Instrumental);
        r.instrumental = false;
        assert_eq!(to_result(&r), LyricsResult::NotFound);
    }
}
