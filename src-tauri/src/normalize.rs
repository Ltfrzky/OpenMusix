//! Title/artist cleanup used both for LRCLIB queries and for match comparisons.
use crate::model::Track;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static NOISE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\s+[-\x{2013}\x{2014}]\s+[^-\x{2013}\x{2014}]*\b(remaster(ed)?|live|mono|stereo|edit|version|mix|official|lyrics?|audio|video|hd|4k|feat\.?|ft\.?|single)\b.*$",
    )
    .unwrap()
});
static FEAT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s+(feat\.|ft\.|featuring)\s.*$").unwrap());
static TOPIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*-\s*topic$").unwrap());
static VEVO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*vevo$").unwrap());

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Remove complete bracket groups, including nested groups and their leading whitespace.
fn strip_brackets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' | '（' | '［' => {
                if depth == 0 { start = i; }
                depth += 1;
            }
            ')' | ']' | '）' | '］' if depth > 0 => {
                depth -= 1;
                if depth == 0 { out.truncate(out.trim_end().len()); }
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // An incomplete group is literal text, including any nested groups within it.
    if depth > 0 { out.push_str(&s[start..]); }
    out
}

/// Repair only a trailing run of unmatched closers left by the old bracket regex.
pub(crate) fn repair_nested_bracket_key(key: &str) -> String {
    let Some((artist, title)) = key.split_once('|') else { return key.to_string() };
    let mut depth = 0;
    let mut suffix = None;
    for (i, c) in title.char_indices() {
        match c {
            '(' | '[' | '（' | '［' => { depth += 1; suffix = None; }
            ')' | ']' | '）' | '］' if depth == 0 => { suffix.get_or_insert(i); }
            ')' | ']' | '）' | '］' => { depth -= 1; suffix = None; }
            _ => { suffix = None; }
        }
    }
    let Some(start) = suffix else { return key.to_string() };
    let title = &title[..start];
    // The old regex consumed leading whitespace, leaving closers against the title.
    if !title.chars().next_back().is_some_and(char::is_alphanumeric) { return key.to_string(); }
    format!("{artist}|{title}")
}

/// Strip ` - Topic` and `VEVO` channel noise from an artist name, keeping case.
pub fn clean_artist(raw: &str) -> String {
    let s = TOPIC.replace(raw.trim(), "");
    let s = VEVO.replace(&s, "");
    let out = collapse(&s);
    if out.is_empty() { collapse(raw) } else { out }
}

fn strip_artist_prefix<'a>(title: &'a str, artist: &str) -> &'a str {
    for a in [clean_artist(artist), artist.trim().to_string()] {
        if a.is_empty() {
            continue;
        }
        for sep in [" - ", " \u{2013} ", " \u{2014} "] {
            for (index, _) in title.match_indices(sep) {
                let tail = &title[index + sep.len()..];
                if !tail.is_empty() && match_key(&title[..index]) == match_key(&a) {
                    return tail;
                }
            }
        }
    }
    title
}

/// Remove remaster/live/feat/YouTube noise and a leading "<artist> - ", keeping case.
/// Returns the trimmed original when cleaning would leave nothing.
pub fn clean_title(raw_title: &str, raw_artist: &str) -> String {
    let s = strip_artist_prefix(raw_title.trim(), raw_artist);
    let s = strip_brackets(s);
    let s = NOISE_SUFFIX.replace(&s, "");
    let s = FEAT_TAIL.replace(&s, "");
    let out = collapse(&s);
    if out.is_empty() { collapse(raw_title) } else { out }
}

/// Comparison key: NFKC, straight quotes, lowercase, collapsed whitespace.
pub fn match_key(s: &str) -> String {
    let n: String = s
        .nfkc()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            c => c,
        })
        .collect();
    collapse(&n.to_lowercase())
}

/// Re-key saved titles after bracket cleanup expanded to full-width punctuation.
pub(crate) fn clean_stored_track_key(key: &str) -> String {
    let Some((artist, title)) = key.split_once('|') else { return key.to_string() };
    // Only undo bracket stripping older builds missed. Re-running the whole cleanup on an
    // already-keyed title could alter correct keys (NFKC'd hyphens, repeated artist prefixes).
    let stripped = match_key(&strip_brackets(title));
    if stripped.is_empty() || stripped == title || match_key(&clean_title(title, artist)) != stripped {
        return key.to_string();
    }
    format!("{artist}|{stripped}")
}

/// Stable key for a track: `artist|title`, both cleaned and keyed.
pub fn track_key(t: &Track) -> String {
    format!(
        "{}|{}",
        match_key(&clean_artist(&t.artist)),
        match_key(&clean_title(&t.title, &t.artist))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn artist_prefix_uses_normalized_segment() {
        for (title, artist) in [
            ("Beyonc\u{e9} - Halo", "Beyonce\u{301}"),
            ("Beyonce\u{301} - Halo", "Beyonc\u{e9}"),
            ("A - B - Halo", "A - B"),
            ("Beyonc\u{e9} \u{2014} Halo", "Beyonce\u{301}"),
        ] { assert_eq!(clean_title(title, artist), "Halo"); }
    }

    #[test] fn nested_bracket_key_repair_only_removes_old_regex_leftovers() {
        for (key, want) in [
            ("a|love song :)", "a|love song :)"),
            ("a|song )", "a|song )"),
            ("a|song ;)", "a|song ;)"),
            ("a|song-)", "a|song-)"),
            ("a|song)", "a|song"),
            ("a|song))", "a|song"),
            ("a|song2]", "a|song2"),
            ("a|曲名））", "a|曲名"),
            ("a|))", "a|))"),
            ("a|song (live)", "a|song (live)"),
            ("a|song (live) )", "a|song (live) )"),
            ("a|song) )", "a|song) )"),
            ("a|song)tail", "a|song)tail"),
            ("no-separator)", "no-separator)"),
        ] {
            assert_eq!(repair_nested_bracket_key(key), want, "{key}");
        }
    }

    #[test] fn nested_brackets_and_unmatched_punctuation() {
        for (title, want) in [
            ("Song (Live (Remastered))", "Song"),
            ("Song [Live (2019)]", "Song"),
            ("曲名（TV Size（Anime Ver.））", "曲名"),
            ("Song (feat. X (JP)) - Remastered 2011", "Song"),
            ("Song (", "Song ("),
            ("Song )", "Song )"),
            ("Song (Live (2019)", "Song (Live (2019)"),
            ("(Intro)", "(Intro)"),
            ("Song  (Live)tail", "Songtail"),
        ] {
            assert_eq!(clean_title(title, "A"), want, "{title}");
        }
    }
    #[test] fn nested_brackets_have_the_plain_track_key() {
        let mut track = Track { title: "Song (Live (Remastered))".into(), artist: "A".into(), ..Default::default() };
        let nested = track_key(&track);
        track.title = "Song".into();
        assert_eq!(nested, track_key(&track));
    }

    #[test] fn stored_keys_only_lose_missed_brackets() {
        for (key, want) in [
            ("a|夜に駆ける(tv size)", "a|夜に駆ける"),
            ("a|song (live (remastered))", "a|song"),
            ("a|song - live", "a|song - live"),
            ("a|artist - song", "a|artist - song"),
            ("a|(intro) - remastered 2011", "a|(intro) - remastered 2011"),
            ("a|(intro)", "a|(intro)"),
            ("no-separator", "no-separator"),
        ] {
            assert_eq!(clean_stored_track_key(key), want, "{key}");
        }
    }
    #[test] fn strips_remaster()  { assert_eq!(clean_title("Song - Remastered 2011", "A"), "Song"); }
    #[test] fn strips_feat()      { assert_eq!(clean_title("Song (feat. X & Y)", "A"), "Song"); assert_eq!(clean_title("Song [ft. X]", "A"), "Song"); }
    #[test] fn strips_live()      { assert_eq!(clean_title("Song - Live at Wembley", "A"), "Song"); }
    #[test] fn strips_youtube()   {
        assert_eq!(clean_title("Artist - Song (Official Music Video)", "ArtistVEVO"), "Song");
        assert_eq!(clean_title("Song [Lyrics]", "A"), "Song");
        assert_eq!(clean_title("Song (Official Audio)", "A"), "Song");
    }
    #[test] fn keeps_real_parens_only_when_not_noise() { assert_eq!(clean_title("Song (Radio Edit) - 2004 Remaster", "A"), "Song"); }
    #[test] fn artist_noise()     { assert_eq!(clean_artist("ArtistVEVO"), "Artist"); assert_eq!(clean_artist("Artist - Topic"), "Artist"); }
    #[test] fn key_is_case_and_space_insensitive() { assert_eq!(match_key("  Don\u{2019}t  Stop "), "don't stop"); }
    #[test] fn unicode_survives() { assert_eq!(match_key("夜に駆ける"), "夜に駆ける"); }
    #[test] fn empty_result_returns_original() { assert_eq!(clean_title("(Intro)", "A"), "(Intro)"); }
    #[test] fn track_key_combines() {
        let t = crate::model::Track { title: "Song - Remastered".into(), artist: "ArtistVEVO".into(), ..Default::default() };
        assert_eq!(track_key(&t), "artist|song");
    }

    #[test] fn fullwidth_brackets() {
        assert_eq!(clean_title("Song（TV Size）", "A"), "Song");
        assert_eq!(clean_title("夜に駆ける（TV Size）", "A"), "夜に駆ける");
        assert_eq!(clean_title("Song［Live］", "A"), "Song");
    }
}
