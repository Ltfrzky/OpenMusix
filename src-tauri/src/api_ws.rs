//! Stable, read-only v1 wire contract. Internal snapshots never cross this endpoint.
use crate::{
    hub::{Hub, Snapshot},
    lyrics::LyricsStatus,
    model::LyricsResult,
};
use axum::extract::ws::{Message, WebSocket};
use serde::Serialize;
use std::{sync::Arc, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    time_ms: i128,
    text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    time_ms: Option<i128>,
    text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    words: Vec<Word>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Hello {
        version: u8,
    },
    Track {
        title: String,
        artist: String,
        album: Option<String>,
        duration_ms: Option<u64>,
        art_url: Option<String>,
    },
    Playback {
        is_playing: bool,
        position_ms: u64,
        sampled_at: i64,
    },
    Lyrics {
        kind: &'static str,
        lines: Vec<Line>,
    },
    Line {
        index: usize,
        text: String,
        start_ms: i128,
        end_ms: Option<i128>,
    },
    Idle,
}

pub const MAX_EVENT_BYTES: usize = 1024 * 1024;

fn offset(s: &Snapshot) -> i128 {
    i128::from(s.global_offset_ms) + i128::from(s.track_offset_ms)
}

pub fn state_events(s: &Snapshot, base: &str) -> Vec<Event> {
    let Some(np) = &s.now_playing else {
        return vec![Event::Idle];
    };
    let t = &np.track;
    let (kind, lines) = if s.lyrics_hidden {
        ("hidden", vec![])
    } else {
        match &s.lyrics {
            LyricsStatus::Loading => ("loading", vec![]),
            LyricsStatus::Error => ("error", vec![]),
            LyricsStatus::Ready(LyricsResult::Instrumental) => ("instrumental", vec![]),
            LyricsStatus::Ready(LyricsResult::NotFound) => ("notFound", vec![]),
            LyricsStatus::Ready(LyricsResult::PlainOnly(text)) => (
                "plain",
                text.lines()
                    .map(|text| Line {
                        time_ms: None,
                        text: text.into(),
                        words: vec![],
                    })
                    .collect(),
            ),
            LyricsStatus::Ready(LyricsResult::Synced(lines)) => (
                "synced",
                lines
                    .iter()
                    .map(|l| Line {
                        time_ms: Some(i128::from(l.time_ms) - offset(s)),
                        text: l.text.clone(),
                        words: l
                            .words
                            .iter()
                            .map(|w| Word {
                                time_ms: i128::from(w.time_ms) - offset(s),
                                text: w.text.clone(),
                            })
                            .collect(),
                    })
                    .collect(),
            ),
        }
    };
    vec![
        Event::Track {
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            duration_ms: t.duration_ms,
            art_url: t.art_url.as_ref().map(|url| {
                if url.starts_with('/') {
                    format!("{base}{url}")
                } else {
                    url.clone()
                }
            }),
        },
        Event::Playback {
            is_playing: np.is_playing,
            position_ms: np.position_ms,
            sampled_at: np.sampled_at,
        },
        Event::Lyrics { kind, lines },
    ]
}

pub fn line_event(s: &Snapshot, now: i64) -> Option<Event> {
    let index = crate::server::current_line_index(s, now)?;
    let LyricsStatus::Ready(LyricsResult::Synced(lines)) = &s.lyrics else {
        return None;
    };
    Some(Event::Line {
        index,
        text: lines[index].text.clone(),
        start_ms: i128::from(lines[index].time_ms) - offset(s),
        end_ms: lines
            .get(index + 1)
            .map(|l| i128::from(l.time_ms) - offset(s))
            .or_else(|| s.now_playing.as_ref()?.track.duration_ms.map(i128::from)),
    })
}

fn next_boundary(s: &Snapshot, now: i64) -> Option<Duration> {
    if s.lyrics_hidden || !s.now_playing.as_ref()?.is_playing {
        return None;
    }
    let LyricsStatus::Ready(LyricsResult::Synced(lines)) = &s.lyrics else {
        return None;
    };
    let position = crate::server::playback_position(s, now)? + offset(s);
    let clock_wait = (i128::from(s.now_playing.as_ref()?.sampled_at) - i128::from(now)).max(0);
    lines
        .iter()
        .map(|l| i128::from(l.time_ms))
        .filter(|&t| t > position)
        .min()
        .map(|t| Duration::from_millis((clock_wait + t - position).min(i128::from(u64::MAX)) as u64))
}

async fn send(socket: &mut WebSocket, event: &Event) -> bool {
    // No outgoing queue: one frame in flight, one latest snapshot in watch, and a send deadline.
    let text = serde_json::to_string(event).expect("API event serialization");
    if text.len() > MAX_EVENT_BYTES {
        return false;
    }
    send_deadline(socket.send(Message::Text(text.into()))).await
}

async fn send_deadline(send: impl std::future::Future<Output = Result<(), axum::Error>>) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(5), send).await,
        Ok(Ok(()))
    )
}

pub async fn pump(mut socket: WebSocket, hub: Arc<Hub>, base: String, mut auth: Option<tokio::sync::watch::Receiver<()>>, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    tokio::select! {
        biased;
        _ = crate::server::cancelled(&mut shutdown) => {
            let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(None))).await;
        }
        _ = pump_events(&mut socket, hub, base) => {}
        _ = async {
            match &mut auth {
                Some(rx) => { let _ = rx.changed().await; }
                None => std::future::pending::<()>().await,
            }
        } => {
            // Rotation cancels even an in-flight send. Bound the closing handshake too.
            let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(None))).await;
        }
    }
}

async fn pump_events(socket: &mut WebSocket, hub: Arc<Hub>, base: String) {
    let mut rx = hub.subscribe();
    if !send(socket, &Event::Hello { version: 1 }).await {
        return;
    }
    let mut previous = vec![];
    let mut previous_line = None;
    loop {
        let snapshot = rx.borrow_and_update().clone();
        let events = state_events(&snapshot, &base);
        for (index, event) in events.iter().enumerate() {
            if previous.get(index) != Some(event) && !send(socket, event).await {
                return;
            }
        }
        let now = crate::playback::system::now_unix_ms();
        let line = line_event(&snapshot, now);
        // Use the same clock sample for selection and scheduling: a boundary crossed
        // during a send must wake immediately, rather than be skipped.
        let deadline = next_boundary(&snapshot, now)
            .and_then(|delay| tokio::time::Instant::now().checked_add(delay));
        // A changed track/lyrics must publish its line even if its text and timing match.
        if (line != previous_line || previous != events)
            && let Some(event) = &line
            && !send(socket, event).await
        {
            return;
        }
        previous = events;
        previous_line = line;
        tokio::select! {
            changed = rx.changed() => { if changed.is_err() { return; } }
            _ = async { match deadline { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending().await } } => {}
            // v1 is read-only. Closing on any input also bounds unsolicited traffic.
            _ = socket.recv() => { return; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LyricLine, LyricWord, NowPlaying, Source, Track};

    pub(crate) fn fixture() -> Snapshot {
        Snapshot {
            now_playing: Some(NowPlaying {
                track: Track {
                    title: "Song".into(),
                    artist: "Artist".into(),
                    duration_ms: Some(3000),
                    art_url: Some("/art/key".into()),
                    ..Default::default()
                },
                position_ms: 1000,
                sampled_at: 10000,
                is_playing: false,
                source: Source::System,
            }),
            global_offset_ms: 100,
            track_offset_ms: 150,
            lyrics: LyricsStatus::Ready(LyricsResult::Synced(vec![
                LyricLine {
                    time_ms: 1000,
                    text: "Hello".into(),
                    words: vec![
                        LyricWord {
                            time_ms: 1000,
                            text: "Hel".into(),
                        },
                        LyricWord {
                            time_ms: 1400,
                            text: "lo".into(),
                        },
                    ],
                },
                LyricLine {
                    time_ms: 2000,
                    text: "World".into(),
                    words: vec![],
                },
            ])),
            ..Default::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn slow_client_send_deadline_and_latest_snapshot_are_bounded() {
        assert!(!send_deadline(std::future::pending()).await);
        let hub = Hub::new(Snapshot::default());
        let mut rx = hub.subscribe();
        for offset in 0..10000 {
            hub.modify(|s| s.global_offset_ms = offset);
        }
        assert_eq!(rx.borrow_and_update().global_offset_ms, 9999);
        assert!(!rx.has_changed().unwrap());
    }

    #[test]
    fn documented_examples_match_every_serialized_event() {
        let s = fixture();
        let mut events = vec![Event::Hello { version: 1 }];
        events.extend(state_events(&s, "http://127.0.0.1:7878"));
        events.push(line_event(&s, 10000).unwrap());
        events.push(Event::Idle);
        // Windows checkouts may convert the doc to CRLF.
        let docs = include_str!("../../docs/websocket-api.md").replace("\r\n", "\n");
        let examples: Vec<serde_json::Value> = docs
            .split("```json\n")
            .skip(1)
            .map(|part| serde_json::from_str(part.split("```").next().unwrap().trim()).unwrap())
            .collect();
        assert_eq!(
            events
                .iter()
                .map(|e| serde_json::to_value(e).unwrap())
                .collect::<Vec<_>>(),
            examples
        );
    }

    #[test]
    fn offsets_words_hidden_idle_and_lyric_kinds() {
        let mut s = fixture();
        let json = serde_json::to_value(state_events(&s, "")).unwrap();
        assert_eq!(json[2]["lines"][0]["timeMs"], 750);
        assert_eq!(json[2]["lines"][0]["words"][1]["timeMs"], 1150);
        assert!(json[2]["lines"][1].get("words").is_none());
        assert!(matches!(
            line_event(&s, 10000),
            Some(Event::Line {
                start_ms: 750,
                end_ms: Some(1750),
                ..
            })
        ));
        s.global_offset_ms = 2000;
        assert!(matches!(
            line_event(&s, 10000),
            Some(Event::Line {
                start_ms: -150,
                end_ms: Some(3000),
                ..
            })
        ));
        s.lyrics_hidden = true;
        assert!(
            matches!(&state_events(&s, "")[2], Event::Lyrics { kind: "hidden", lines } if lines.is_empty())
        );
        assert!(line_event(&s, i64::MAX).is_none());
        assert!(next_boundary(&s, 10000).is_none());
        s.lyrics_hidden = false;
        for (lyrics, kind) in [
            (LyricsStatus::Loading, "loading"),
            (LyricsStatus::Error, "error"),
            (LyricsStatus::Ready(LyricsResult::NotFound), "notFound"),
            (
                LyricsStatus::Ready(LyricsResult::Instrumental),
                "instrumental",
            ),
            (
                LyricsStatus::Ready(LyricsResult::PlainOnly("one\ntwo".into())),
                "plain",
            ),
        ] {
            s.lyrics = lyrics;
            assert!(
                matches!(&state_events(&s, "")[2], Event::Lyrics { kind: k, .. } if *k == kind)
            );
            assert!(line_event(&s, 10000).is_none());
        }
        s.now_playing = None;
        assert_eq!(state_events(&s, ""), [Event::Idle]);
    }

    #[test]
    fn future_sample_boundary_waits_for_wall_clock_to_catch_up() {
        let mut s = fixture();
        let np = s.now_playing.as_mut().unwrap();
        np.is_playing = true;
        np.position_ms = 749; // Effective position 999: one millisecond before the first line.
        assert_eq!(next_boundary(&s, 5000), Some(Duration::from_millis(5001)));
        assert_eq!(next_boundary(&s, 9999), Some(Duration::from_millis(2)));
        assert_eq!(next_boundary(&s, 10000), Some(Duration::from_millis(1)));
        assert!(line_event(&s, 10000).is_none());
        assert!(line_event(&s, 10001).is_some());
        assert_eq!(next_boundary(&s, 10001), Some(Duration::from_millis(1000)));
        s.now_playing.as_mut().unwrap().sampled_at = i64::MAX;
        assert_eq!(next_boundary(&s, i64::MIN), Some(Duration::from_millis(u64::MAX)));
    }

    #[test]
    fn boundary_reschedules_on_seek_pause_track_offset_and_hide() {
        let mut s = fixture();
        assert_eq!(next_boundary(&s, 10000), None);
        s.now_playing.as_mut().unwrap().is_playing = true;
        assert_eq!(next_boundary(&s, 10000), Some(Duration::from_millis(750)));
        assert_eq!(next_boundary(&s, 10750), None);
        s.now_playing.as_mut().unwrap().position_ms = 0;
        assert_eq!(next_boundary(&s, 10000), Some(Duration::from_millis(750)));
        s.track_offset_ms = -100;
        assert_eq!(next_boundary(&s, 10000), Some(Duration::from_millis(1000)));
        s.lyrics_hidden = true;
        assert_eq!(next_boundary(&s, 10000), None);
        s.lyrics_hidden = false;
        s.now_playing = None;
        assert_eq!(next_boundary(&s, 10000), None);
    }
}
