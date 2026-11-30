//! LRC parser: `[mm:ss.xx]` stamps (several per line), `[offset:±ms]`, metadata tags dropped.
use crate::model::{LyricLine, LyricWord};
use regex::Regex;
use std::sync::LazyLock;

pub const MAX_INPUT_BYTES: usize = 1024 * 1024;
const MAX_STAMPS_PER_LINE: usize = 64;
const MAX_EXPANDED_BYTES: usize = 8 * 1024 * 1024;

static WORD_STAMPS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<\d+:[0-5]\d(?:[.:]\d+)?>").unwrap());

/// Parse `[mm:ss]` with an optional fraction, truncating beyond milliseconds.
fn parse_stamp(tag: &str) -> Option<u64> {
    let (m, rest) = tag.split_once(':')?;
    let min: u64 = m.trim().parse().ok()?;
    let (sec, frac) = match rest.split_once(['.', ':']) {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    if sec >= 60 {
        return None;
    }
    let frac_ms = match frac {
        None => 0,
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => {
            let digits = &f[..f.len().min(3)];
            let v: u64 = digits.parse().ok()?;
            v * 10u64.pow(3 - digits.len() as u32)
        }
        Some(_) => return None,
    };
    min.checked_mul(60_000)?.checked_add(sec * 1000 + frac_ms)
}

fn shift_time(time_ms: u64, delta: i128) -> u64 {
    (i128::from(time_ms) + delta).clamp(0, i128::from(u64::MAX)) as u64
}

/// Parse LRC text into time-sorted lines. Returns empty when no timed line exists.
pub fn parse_lrc(src: &str) -> Vec<LyricLine> {
    if src.len() > MAX_INPUT_BYTES { return Vec::new(); }
    let mut offset_ms: i64 = 0;
    let mut raw: Vec<LyricLine> = Vec::new();
    let mut expanded_bytes = 0;
    'lines: for line in src.trim_start_matches('\u{feff}').lines() {
        let mut rest = line.trim_end_matches('\r').trim_start();
        let mut stamps = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            if let Some(t) = parse_stamp(tag) {
                if stamps.len() == MAX_STAMPS_PER_LINE { break 'lines; }
                stamps.push(t);
            } else if let Some((name, v)) = tag.split_once(':')
                && name.eq_ignore_ascii_case("offset") {
                    offset_ms = v.trim().trim_start_matches('+').parse().unwrap_or(0);
                }
            rest = &stripped[end + 1..];
        }
        let rest = rest.trim();
        if stamps.is_empty() { continue; }
        let marks: Vec<_> = WORD_STAMPS.find_iter(rest)
            .filter_map(|m| parse_stamp(&rest[m.start() + 1..m.end() - 1]).map(|t| (m, t)))
            .collect();
        let mut words = Vec::new();
        if let Some((first, _)) = marks.first() {
            if first.start() > 0 {
                words.push(LyricWord { time_ms: stamps.first().copied().unwrap_or(0), text: rest[..first.start()].into() });
            }
            for (i, (mark, time_ms)) in marks.iter().enumerate() {
                let end = marks.get(i + 1).map_or(rest.len(), |(m, _)| m.start());
                words.push(LyricWord { time_ms: *time_ms, text: rest[mark.end()..end].into() });
            }
        }
        for word in &mut words {
            word.text = word.text.trim_start().to_string();
            if !word.text.is_empty() { break; }
        }
        for word in words.iter_mut().rev() {
            word.text = word.text.trim_end().to_string();
            if !word.text.is_empty() { break; }
        }
        let text = if words.is_empty() { rest.to_string() } else {
            words.iter().map(|w| w.text.as_str()).collect::<String>()
        };
        // Word stamps are absolute; repeated line stamps repeat their relative timing.
        let first = stamps.first().copied().unwrap_or(0);
        // Include struct storage so empty lines and empty word markers are bounded too.
        let line_bytes = std::mem::size_of::<LyricLine>() + text.len()
            + words.iter().map(|w| std::mem::size_of::<LyricWord>() + w.text.len()).sum::<usize>();
        for t in stamps {
            if line_bytes > MAX_EXPANDED_BYTES - expanded_bytes { break 'lines; }
            expanded_bytes += line_bytes;
            let delta = i128::from(t) - i128::from(first);
            raw.push(LyricLine { time_ms: t, text: text.clone(), words: words.iter().map(|w| LyricWord {
                time_ms: shift_time(w.time_ms, delta), text: w.text.clone(),
            }).collect() });
        }
    }
    let mut out = raw;
    for line in &mut out {
        line.time_ms = shift_time(line.time_ms, -i128::from(offset_ms));
        for word in &mut line.words {
            word.time_ms = shift_time(word.time_ms, -i128::from(offset_ms));
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rejects_oversized_input() {
        assert!(parse_lrc(&format!("[00:01]{}", "x".repeat(MAX_INPUT_BYTES))).is_empty());
    }
    #[test] fn limits_stamps_and_preserves_previous_lines() {
        assert!(parse_lrc(&format!("{}x", "[00:01]".repeat(65))).len() <= 64);
        let overflow = format!("[00:01]kept\n{}discarded", "[00:02]".repeat(65));
        assert_eq!(parse_lrc(&overflow), vec![ll(1000, "kept")]);
    }
    #[test] fn bounds_expanded_words_and_text() {
        let line = format!("{}<00:01>{}\n", "[00:01]".repeat(64), "x".repeat(20_000));
        let lines = parse_lrc(&line.repeat(20));
        let bytes: usize = lines.iter().map(|l| std::mem::size_of::<LyricLine>() + l.text.len()
            + l.words.iter().map(|w| std::mem::size_of::<LyricWord>() + w.text.len()).sum::<usize>()).sum();
        assert!(!lines.is_empty());
        assert!(bytes <= MAX_EXPANDED_BYTES);
    }
    fn ll(t: u64, s: &str) -> LyricLine { LyricLine { time_ms: t, text: s.into(), words: vec![] } }

    #[test] fn basic() { assert_eq!(parse_lrc("[00:12.34]Hello\n[01:02.5]World"), vec![ll(12340, "Hello"), ll(62500, "World")]); }
    #[test] fn three_digit_ms_and_no_fraction() { assert_eq!(parse_lrc("[00:01.234]a\n[00:02]b")[0].time_ms, 1234); assert_eq!(parse_lrc("[00:02]b")[0].time_ms, 2000); }
    #[test] fn multi_timestamps() {
        let l = parse_lrc("[00:10.00][00:30.00]Chorus\n[00:20.00]Verse");
        assert_eq!(l.iter().map(|x| x.time_ms).collect::<Vec<_>>(), vec![10000, 20000, 30000]);
        assert_eq!(l[2].text, "Chorus");
    }
    #[test] fn offset_tag_shifts_earlier() { assert_eq!(parse_lrc("[offset:+500]\n[00:10.00]x")[0].time_ms, 9500); }
    #[test] fn negative_offset_and_clamp() {
        assert_eq!(parse_lrc("[offset:-250]\n[00:01.00]x")[0].time_ms, 1250);
        assert_eq!(parse_lrc("[offset:+5000]\n[00:01.00]x")[0].time_ms, 0);
    }
    #[test] fn metadata_ignored_blank_kept() {
        let l = parse_lrc("[ar:Someone]\n[ti:T]\n[00:05.00]\n[00:06.00]Go");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].text, "");
    }
    #[test] fn crlf_and_bom() { assert_eq!(parse_lrc("\u{feff}[00:01.00]a\r\n[00:02.00]b\r\n").len(), 2); }
    #[test] fn no_timestamps_is_empty() { assert!(parse_lrc("just plain words\nmore").is_empty()); }

    #[test] fn enhanced_lrc() {
        assert_eq!(parse_lrc("[00:12.3456]a"), vec![ll(12345, "a")]);
        assert_eq!(parse_lrc("[00:12]<00:12.00>Hello <00:12.50>world <literal>")[0].text, "Hello world <literal>");
        assert_eq!(parse_lrc("[OFFSET:+500]\n[00:10]x"), vec![ll(9500, "x")]);
    }
    #[test] fn word_times_text_and_offsets() {
        let lines = parse_lrc("[00:12.00]<00:12.00>Hel<00:12.40>lo");
        assert_eq!(lines[0].text, "Hello");
        assert_eq!(serde_json::to_value(&lines[0]).unwrap(), serde_json::json!({
            "timeMs":12000,"text":"Hello","words":[{"timeMs":12000,"text":"Hel"},{"timeMs":12400,"text":"lo"}]
        }));
        let shifted = parse_lrc("[offset:+500]\n[00:12]<00:12>Hel<00:12.40>lo");
        assert_eq!(serde_json::to_value(&shifted[0]).unwrap()["words"][0]["timeMs"], 11500);
        assert_eq!(serde_json::to_value(&parse_lrc("[00:01]plain")[0]).unwrap(), serde_json::json!({"timeMs":1000,"text":"plain"}));
    }

    #[test] fn word_spacing_prefix_end_marker_and_repeated_lines() {
        let lines = parse_lrc("[00:12][00:32]  Intro <00:12.40>Hello <00:13>world  <00:14>");
        assert_eq!(lines[0].text, "Intro Hello world");
        assert_eq!(parse_lrc("[00:12]<00:12> <00:13> hello <00:14> <00:15>")[0].text, "hello");
        assert_eq!(lines[0].words.iter().map(|w| w.text.as_str()).collect::<String>(), lines[0].text);
        assert_eq!(lines[0].words.last().unwrap(), &LyricWord { time_ms: 14000, text: "".into() });
        assert_eq!(lines[1].words[1].time_ms, 32400);
        assert_eq!(parse_lrc("[offset:-500]\n[00:01]<00:01>x")[0].words[0].time_ms, 1500);
        assert_eq!(parse_lrc("[offset:+5000]\n[00:01]<00:01>x")[0].words[0].time_ms, 0);
        assert_eq!(parse_lrc("[00:01]<999999999999999999999:00>x")[0].text, "<999999999999999999999:00>x");
    }

    #[test] fn legacy_json_and_empty_words_remain_compatible() {
        let old = serde_json::json!({"timeMs":1000,"text":"old"});
        let line: LyricLine = serde_json::from_value(old.clone()).unwrap();
        assert!(line.words.is_empty());
        assert_eq!(serde_json::to_value(line).unwrap(), old);
    }

}
