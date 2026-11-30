//! Optional Spotify Web API poller (currently-playing), used to refine timing.
use super::{system::{changed_beyond_drift, now_unix_ms}, PlaybackEvent, SourceSnapshot};
use crate::model::Track;
use crate::spotify_auth::{AuthError, SpotifyAuth};
use serde::Deserialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch, Notify};

const STALE_AFTER: Duration = Duration::from_secs(45);

const CURRENTLY_PLAYING: &str = "https://api.spotify.com/v1/me/player/currently-playing";

#[derive(Deserialize)]
struct Image {
    url: String,
    #[serde(default)]
    width: Option<u32>,
}
#[derive(Deserialize)]
struct Album {
    name: Option<String>,
    #[serde(default)]
    images: Vec<Image>,
}
#[derive(Deserialize)]
struct Artist {
    name: String,
}
#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    duration_ms: Option<u64>,
    #[serde(default)]
    artists: Vec<Artist>,
    album: Option<Album>,
}
#[derive(Deserialize)]
struct Playing {
    progress_ms: Option<u64>,
    #[serde(default)]
    is_playing: bool,
    item: Option<Item>,
}

/// Turn a currently-playing response into a snapshot. Ads, episodes and empty bodies → None.
pub fn parse_currently_playing(status: u16, body: &str, sampled_at: i64) -> Option<SourceSnapshot> {
    if status != 200 {
        return None;
    }
    let p: Playing = serde_json::from_str(body).ok()?;
    let item = p.item.filter(|i| i.kind == "track")?;
    let art_url = item
        .album
        .as_ref()
        .and_then(|a| a.images.iter().max_by_key(|i| i.width.unwrap_or(0)))
        .map(|i| i.url.clone());
    Some(SourceSnapshot {
        track: Track {
            title: item.name,
            artist: item.artists.into_iter().map(|a| a.name).collect::<Vec<_>>().join(", "),
            album: item.album.and_then(|a| a.name),
            duration_ms: item.duration_ms,
            art_url,
        },
        position_ms: p.progress_ms.unwrap_or(0),
        sampled_at,
        is_playing: p.is_playing,
    })
}

/// `Retry-After` wins; otherwise 2 s while Spotify's data is on screen, 10 s otherwise.
pub fn next_poll_delay(spotify_used: bool, retry_after_s: Option<u64>) -> Duration {
    match retry_after_s {
        Some(s) => Duration::from_secs(s.max(1)),
        None if spotify_used => Duration::from_secs(2),
        None => Duration::from_secs(10),
    }
}

enum Poll {
    Ok(Option<SourceSnapshot>),
    RateLimited(u64),
    Unauthorized,
    Failed,
}

async fn poll_once(http: &reqwest::Client, token: &str) -> Poll {
    let t0 = now_unix_ms();
    let resp = match http.get(CURRENTLY_PLAYING).bearer_auth(token).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::debug!("spotify poll failed: {e}");
            return Poll::Failed;
        }
    };
    let sampled_at = (t0 + now_unix_ms()) / 2;
    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = if status == 200 { resp.text().await } else { Ok(String::new()) };
    classify_reply(status, body, retry_after.as_deref(), sampled_at)
}

/// Unreadable replies are outages, not successful samples of empty playback.
fn classify_reply<E>(
    status: u16,
    body: Result<String, E>,
    retry_after: Option<&str>,
    sampled_at: i64,
) -> Poll {
    match status {
        200 => match body {
            Ok(body) if serde_json::from_str::<serde_json::Value>(&body).is_ok() => {
                Poll::Ok(parse_currently_playing(status, &body, sampled_at))
            }
            _ => Poll::Failed,
        },
        204 => Poll::Ok(None),
        401 => Poll::Unauthorized,
        429 => Poll::RateLimited(retry_after.and_then(|v| v.parse::<u64>().ok()).unwrap_or(30).clamp(1, 120)),
        _ => Poll::Failed,
    }
}

/// Keep the last published sample as the drift baseline; small errors must not accumulate unseen.
async fn publish_poll(
    last: &mut Option<Option<SourceSnapshot>>,
    snap: Option<SourceSnapshot>,
    tx: &mpsc::Sender<PlaybackEvent>,
    generation: u64,
) -> bool {
    if last.as_ref().is_none_or(|old| changed_beyond_drift(old.as_ref(), snap.as_ref())) {
        *last = Some(snap.clone());
        return tx.send(PlaybackEvent::Spotify { generation, snapshot: snap }).await.is_ok();
    }
    true
}

fn is_stale(age: Duration, playing: bool) -> bool {
    playing && age > STALE_AFTER
}

async fn publish_success(
    last: &mut Option<Option<SourceSnapshot>>,
    last_success: &mut Option<Instant>,
    snap: Option<SourceSnapshot>,
    now: Instant,
    tx: &mpsc::Sender<PlaybackEvent>,
    generation: u64,
) -> bool {
    *last_success = Some(now);
    publish_poll(last, snap, tx, generation).await
}

async fn expire_stale(
    last: &mut Option<Option<SourceSnapshot>>,
    last_success: Option<Instant>,
    now: Instant,
    tx: &mpsc::Sender<PlaybackEvent>,
    generation: u64,
) -> bool {
    let playing = last.as_ref().and_then(Option::as_ref).is_some_and(|s| s.is_playing);
    if last_success.is_some_and(|t| is_stale(now.duration_since(t), playing)) {
        return publish_poll(last, None, tx, generation).await;
    }
    true
}

/// Keep expiry independent of request latency and Retry-After, without cancelling either wait.
async fn with_expiry<F: std::future::Future>(
    future: F,
    last: &mut Option<Option<SourceSnapshot>>,
    last_success: Option<Instant>,
    tx: &mpsc::Sender<PlaybackEvent>,
    generation: u64,
) -> Option<F::Output> {
    tokio::pin!(future);
    loop {
        let playing = last.as_ref().and_then(Option::as_ref).is_some_and(|s| s.is_playing);
        let expiry = async {
            if let Some(t) = last_success.filter(|_| playing) {
                // is_stale is strict: the sample is still valid exactly at the limit.
                tokio::time::sleep_until((t + STALE_AFTER + Duration::from_nanos(1)).into()).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            biased;
            result = &mut future => return Some(result),
            _ = expiry => {
                if !expire_stale(last, last_success, Instant::now(), tx, generation).await {
                    return None;
                }
            }
        }
    }
}

async fn wait_for_next_poll(
    delay: Duration,
    rate_limited: bool,
    spotify_used: &mut watch::Receiver<bool>,
    wake: &Notify,
) {
    tokio::select! {
        _ = tokio::time::sleep(delay) => {}
        // An OS-side change (track skip, seek) re-polls at once, unless we're backing off.
        _ = wake.notified(), if !rate_limited => {}
        _ = spotify_used.changed(), if !rate_limited => {}
    }
}

/// Poll forever while connected. `client_id` is read fresh each round (Settings may change it).
pub async fn run_poller(
    auth: Arc<SpotifyAuth>,
    client_id: impl Fn() -> Option<String> + Send + 'static,
    tx: mpsc::Sender<PlaybackEvent>,
    mut spotify_used: watch::Receiver<bool>,
    wake: Arc<Notify>,
) {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).build().expect("http client");
    let mut connected = auth.watch_connected();
    let mut last: Option<Option<SourceSnapshot>> = None;
    let mut last_success = None;
    let mut last_generation = *auth.generation();
    loop {
        let generation = *auth.generation();
        if generation != last_generation {
            last_generation = generation;
            last = None;
            last_success = None;
            if tx.send(PlaybackEvent::Spotify { generation, snapshot: None }).await.is_err() { return; }
        }
        let cid = client_id();
        if !*connected.borrow_and_update() || cid.is_none() {
            last_success = None;
            if last.take().is_some() {
                let _ = tx.send(PlaybackEvent::Spotify { generation, snapshot: None }).await;
            }
            tokio::select! {
                _ = connected.changed() => {}
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            }
            continue;
        }
        let cid = cid.unwrap();
        let mut retry_after = None;
        let request = async {
            let token = auth.access_token(&cid).await?;
            let mut res = poll_once(&http, &token).await;
            if matches!(res, Poll::Unauthorized) {
                auth.invalidate(generation);
                if let Ok(t) = auth.access_token(&cid).await {
                    res = poll_once(&http, &t).await;
                }
            }
            Ok::<_, AuthError>(res)
        };
        let Some(result) = with_expiry(request, &mut last, last_success, &tx, generation).await else {
            return;
        };
        if *auth.generation() != generation { continue; }
        match result {
            Ok(res) => match res {
                Poll::Ok(snap) => {
                    if !publish_success(&mut last, &mut last_success, snap, Instant::now(), &tx, generation).await {
                        return;
                    }
                }
                Poll::RateLimited(s) => retry_after = Some(s),
                Poll::Unauthorized | Poll::Failed => retry_after = Some(10),
            },
            // Revoked already disconnected; a refresh token removed outside the app (Credential
            // Manager) must disconnect too, or this loop would spin without ever waiting.
            Err(AuthError::Revoked) => continue,
            Err(AuthError::NotConnected) => {
                auth.disconnect_generation(generation);
                continue;
            }
            Err(e) => {
                tracing::warn!("{e}");
                retry_after = Some(15);
            }
        }
        let delay = next_poll_delay(*spotify_used.borrow_and_update(), retry_after);
        let rate_limited = retry_after.is_some();
        let wait = wait_for_next_poll(delay, rate_limited, &mut spotify_used, &wake);
        if with_expiry(wait, &mut last, last_success, &tx, generation).await.is_none() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const TRACK: &str = r#"{"timestamp":1,"progress_ms":61000,"is_playing":true,"currently_playing_type":"track",
      "item":{"type":"track","name":"Song","duration_ms":200000,"artists":[{"name":"A"},{"name":"B"}],
      "album":{"name":"Album","images":[{"url":"https://i.scdn.co/big","width":640},{"url":"https://i.scdn.co/small","width":64}]}}}"#;

    #[test]
    fn unreadable_replies_fail() {
        for body in ["{oops", "", "<html>"] {
            assert!(matches!(classify_reply(200, Ok::<_, ()>(body.into()), None, 5000), Poll::Failed), "{body:?}");
        }
        assert!(matches!(classify_reply(200, Err::<String, _>("body read failed"), None, 5000), Poll::Failed));
    }

    #[test]
    fn readable_replies_preserve_playback_semantics() {
        for body in [
            r#"{"currently_playing_type":"ad","item":null,"is_playing":true}"#,
            r#"{"currently_playing_type":"episode","item":{"type":"episode","name":"x"},"is_playing":true}"#,
            r#"{"item":null}"#,
        ] {
            assert!(matches!(classify_reply(200, Ok::<_, ()>(body.into()), None, 5000), Poll::Ok(None)));
        }
        let Poll::Ok(Some(snap)) = classify_reply(200, Ok::<_, ()>(TRACK.into()), None, 5000) else {
            panic!("a valid track must produce a sample");
        };
        assert_eq!(snap, parse_currently_playing(200, TRACK, 5000).unwrap());
        assert!(matches!(classify_reply(204, Err::<String, _>(()), None, 5000), Poll::Ok(None)));
        assert!(matches!(classify_reply(401, Ok::<_, ()>(String::new()), None, 0), Poll::Unauthorized));
        assert!(matches!(classify_reply(500, Ok::<_, ()>(TRACK.into()), None, 0), Poll::Failed));
    }

    #[test]
    fn retry_after_is_bounded_and_defaults_to_thirty_seconds() {
        for (header, expected) in [(Some("5"), 5), (Some("86400"), 120), (Some("abc"), 30), (None, 30), (Some("0"), 1)] {
            assert!(matches!(classify_reply(429, Ok::<_, ()>(String::new()), header, 0), Poll::RateLimited(s) if s == expected));
        }
    }

    #[tokio::test]
    async fn unreadable_replies_preserve_sample_and_success_time_until_expiry() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = None;
        let mut success = None;
        let start = Instant::now();
        let first = parse_currently_playing(200, TRACK, 5000);
        assert!(publish_success(&mut last, &mut success, first.clone(), start, &tx, 0).await);
        rx.try_recv().unwrap();
        for (n, body) in ["{oops", "", "<html>"].into_iter().enumerate() {
            let now = start + Duration::from_secs((n as u64 + 1) * 10);
            // Apply the same success-only publication rule as run_poller.
            if let Poll::Ok(snap) = classify_reply(200, Ok::<_, ()>(body.into()), None, 5000) {
                assert!(publish_success(&mut last, &mut success, snap, now, &tx, 0).await);
            }
            assert_eq!(last, Some(first.clone()));
            assert_eq!(success, Some(start));
            assert!(expire_stale(&mut last, success, now, &tx, 0).await);
            assert!(rx.try_recv().is_err());
        }
        assert!(expire_stale(&mut last, success, start + STALE_AFTER, &tx, 0).await);
        assert!(rx.try_recv().is_err());
        let expired = start + STALE_AFTER + Duration::from_nanos(1);
        assert!(expire_stale(&mut last, success, expired, &tx, 0).await);
        assert_eq!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { generation: 0, snapshot: None });
        assert_eq!(success, Some(start));
        assert!(expire_stale(&mut last, success, expired + STALE_AFTER, &tx, 0).await);
        assert!(rx.try_recv().is_err());
    }

    #[test] fn parses_track() {
        let s = parse_currently_playing(200, TRACK, 5000).unwrap();
        assert_eq!(s.track.title, "Song");
        assert_eq!(s.track.artist, "A, B");
        assert_eq!(s.track.album.as_deref(), Some("Album"));
        assert_eq!(s.track.duration_ms, Some(200_000));
        assert_eq!(s.track.art_url.as_deref(), Some("https://i.scdn.co/big"));
        assert_eq!((s.position_ms, s.sampled_at, s.is_playing), (61_000, 5000, true));
    }
    #[test] fn ad_is_none() {
        assert!(parse_currently_playing(200, r#"{"currently_playing_type":"ad","item":null,"is_playing":true}"#, 0).is_none());
        assert!(parse_currently_playing(200, r#"{"currently_playing_type":"episode","item":{"type":"episode","name":"x"},"is_playing":true}"#, 0).is_none());
    }
    #[test] fn no_content_is_none() { assert!(parse_currently_playing(204, "", 0).is_none()); }
    #[test] fn garbage_is_none() { assert!(parse_currently_playing(200, "{oops", 0).is_none()); }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn missing_credential_disconnects_instead_of_spinning() {
        let auth = std::sync::Arc::new(SpotifyAuth::with_keyring_user("test-poller-missing"));
        auth.force_connected();
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let (_used_tx, used_rx) = tokio::sync::watch::channel(false);
        let task = tokio::spawn(run_poller(auth.clone(), || Some("cid".to_string()), tx, used_rx, std::sync::Arc::new(tokio::sync::Notify::new())));
        tokio::time::timeout(Duration::from_secs(5), async {
            while auth.is_connected() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.expect("a missing refresh token must disconnect");
        task.abort();
    }
    #[tokio::test(start_paused = true)]
    async fn rate_limited_wait_ignores_usage_changes_and_wakes() {
        let (used_tx, mut used_rx) = watch::channel(true);
        let wake = Notify::new();
        let delay = next_poll_delay(*used_rx.borrow_and_update(), Some(60));
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = Some(parse_currently_playing(200, TRACK, 5000));
        let success = Some(Instant::now() - STALE_AFTER - Duration::from_secs(1));
        {
            let wait = wait_for_next_poll(delay, true, &mut used_rx, &wake);
            let wait = with_expiry(wait, &mut last, success, &tx, 0);
            tokio::pin!(wait);
            assert!(futures_util::poll!(&mut wait).is_pending());
            assert_eq!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { generation: 0, snapshot: None });
            // The pipeline stops using Spotify when its sample expires.
            used_tx.send(false).unwrap();
            wake.notify_one();
            assert!(futures_util::poll!(&mut wait).is_pending());
            tokio::time::advance(delay - Duration::from_millis(1)).await;
            assert!(futures_util::poll!(&mut wait).is_pending());
            tokio::time::advance(Duration::from_millis(1)).await;
            assert_eq!(wait.await, Some(()));
        }
        assert!(used_rx.has_changed().unwrap());
        // Consume the guarded-off change before computing the next delay, as the poller does.
        assert_eq!(next_poll_delay(*used_rx.borrow_and_update(), None), Duration::from_secs(10));
        assert!(!used_rx.has_changed().unwrap());
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn normal_wait_wakes_on_usage_change() {
        let (used_tx, mut used_rx) = watch::channel(false);
        let wake = Notify::new();
        let delay = next_poll_delay(*used_rx.borrow_and_update(), None);
        let wait = wait_for_next_poll(delay, false, &mut used_rx, &wake);
        tokio::pin!(wait);
        assert!(futures_util::poll!(&mut wait).is_pending());
        used_tx.send(true).unwrap();
        assert!(futures_util::poll!(&mut wait).is_ready());
    }

    #[test] fn poll_delays() {
        assert_eq!(next_poll_delay(true, None), Duration::from_secs(2));
        assert_eq!(next_poll_delay(false, None), Duration::from_secs(10));
        assert_eq!(next_poll_delay(true, Some(30)), Duration::from_secs(30));
    }

    #[tokio::test]
    async fn normal_progress_is_not_sent_but_seek_is() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = None;
        let first = parse_currently_playing(200, TRACK, 5000);
        assert!(publish_poll(&mut last, first.clone(), &tx, 0).await);
        let mut next = first.unwrap();
        next.sampled_at += 2000;
        next.position_ms += 2000;
        assert!(publish_poll(&mut last, Some(next.clone()), &tx, 0).await);
        assert!(matches!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { snapshot: Some(_), .. }));
        assert!(rx.try_recv().is_err());
        next.sampled_at += 2000;
        next.position_ms += 20000;
        assert!(publish_poll(&mut last, Some(next), &tx, 0).await);
        assert!(matches!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { snapshot: Some(_), .. }));
        assert!(publish_poll(&mut last, None, &tx, 0).await);
        assert_eq!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { generation: 0, snapshot: None });
        assert!(publish_poll(&mut last, None, &tx, 0).await);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn stale_only_after_limit_and_while_playing() {
        assert!(!is_stale(STALE_AFTER - Duration::from_millis(1), true));
        assert!(!is_stale(STALE_AFTER, true));
        assert!(is_stale(STALE_AFTER + Duration::from_millis(1), true));
        assert!(!is_stale(STALE_AFTER + Duration::from_secs(60), false));
    }

    #[tokio::test]
    async fn outage_clears_once_and_recovery_is_published() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = None;
        let now = Instant::now();
        let mut success = None;
        let first = parse_currently_playing(200, TRACK, 5000);
        assert!(publish_success(&mut last, &mut success, first.clone(), now, &tx, 0).await);
        rx.try_recv().unwrap();
        let expired = now + STALE_AFTER + Duration::from_millis(1);
        assert!(expire_stale(&mut last, success, expired, &tx, 0).await);
        assert_eq!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { generation: 0, snapshot: None });
        assert_eq!(last, Some(None));
        assert!(expire_stale(&mut last, success, expired + STALE_AFTER, &tx, 0).await);
        assert!(rx.try_recv().is_err());
        // Even an identical sample must be sent after the baseline was cleared.
        assert!(publish_success(&mut last, &mut success, first, expired, &tx, 0).await);
        assert!(matches!(rx.try_recv().unwrap(), PlaybackEvent::Spotify { snapshot: Some(_), .. }));
    }

    #[tokio::test]
    async fn successful_suppressed_polls_reset_age_and_paused_samples_do_not_expire() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = None;
        let mut success = None;
        let start = Instant::now();
        let mut snap = parse_currently_playing(200, TRACK, 5000).unwrap();
        for n in 0..4 {
            let now = start + Duration::from_secs(n * 40);
            assert!(publish_success(&mut last, &mut success, Some(snap.clone()), now, &tx, 0).await);
            if n == 0 { rx.try_recv().unwrap(); }
            assert!(expire_stale(&mut last, success, now + Duration::from_secs(40), &tx, 0).await);
            assert!(rx.try_recv().is_err());
            snap.position_ms += 40_000;
            snap.sampled_at += 40_000;
        }
        snap.is_playing = false;
        assert!(publish_success(&mut last, &mut success, Some(snap), start, &tx, 0).await);
        rx.try_recv().unwrap();
        assert!(expire_stale(&mut last, success, start + STALE_AFTER * 10, &tx, 0).await);
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn expiry_during_a_wait_preserves_the_future_and_does_not_repeat() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut last = Some(parse_currently_playing(200, TRACK, 5000));
        let success = Some(Instant::now() - STALE_AFTER - Duration::from_secs(1));
        let wait = async {
            assert_eq!(rx.recv().await.unwrap(), PlaybackEvent::Spotify { generation: 0, snapshot: None });
            tokio::task::yield_now().await;
            assert!(rx.try_recv().is_err());
            42
        };
        let result = tokio::time::timeout(
            Duration::from_secs(1), with_expiry(wait, &mut last, success, &tx, 0),
        ).await.unwrap();
        assert_eq!(result, Some(42));
        assert_eq!(last, Some(None));
        // A completed request wins over expiry; no detached timer can clear its new sample.
        assert_eq!(with_expiry(async { 7 }, &mut last, success, &tx, 0).await, Some(7));
    }
}
