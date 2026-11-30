//! User override folder: `<appdata>/lyrics/Artist - Title.lrc`.
use crate::lrc::parse_lrc;
use crate::model::{LyricsResult, Track};
use crate::normalize::{clean_artist, clean_title, match_key};
use std::path::Path;
use std::io::Read;

/// Compare Windows-safe filenames, accepting omitted characters or underscore replacements.
fn filename_keys(s: &str) -> [String; 2] {
    let s = s.trim_end_matches(['.', ' ']);
    let illegal = |c: char| r#"\/:*?"<>|_"#.contains(c);
    let removed: String = s.chars().filter(|&c| !illegal(c)).collect();
    let spaced: String = s.chars().map(|c| if illegal(c) { ' ' } else { c }).collect();
    [match_key(&removed), match_key(&spaced)]
}

fn filename_matches(keys: &[String; 2], wanted: &[String; 2]) -> bool {
    keys.iter().any(|key| wanted.contains(key))
}

/// BOM-marked UTF-16 is common in Windows editors; unmarked files remain UTF-8.
fn decode_lrc(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little_endian = bytes[0] == 0xff;
        let (pairs, remainder) = bytes[2..].as_chunks::<2>();
        let mut words: Vec<u16> = pairs.iter().map(|&pair| {
            if little_endian { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) }
        }).collect();
        if !remainder.is_empty() { words.push(0xfffd); }
        return String::from_utf16_lossy(&words);
    }
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)).into_owned()
}

/// Check for content beyond standard LRC metadata, without changing plain-text overrides.
fn has_plain_text(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').lines().any(|line| {
        let mut rest = line.trim();
        while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
            let Some((name, _)) = tag.split_once(':') else { break };
            if !["ar", "ti", "al", "au", "by", "offset", "re", "ve", "length"]
                .iter().any(|known| name.eq_ignore_ascii_case(known)) {
                break;
            }
            rest = tail.trim_start();
        }
        !rest.is_empty()
    })
}

/// Look for an override file whose stem `Artist - Title` matches the track.
pub fn find_local(dir: &Path, t: &Track) -> Option<LyricsResult> {
    // Reuse export's sanitization and byte limit rather than matching arbitrary prefixes.
    let exported_name = super::export::lrc_file_name(t);
    let exported_stem = match_key(exported_name.strip_suffix(".lrc").unwrap());
    let want_artist = filename_keys(&clean_artist(&t.artist));
    let want_title = filename_keys(&clean_title(&t.title, &t.artist));
    let mut paths: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|entry| entry.path()).collect();
    paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    for p in paths {
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lrc")) {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some((a, ti)) = stem.split_once(" - ") else { continue };
        if match_key(stem) != exported_stem
            && (!filename_matches(&filename_keys(&clean_artist(a)), &want_artist) || !filename_matches(&filename_keys(&clean_title(ti, a)), &want_title)) {
            continue;
        }
        let Ok(file) = std::fs::File::open(&p) else { continue };
        let mut bytes = Vec::new();
        if file.take(crate::lrc::MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes).is_err()
            || bytes.len() > crate::lrc::MAX_INPUT_BYTES { continue; }
        let text = decode_lrc(&bytes);
        if text.len() > crate::lrc::MAX_INPUT_BYTES { continue; }
        let lines = parse_lrc(&text);
        if lines.is_empty() && !has_plain_text(&text) {
            continue;
        }
        return Some(if lines.is_empty() {
            LyricsResult::PlainOnly(text.trim_start_matches('\u{feff}').trim().to_string())
        } else {
            LyricsResult::Synced(lines)
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn oversized_override_is_ignored() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("A - B.lrc");
        std::fs::write(&path, "x".repeat(crate::lrc::MAX_INPUT_BYTES + 1)).unwrap();
        assert!(find_local(d.path(), &t("B", "A")).is_none());
        // Invalid UTF-8 can expand during decoding, so check the decoded bound as well.
        std::fs::write(&path, vec![0xff; crate::lrc::MAX_INPUT_BYTES / 2]).unwrap();
        assert!(find_local(d.path(), &t("B", "A")).is_none());
    }
    fn t(title: &str, artist: &str) -> Track { Track { title: title.into(), artist: artist.into(), ..Default::default() } }
    #[test] fn local_override_matches_loosely() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Artist - Song.lrc"), "[00:01.00]hi").unwrap();
        assert!(matches!(find_local(d.path(), &t("Song - Remastered", "artist")), Some(LyricsResult::Synced(_))));
        assert!(find_local(d.path(), &t("Other", "artist")).is_none());
    }
    #[test] fn filenames_can_omit_or_replace_illegal_characters() {
        for (file, title, artist) in [
            ("ACDC - Thunderstruck.lrc", "Thunderstruck", "AC/DC"),
            ("AC DC - Thunderstruck.lrc", "Thunderstruck", "AC/DC"),
            ("Artist - Love Hate.lrc", "Love / Hate", "Artist"),
            ("Artist - Song.lrc", "Song ?", "Artist"),
            ("Artist - A B.lrc", "A : B", "Artist"),
            ("AC_DC - Thunderstruck.lrc", "Thunderstruck", "AC/DC"),
            ("The Who - Who Are You.lrc", "Who Are You?", "The Who"),
            ("Bon Iver - Re_ Stacks.lrc", "Re: Stacks", "Bon Iver"),
            ("David Bowie - Heroes.lrc", "\"Heroes\"", "David Bowie"),
        ] {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join(file), "[00:01.00]hi").unwrap();
            assert!(matches!(find_local(d.path(), &t(title, artist)), Some(LyricsResult::Synced(_))), "{file}");
        }
    }
    #[test] fn trailing_dots_and_spaces_are_insignificant_on_both_sides() {
        for (filename, wanted) in [("Artist - Song.lrc", "Song. "), ("Artist - Song. .lrc", "Song")] {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join(filename), "words").unwrap();
            assert_eq!(find_local(d.path(), &t(wanted, "Artist")), Some(LyricsResult::PlainOnly("words".into())));
        }
    }
    #[test] fn long_names_only_accept_the_exported_truncation() {
        let d = tempfile::tempdir().unwrap();
        let track = t(&"a".repeat(101), "Artist");
        for length in [99, 102] {
            let path = d.path().join(format!("Artist - {}.lrc", "a".repeat(length)));
            std::fs::write(&path, "wrong").unwrap();
            assert!(find_local(d.path(), &track).is_none());
            std::fs::remove_file(path).unwrap();
        }
    }
    #[test] fn filenames_preserve_real_word_boundaries() {
        for (file, title, artist) in [
            ("Artist - Some Body.lrc", "Somebody", "Artist"),
            ("Lady Gaga - Song.lrc", "Song", "LadyGaga"),
            ("Artist - Some Day.lrc", "Someday", "Artist"),
        ] {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join(file), "[00:01.00]wrong").unwrap();
            assert!(find_local(d.path(), &t(title, artist)).is_none(), "{file}");
        }
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Artist - Some Day.lrc"), "wrong").unwrap();
        std::fs::write(d.path().join("Artist - Someday.lrc"), "right").unwrap();
        assert_eq!(find_local(d.path(), &t("Someday", "Artist")), Some(LyricsResult::PlainOnly("right".into())));
    }
    #[test] fn empty_local_files_are_ignored() {
        let d = tempfile::tempdir().unwrap();
        for text in ["", " \t\r\n ", "[ar:X]", "[ti:]\n[ar:]", "\u{feff}[AR:X]\r\n[ti:Song]\r\n"] {
            std::fs::write(d.path().join("A - B.lrc"), text).unwrap();
            assert_eq!(find_local(d.path(), &t("B", "A")), None, "{text:?}");
        }
    }
    #[test] fn empty_match_is_skipped_for_next_synced_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("ACDC - S.lrc"), "").unwrap();
        std::fs::write(d.path().join("AC_DC - S.lrc"), "[00:01.00]second").unwrap();
        assert_eq!(find_local(d.path(), &t("S", "AC/DC")), Some(LyricsResult::Synced(vec![
            crate::model::LyricLine { time_ms: 1000, text: "second".into(), words: vec![] },
        ])));
    }
    #[test] fn unreadable_match_is_skipped_for_next_synced_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("AC DC - S.lrc")).unwrap();
        std::fs::write(d.path().join("ACDC - S.lrc"), "[00:01.00]second").unwrap();
        assert_eq!(find_local(d.path(), &t("S", "AC/DC")), Some(LyricsResult::Synced(vec![
            crate::model::LyricLine { time_ms: 1000, text: "second".into(), words: vec![] },
        ])));
    }
    #[test] fn metadata_with_plain_text_keeps_original_text() {
        let d = tempfile::tempdir().unwrap();
        for text in ["[ar:X]\nwords only", "[ar:X]words only", "[Chorus]"] {
            std::fs::write(d.path().join("A - B.lrc"), text).unwrap();
            assert_eq!(find_local(d.path(), &t("B", "A")), Some(LyricsResult::PlainOnly(text.into())));
        }
    }
    #[test] fn untimed_file_is_plain() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("A - B.lrc"), "words only").unwrap();
        assert_eq!(find_local(d.path(), &t("B", "A")), Some(LyricsResult::PlainOnly("words only".into())));
    }
    #[test] fn bom_encodings_match_utf8_and_plain_text_is_readable() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("A - B.lrc");
        for text in ["[00:01.00]hi \u{591c}", "words \u{591c}"] {
            std::fs::write(&path, text).unwrap();
            let expected = find_local(d.path(), &t("B", "A"));
            let mut encodings = vec![[vec![0xef, 0xbb, 0xbf], text.as_bytes().to_vec()].concat()];
            for little in [true, false] {
                let mut bytes = if little { vec![0xff, 0xfe] } else { vec![0xfe, 0xff] };
                for word in text.encode_utf16() {
                    bytes.extend(if little { word.to_le_bytes() } else { word.to_be_bytes() });
                }
                encodings.push(bytes);
            }
            for bytes in encodings {
                std::fs::write(&path, bytes).unwrap();
                assert_eq!(find_local(d.path(), &t("B", "A")), expected);
            }
        }
    }
    #[test] fn duplicate_matches_are_sorted_by_filename() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("AC_DC - X.lrc"), "second").unwrap();
        std::fs::write(d.path().join("ACDC - X.lrc"), "first").unwrap();
        for _ in 0..3 {
            assert_eq!(find_local(d.path(), &t("X", "AC/DC")), Some(LyricsResult::PlainOnly("first".into())));
        }
    }
    #[test] fn missing_dir_is_none() { assert!(find_local(Path::new("Z:/definitely/missing"), &t("a", "b")).is_none()); }
}
