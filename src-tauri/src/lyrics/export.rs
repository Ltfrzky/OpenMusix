//! Editable local LRC files, using the same cleaned names as local lookup.
use crate::model::{LyricLine, Track};
use crate::normalize::{clean_artist, clean_title};
use std::fmt::Write;

pub fn format_lrc(lines: &[LyricLine]) -> String {
    let mut out = String::new();
    for line in lines {
        write!(out, "[{}]", stamp(line.time_ms)).unwrap();
        let text = line.words.first().map_or(line.text.as_str(), |word| word.text.as_str());
        if text.starts_with('[') {
            out.push(' ');
        }
        if line.words.is_empty() {
            out.push_str(&line.text);
        } else {
            for word in &line.words {
                write!(out, "<{}>{}", stamp(word.time_ms), word.text).unwrap();
            }
        }
        out.push('\n');
    }
    out
}

fn stamp(ms: u64) -> String {
    // Keep conventional centiseconds unless that would lose millisecond precision.
    let fraction = if ms.is_multiple_of(10) {
        format!("{:02}", ms % 1000 / 10)
    } else {
        format!("{:03}", ms % 1000)
    };
    format!("{:02}:{:02}.{}", ms / 60_000, ms / 1000 % 60, fraction)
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

/// Create an override without replacing an existing file.
pub(super) fn write_new(path: &std::path::Path, write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(error) = write(&mut file) {
        // Close before removing so cleanup also works on Windows.
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lrc::parse_lrc;

    #[test] fn formatted_lines_round_trip_without_losing_precision() {
        let lines = vec![
            LyricLine { time_ms: 0, text: "start".into(), words: vec![] },
            LyricLine { time_ms: 1234, text: "precise".into(), words: vec![] },
            LyricLine { time_ms: 612_340, text: "".into(), words: vec![] },
        ];
        let text = format_lrc(&lines);
        assert_eq!(text, "[00:00.00]start\n[00:01.234]precise\n[10:12.34]\n");
        assert_eq!(parse_lrc(&text), lines);
    }

    #[test] fn bracketed_text_round_trips() {
        let source = "[00:01.00] [hello] world\n[00:12.00] [Chorus]\n";
        let lines = parse_lrc(source);
        assert_eq!(lines[0].text, "[hello] world");
        assert_eq!(lines[1].text, "[Chorus]");
        assert_eq!(parse_lrc(&format_lrc(&lines)), lines);
        assert_eq!(format_lrc(&lines), source);
    }

    #[test] fn bracketed_first_word_round_trips() {
        let source = "[00:01.00] <00:01.00>[hello] <00:01.50>world\n[00:12.00] <00:12.00>[Chorus]\n";
        let lines = parse_lrc(source);
        assert_eq!(lines[0].text, "[hello] world");
        assert_eq!(lines[1].text, "[Chorus]");
        assert!(!lines[0].words.is_empty());
        assert!(!lines[1].words.is_empty());
        assert_eq!(parse_lrc(&format_lrc(&lines)), lines);
        assert_eq!(format_lrc(&lines), source);
    }

    #[test] fn failed_write_removes_partial_file_and_allows_retry() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("Artist - Song.lrc");
        let error = write_new(&path, |file| {
            file.write_all(b"[00:01.00]partial")?;
            Err(std::io::Error::other("simulated write failure"))
        }).unwrap_err();
        assert_eq!(error.to_string(), "simulated write failure");
        assert!(!path.exists());
        write_new(&path, |file| file.write_all(b"[00:01.00]complete")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[00:01.00]complete");
        let error = write_new(&path, |_| panic!("existing files must not be opened")).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[00:01.00]complete");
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
    #[test] fn enhanced_word_stamps_round_trip() {
        let source = "[00:12.00]<00:12.00>Hel<00:12.401>lo world<00:13.00>\n";
        let lines = parse_lrc(source);
        assert_eq!(format_lrc(&lines), source);
        assert_eq!(parse_lrc(&format_lrc(&lines)), lines);
    }

}
