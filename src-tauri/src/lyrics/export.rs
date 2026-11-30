//! Editable local LRC files, using the same cleaned names as local lookup.
use crate::model::{LyricLine, Track};
use crate::normalize::{clean_artist, clean_title};
use std::fmt::Write;

pub fn format_lrc(lines: &[LyricLine]) -> String {
    let mut out = String::new();
    for line in lines {
        let ms = line.time_ms;
        // Keep conventional centiseconds unless that would lose millisecond precision.
        let fraction = if ms.is_multiple_of(10) {
            format!("{:02}", ms % 1000 / 10)
        } else {
            format!("{:03}", ms % 1000)
        };
        writeln!(out, "[{:02}:{:02}.{}]{}", ms / 60_000, ms / 1000 % 60, fraction, line.text).unwrap();
    }
    out
}

pub fn lrc_file_name(track: &Track) -> String {
    fn safe_part(value: &str) -> String {
        // Two 100-byte parts plus the separator and extension fit a 255-byte filename.
        let mut out = String::new();
        for c in value.chars() {
            let c = if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c };
            if out.len() + c.len_utf8() > 100 { break; }
            out.push(c);
        }
        out.trim_end_matches(['.', ' ']).to_string()
    }
    format!("{} - {}.lrc", safe_part(&clean_artist(&track.artist)), safe_part(&clean_title(&track.title, &track.artist)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lrc::parse_lrc;

    #[test] fn formatted_lines_round_trip_without_losing_precision() {
        let lines = vec![
            LyricLine { time_ms: 0, text: "start".into() },
            LyricLine { time_ms: 1234, text: "precise".into() },
            LyricLine { time_ms: 612_340, text: "".into() },
        ];
        let text = format_lrc(&lines);
        assert_eq!(text, "[00:00.00]start\n[00:01.234]precise\n[10:12.34]\n");
        assert_eq!(parse_lrc(&text), lines);
    }

    #[test] fn filenames_are_clean_safe_and_bounded() {
        let track = Track { artist: "AC/DC".into(), title: "Who Are You?".into(), ..Default::default() };
        assert_eq!(lrc_file_name(&track), "AC_DC - Who Are You_.lrc");
        assert_eq!(lrc_file_name(&Track { title: "Song. ".into(), ..track.clone() }), "AC_DC - Song.lrc");
        assert_eq!(lrc_file_name(&Track { artist: r#"A\/:*?"<>|"#.into(), title: "Song".into(), ..Default::default() }), "A_________ - Song.lrc");
        let long = lrc_file_name(&Track { artist: "\u{591c}".repeat(200), title: "\u{e9}".repeat(200), ..Default::default() });
        assert!(long.len() <= 207);
        assert!(long.ends_with(".lrc"));
    }
}
