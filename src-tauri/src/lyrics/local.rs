//! User override folder: `<appdata>/lyrics/Artist - Title.lrc`.
use crate::lrc::parse_lrc;
use crate::model::{LyricsResult, Track};
use crate::normalize::{clean_artist, clean_title, match_key};
use std::path::Path;

/// Compare Windows-safe filenames, accepting omitted characters or underscore replacements.
fn filename_keys(s: &str) -> [String; 2] {
    let illegal = |c: char| r#"\/:*?"<>|_"#.contains(c);
    let removed: String = s.chars().filter(|&c| !illegal(c)).collect();
    let spaced: String = s.chars().map(|c| if illegal(c) { ' ' } else { c }).collect();
    [match_key(&removed), match_key(&spaced)]
}

fn filename_matches(keys: &[String; 2], wanted: &[String; 2]) -> bool {
    keys.iter().any(|key| wanted.contains(key))
}

/// Look for an override file whose stem `Artist - Title` matches the track.
pub fn find_local(dir: &Path, t: &Track) -> Option<LyricsResult> {
    let want_artist = filename_keys(&clean_artist(&t.artist));
    let want_title = filename_keys(&clean_title(&t.title, &t.artist));
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lrc")) {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some((a, ti)) = stem.split_once(" - ") else { continue };
        if !filename_matches(&filename_keys(&clean_artist(a)), &want_artist) || !filename_matches(&filename_keys(&clean_title(ti, a)), &want_title) {
            continue;
        }
        let bytes = std::fs::read(&p).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let lines = parse_lrc(&text);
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
    #[test] fn untimed_file_is_plain() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("A - B.lrc"), "words only").unwrap();
        assert_eq!(find_local(d.path(), &t("B", "A")), Some(LyricsResult::PlainOnly("words only".into())));
    }
    #[test] fn missing_dir_is_none() { assert!(find_local(Path::new("Z:/definitely/missing"), &t("a", "b")).is_none()); }
}
