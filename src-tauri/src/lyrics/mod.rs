pub mod cache;
pub mod export;
pub mod local;
pub mod lrclib;
pub mod matching;

use crate::model::{LyricsResult, Track};
use crate::normalize::track_key;
use serde::Serialize;
use std::path::PathBuf;
use std::time::SystemTime;

pub use lrclib::{LookupResult, LrclibClient, LyricsError};

/// What the hub publishes for the current track. `Error` renders like NotFound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "result", rename_all = "camelCase")]
pub enum LyricsStatus {
    Loading,
    Ready(LyricsResult),
    Error,
}

pub struct LyricsService {
    local_dir: PathBuf,
    pub(crate) cache: cache::LyricsCache,
    client: LrclibClient,
}

impl LyricsService {
    pub fn new(local_dir: PathBuf, cache_dir: PathBuf, client: LrclibClient) -> Self {
        Self { local_dir, cache: cache::LyricsCache::new(cache_dir), client }
    }

    pub fn local_dir(&self) -> &std::path::Path {
        &self.local_dir
    }

    /// Save an editable override without replacing any existing file.
    pub fn export_local(&self, track: &Track, lines: &[crate::model::LyricLine]) -> std::io::Result<PathBuf> {
        use std::io::Write;
        std::fs::create_dir_all(&self.local_dir)?;
        let path = self.local_dir.join(export::lrc_file_name(track));
        export::write_new(&path, |file| file.write_all(export::format_lrc(lines).as_bytes()))?;
        Ok(path)
    }

    pub fn clear_cache(&self) -> std::io::Result<()> {
        self.cache.clear()
    }

    pub fn invalidate(&self, key: &str) -> std::io::Result<()> {
        self.cache.remove(key)
    }

    /// Local override, then cache, then LRCLIB. Only complete successful lookups are cached.
    pub async fn resolve(&self, t: &Track) -> Result<LookupResult, LyricsError> {
        if let Some(r) = local::find_local(&self.local_dir, t) {
            return Ok(LookupResult::complete(r));
        }
        let key = track_key(t);
        let token = self.cache.token(&key);
        if let Some(r) = self.cache.get(&key, t.duration_ms, SystemTime::now()) {
            return Ok(LookupResult::complete(r));
        }
        let r = self.client.lookup(t).await?;
        if r.cacheable {
            self.cache.put_if_valid(&key, token, &r.result, t.duration_ms, SystemTime::now());
        }
        Ok(r)
    }

    /// Resolve with retries on network errors. Returns `None` as soon as `is_current()` turns
    /// false (the track changed meanwhile), so a stale result is never published.
    /// The flag is false for an `Error` or an incomplete fallback.
    pub async fn resolve_until(
        &self,
        t: &Track,
        is_current: impl Fn() -> bool,
        retry_delays: &[std::time::Duration],
    ) -> Option<(LyricsStatus, bool)> {
        let mut delays = retry_delays.iter();
        loop {
            let res = self.resolve(t).await;
            if !is_current() {
                return None;
            }
            match res {
                Ok(r) => return Some((LyricsStatus::Ready(r.result), r.cacheable)),
                Err(e) => {
                    tracing::warn!("{e}");
                    let Some(d) = delays.next() else { return Some((LyricsStatus::Error, false)) };
                    tokio::time::sleep(*d).await;
                    if !is_current() {
                        return None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LyricsResult, Track};
    use url::Url;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn song() -> Track { Track { title: "Song".into(), artist: "Artist".into(), duration_ms: Some(200_000), ..Default::default() } }
    fn svc(root: &std::path::Path, base: &str) -> LyricsService {
        LyricsService::new(root.join("lyrics"), root.join("cache"), lrclib::LrclibClient::new(Url::parse(base).unwrap()))
    }

    // Each received request stays blocked until the test releases its response.
    struct HeldServer {
        base: String,
        requests: tokio::sync::mpsc::UnboundedReceiver<tokio::sync::oneshot::Sender<&'static str>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl HeldServer {
        async fn start() -> Self {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let (tx, requests) = tokio::sync::mpsc::unbounded_channel();
            let task = tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        let mut request = Vec::new();
                        while !request.ends_with(b"\r\n\r\n") {
                            request.push(socket.read_u8().await.unwrap());
                        }
                        let request = String::from_utf8(request).unwrap();
                        let target = request.split_whitespace().nth(1).unwrap();
                        let url = Url::parse(&format!("http://localhost{target}")).unwrap();
                        let search = url.path() == "/api/search";
                        assert!(search || url.path() == "/api/get");
                        let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
                        let duration = params.get("duration").map(|value| value.parse::<f64>().unwrap()).unwrap_or(200.0);
                        let (release, response) = tokio::sync::oneshot::channel::<&'static str>();
                        if tx.send(release).is_err() { return; }
                        let Ok(text) = response.await else { return; };
                        // Empty text represents an instrumental exact match, which still needs a search.
                        let record = serde_json::json!({"id":1,"trackName":params["track_name"],"artistName":params["artist_name"],
                            "duration":duration,"instrumental":text.is_empty(),"plainLyrics":text,
                            "syncedLyrics":if text.is_empty() { None } else { Some(format!("[00:01.00]{text}")) }});
                        let body = if search { serde_json::json!([record]) } else { record }.to_string();
                        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        socket.write_all(response.as_bytes()).await.unwrap();
                    });
                }
            });
            Self { base, requests, task }
        }

        async fn request(&mut self) -> tokio::sync::oneshot::Sender<&'static str> {
            self.requests.recv().await.unwrap()
        }

        async fn assert_cached(&mut self, service: &LyricsService, expected: LyricsResult) {
            self.assert_cached_for(service, &song(), expected).await;
        }

        async fn assert_cached_for(&mut self, service: &LyricsService, track: &Track, expected: LyricsResult) {
            tokio::select! {
                biased;
                _ = self.requests.recv() => panic!("cache-backed resolve made another network request"),
                result = service.resolve(track) => assert_eq!(result.map(|r| r.result), Ok(expected)),
            }
            assert!(self.requests.try_recv().is_err());
        }
    }

    impl Drop for HeldServer {
        fn drop(&mut self) { self.task.abort(); }
    }

    fn synced(text: &str) -> LyricsResult {
        LyricsResult::Synced(vec![crate::model::LyricLine { time_ms: 1000, text: text.into(), words: vec![] }])
    }

    async fn overlapping_duration(old_duration: Option<u64>, old_first: bool) {
        let mut server = HeldServer::start().await;
        let d = tempfile::tempdir().unwrap();
        let service = std::sync::Arc::new(svc(d.path(), &server.base));
        let old_track = Track { duration_ms: old_duration, ..song() };
        let old = tokio::spawn({ let s = service.clone(); async move { s.resolve(&old_track).await.map(|r| r.result) } });
        let old_response = server.request().await;
        let newer = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let new_response = server.request().await;
        if old_first {
            old_response.send("old").unwrap();
            assert_eq!(old.await.unwrap(), Ok(synced("old")));
            new_response.send("new").unwrap();
            assert_eq!(newer.await.unwrap(), Ok(synced("new")));
        } else {
            new_response.send("new").unwrap();
            assert_eq!(newer.await.unwrap(), Ok(synced("new")));
            old_response.send("old").unwrap();
            assert_eq!(old.await.unwrap(), Ok(synced("old")));
        }
        server.assert_cached(&service, synced("new")).await;
    }

    #[tokio::test]
    async fn duration_unknown_to_known_old_finishes_first() { overlapping_duration(None, true).await; }

    #[tokio::test]
    async fn duration_unknown_to_known_new_finishes_first() { overlapping_duration(None, false).await; }

    #[tokio::test]
    async fn duration_jump_old_finishes_first() { overlapping_duration(Some(190_000), true).await; }

    #[tokio::test]
    async fn duration_jump_new_finishes_first() { overlapping_duration(Some(190_000), false).await; }

    #[tokio::test]
    async fn duration_failed_newer_lookup_allows_older_cache_write() {
        for duration_ms in [None, Some(190_000)] {
            let mut server = HeldServer::start().await;
            let d = tempfile::tempdir().unwrap();
            let service = std::sync::Arc::new(svc(d.path(), &server.base));
            let old_track = Track { duration_ms, ..song() };
            let old = tokio::spawn({ let s = service.clone(); let t = old_track.clone(); async move { s.resolve(&t).await.map(|r| r.result) } });
            let old_response = server.request().await;
            let newer = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
            drop(server.request().await);
            assert!(newer.await.unwrap().is_err());
            old_response.send("old").unwrap();
            assert_eq!(old.await.unwrap(), Ok(synced("old")));
            server.assert_cached_for(&service, &old_track, synced("old")).await;
        }
    }

    #[tokio::test]
    async fn duration_noncacheable_newer_lookup_allows_older_cache_write() {
        let mut server = HeldServer::start().await;
        let d = tempfile::tempdir().unwrap();
        let service = std::sync::Arc::new(svc(d.path(), &server.base));
        let old = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let old_response = server.request().await;
        let newer = tokio::spawn({ let s = service.clone(); async move {
            s.resolve(&Track { duration_ms: Some(210_000), ..song() }).await.map(|r| r.result)
        } });
        server.request().await.send("").unwrap();
        drop(server.request().await);
        assert_eq!(newer.await.unwrap(), Ok(LyricsResult::Instrumental));
        old_response.send("old").unwrap();
        assert_eq!(old.await.unwrap(), Ok(synced("old")));
        server.assert_cached(&service, synced("old")).await;
    }

    #[tokio::test]
    async fn different_keys_cache_writes_complete_in_reverse_start_order() {
        let mut server = HeldServer::start().await;
        let d = tempfile::tempdir().unwrap();
        let service = std::sync::Arc::new(svc(d.path(), &server.base));
        let other = Track { title: "Other Song".into(), ..song() };
        let old = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let old_response = server.request().await;
        let newer = tokio::spawn({ let s = service.clone(); let t = other.clone(); async move { s.resolve(&t).await.map(|r| r.result) } });
        server.request().await.send("new").unwrap();
        assert_eq!(newer.await.unwrap(), Ok(synced("new")));
        old_response.send("old").unwrap();
        assert_eq!(old.await.unwrap(), Ok(synced("old")));
        server.assert_cached(&service, synced("old")).await;
        server.assert_cached_for(&service, &other, synced("new")).await;
    }

    async fn overlapping_reload(old_first: bool) {
        let mut server = HeldServer::start().await;
        let d = tempfile::tempdir().unwrap();
        let service = std::sync::Arc::new(svc(d.path(), &server.base));
        let old = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let old_response = server.request().await;
        service.invalidate(&track_key(&song())).unwrap();
        let replacement = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let new_response = server.request().await;
        if old_first {
            old_response.send("old").unwrap();
            assert_eq!(old.await.unwrap(), Ok(synced("old")));
            assert_eq!(service.cache.get(&track_key(&song()), song().duration_ms, SystemTime::now()), None,
                "invalidated lookup must not repopulate the cache");
            new_response.send("new").unwrap();
            assert_eq!(replacement.await.unwrap(), Ok(synced("new")));
        } else {
            new_response.send("new").unwrap();
            assert_eq!(replacement.await.unwrap(), Ok(synced("new")));
            old_response.send("old").unwrap();
            assert_eq!(old.await.unwrap(), Ok(synced("old")));
        }
        server.assert_cached(&service, synced("new")).await;
    }

    #[tokio::test]
    async fn reload_old_lookup_finishes_first() { overlapping_reload(true).await; }

    #[tokio::test]
    async fn reload_replacement_lookup_finishes_first() { overlapping_reload(false).await; }

    #[tokio::test]
    async fn track_change_still_caches_with_or_without_other_key_invalidation() {
        for invalidate_other in [false, true] {
            let mut server = HeldServer::start().await;
            let d = tempfile::tempdir().unwrap();
            let service = std::sync::Arc::new(svc(d.path(), &server.base));
            let current = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            let lookup = tokio::spawn({
                let s = service.clone(); let current = current.clone();
                async move { s.resolve_until(&song(), || current.load(std::sync::atomic::Ordering::SeqCst), &[]).await }
            });
            let response = server.request().await;
            current.store(false, std::sync::atomic::Ordering::SeqCst);
            if invalidate_other { service.invalidate("another key").unwrap(); }
            response.send("old").unwrap();
            assert_eq!(lookup.await.unwrap(), None);
            server.assert_cached(&service, synced("old")).await;
        }
    }

    #[tokio::test]
    async fn clear_cache_prevents_in_flight_write() {
        let mut server = HeldServer::start().await;
        let d = tempfile::tempdir().unwrap();
        let service = std::sync::Arc::new(svc(d.path(), &server.base));
        let lookup = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        let response = server.request().await;
        service.clear_cache().unwrap();
        response.send("old").unwrap();
        assert_eq!(lookup.await.unwrap(), Ok(synced("old")));
        assert_eq!(service.cache.get(&track_key(&song()), song().duration_ms, SystemTime::now()), None);
        let replacement = tokio::spawn({ let s = service.clone(); async move { s.resolve(&song()).await.map(|r| r.result) } });
        server.request().await.send("new").unwrap();
        assert_eq!(replacement.await.unwrap(), Ok(synced("new")));
        server.assert_cached(&service, synced("new")).await;
    }

    #[test] fn export_round_trips_through_local_lookup_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), "http://127.0.0.1:9");
        let lines = vec![
            crate::model::LyricLine { time_ms: 0, text: "start".into(), words: vec![] },
            crate::model::LyricLine { time_ms: 1234, text: "precise".into(), words: vec![] },
            crate::model::LyricLine { time_ms: 612_340, text: "".into(), words: vec![] },
        ];
        for track in [song(), Track { artist: "AC/DC".into(), title: "Who Are You?".into(), ..song() }] {
            let path = s.export_local(&track, &lines).unwrap();
            assert_eq!(local::find_local(s.local_dir(), &track), Some(LyricsResult::Synced(lines.clone())));
            let original = std::fs::read(&path).unwrap();
            let error = s.export_local(&track, &[]).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
    }

    #[test] fn exported_names_with_trailing_dots_and_long_parts_round_trip() {
        let lines = vec![crate::model::LyricLine { time_ms: 1000, text: "mine".into(), words: vec![] }];
        for track in [
            Track { title: "Song.".into(), ..song() },
            Track { artist: "Artist. ".into(), title: "Song... ".into(), ..song() },
            Track { title: "a".repeat(101), ..song() },
            Track { title: "\u{591c}".repeat(34), ..song() },
            Track { artist: "a".repeat(101), ..song() },
            Track { artist: "\u{591c}".repeat(34), ..song() },
        ] {
            let d = tempfile::tempdir().unwrap();
            let s = svc(d.path(), "http://127.0.0.1:9");
            s.export_local(&track, &lines).unwrap();
            assert_eq!(local::find_local(s.local_dir(), &track), Some(LyricsResult::Synced(lines.clone())), "{track:?}");
        }
    }

    #[tokio::test]
    async fn local_override_wins_over_cache() {
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), "http://127.0.0.1:9");
        s.cache.put(&crate::normalize::track_key(&song()), &LyricsResult::NotFound, Some(200_000), std::time::SystemTime::now());
        std::fs::create_dir_all(d.path().join("lyrics")).unwrap();
        std::fs::write(d.path().join("lyrics/Artist - Song.lrc"), "[00:01.00]mine").unwrap();
        assert!(matches!(s.resolve(&song()).await.map(|r| r.result), Ok(LyricsResult::Synced(_))));
    }

    #[tokio::test]
    async fn empty_local_file_falls_through_to_lrclib() {
        let m = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id":1,"trackName":"Song","artistName":"Artist","duration":200.0,"instrumental":false,"plainLyrics":"downloaded","syncedLyrics":"[00:01.00]downloaded"})))
            .expect(1).mount(&m).await;
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), &m.uri());
        std::fs::create_dir_all(s.local_dir()).unwrap();
        std::fs::write(s.local_dir().join("Artist - Song.lrc"), "").unwrap();
        assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(LyricsResult::Synced(vec![
            crate::model::LyricLine { time_ms: 1000, text: "downloaded".into(), words: vec![] },
        ])));
    }

    #[tokio::test]
    async fn network_error_not_cached() {
        let m = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(503)).mount(&m).await;
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), &m.uri());
        assert!(s.resolve(&song()).await.is_err());
        let n = std::fs::read_dir(d.path().join("cache")).map(|r| r.count()).unwrap_or(0);
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn exact_fallback_after_search_failure_is_not_cached_and_can_upgrade() {
        use serde_json::json;
        for instrumental in [false, true] {
            for response in [ResponseTemplate::new(503), ResponseTemplate::new(200).set_body_string("not json")] {
                let m = MockServer::start().await;
                let record = json!({"id":1,"trackName":"Song","artistName":"Artist","duration":200.0,
                    "instrumental":instrumental,"plainLyrics":if instrumental { None } else { Some("plain words") },"syncedLyrics":null});
                Mock::given(method("GET")).and(path("/api/get"))
                    .respond_with(ResponseTemplate::new(200).set_body_json(&record)).expect(2).mount(&m).await;
                let failed_search = Mock::given(method("GET")).and(path("/api/search"))
                    .respond_with(response).expect(1).mount_as_scoped(&m).await;
                let d = tempfile::tempdir().unwrap();
                let s = svc(d.path(), &m.uri());
                let expected = if instrumental { LyricsResult::Instrumental } else { LyricsResult::PlainOnly("plain words".into()) };
                assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(expected));
                assert!(s.cache.get(&track_key(&song()), song().duration_ms, SystemTime::now()).is_none());
                assert_eq!(std::fs::read_dir(d.path().join("cache")).map(|r| r.count()).unwrap_or(0), 0);
                drop(failed_search);
                let mut synced = record;
                synced["instrumental"] = json!(false);
                synced["syncedLyrics"] = json!("[00:01.00]recovered");
                Mock::given(method("GET")).and(path("/api/search"))
                    .respond_with(ResponseTemplate::new(200).set_body_json(json!([synced]))).expect(1).mount(&m).await;
                let recovered = s.resolve(&song()).await.map(|r| r.result).unwrap();
                assert!(matches!(&recovered, LyricsResult::Synced(lines) if lines[0].text == "recovered"));
                assert_eq!(s.cache.get(&track_key(&song()), song().duration_ms, SystemTime::now()), Some(recovered.clone()));
                assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(recovered));
            }
        }
    }

    #[tokio::test]
    async fn search_failure_without_exact_answer_is_retried_and_not_cached() {
        use serde_json::json;
        for response in [ResponseTemplate::new(503), ResponseTemplate::new(200).set_body_string("not json")] {
            for (get_response, duration) in [
                (ResponseTemplate::new(404), Some(200_000)),
                (ResponseTemplate::new(200).set_body_json(json!({"id":1,"trackName":"Other","artistName":"Artist",
                    "duration":200.0,"instrumental":true,"plainLyrics":"wrong","syncedLyrics":null})), Some(200_000)),
                (ResponseTemplate::new(404), None),
            ] {
                let m = MockServer::start().await;
                Mock::given(method("GET")).and(path("/api/get"))
                    .respond_with(get_response).expect(if duration.is_some() { 2 } else { 0 }).mount(&m).await;
                Mock::given(method("GET")).and(path("/api/search"))
                    .respond_with(response.clone()).expect(2).mount(&m).await;
                let d = tempfile::tempdir().unwrap();
                let s = svc(d.path(), &m.uri());
                let track = Track { duration_ms: duration, ..song() };
                assert_eq!(s.resolve_until(&track, || true, &[std::time::Duration::ZERO]).await, Some((LyricsStatus::Error, false)));
                assert!(s.cache.get(&track_key(&track), duration, SystemTime::now()).is_none());
            }
        }
    }

    #[tokio::test]
    async fn successful_exact_answers_are_cached_after_search() {
        use serde_json::json;
        for instrumental in [false, true] {
            let m = MockServer::start().await;
            Mock::given(method("GET")).and(path("/api/get"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id":1,"trackName":"Song","artistName":"Artist",
                    "duration":200.0,"instrumental":instrumental,"plainLyrics":if instrumental { None } else { Some("plain words") },"syncedLyrics":null})))
                .expect(1).mount(&m).await;
            Mock::given(method("GET")).and(path("/api/search"))
                .respond_with(ResponseTemplate::new(200).set_body_string("[]")).expect(1).mount(&m).await;
            let d = tempfile::tempdir().unwrap();
            let s = svc(d.path(), &m.uri());
            let expected = if instrumental { LyricsResult::Instrumental } else { LyricsResult::PlainOnly("plain words".into()) };
            assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(expected.clone()));
            assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(expected));
        }
    }

    #[tokio::test]
    async fn multi_artist_network_errors_at_each_step_are_not_cached() {
        use wiremock::matchers::query_param;
        for fail_at in 0..3 {
            let m = MockServer::start().await;
            Mock::given(method("GET")).and(path("/api/get"))
                .respond_with(ResponseTemplate::new(if fail_at == 0 { 503 } else { 404 })).expect(1).mount(&m).await;
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Artist, Guest"))
                .respond_with(ResponseTemplate::new(if fail_at == 1 { 503 } else { 200 }).set_body_string("[]"))
                .expect(if fail_at == 0 { 0 } else { 1 }).mount(&m).await;
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Artist"))
                .respond_with(ResponseTemplate::new(503)).expect(if fail_at == 2 { 1 } else { 0 }).mount(&m).await;
            let d = tempfile::tempdir().unwrap();
            let service = svc(d.path(), &m.uri());
            let track = Track { artist: "Artist, Guest".into(), ..song() };
            assert!(service.resolve(&track).await.is_err());
            assert!(service.cache.get(&track_key(&track), track.duration_ms, SystemTime::now()).is_none());
        }
    }

    #[tokio::test]
    async fn found_result_is_cached() {
        let m = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(404)).expect(1).mount(&m).await;
        Mock::given(method("GET")).and(path("/api/search")).respond_with(ResponseTemplate::new(200).set_body_string("[]")).expect(1).mount(&m).await;
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), &m.uri());
        assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(LyricsResult::NotFound));
        assert_eq!(s.resolve(&song()).await.map(|r| r.result), Ok(LyricsResult::NotFound)); // second from cache
    }

    #[tokio::test]
    async fn stale_result_is_discarded() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("lyrics")).unwrap();
        std::fs::write(d.path().join("lyrics/Artist - Song.lrc"), "[00:01.00]x").unwrap();
        let s = svc(d.path(), "http://127.0.0.1:9");
        assert_eq!(s.resolve_until(&song(), || false, &[]).await, None);
        assert!(matches!(s.resolve_until(&song(), || true, &[]).await, Some((LyricsStatus::Ready(_), true))));
    }

    #[tokio::test]
    async fn network_error_is_retried() {
        let m = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(503)).up_to_n_times(1).mount(&m).await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id":1,"trackName":"Song","artistName":"Artist","duration":200.0,"instrumental":false,"plainLyrics":"x","syncedLyrics":"[00:01.00]x"})))
            .mount(&m).await;
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), &m.uri());
        let r = s.resolve_until(&song(), || true, &[std::time::Duration::from_millis(10)]).await;
        assert!(matches!(r, Some((LyricsStatus::Ready(LyricsResult::Synced(_)), true))), "{r:?}");
    }

    #[tokio::test]
    async fn gives_up_after_retries() {
        let m = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(503)).expect(3).mount(&m).await;
        let d = tempfile::tempdir().unwrap();
        let s = svc(d.path(), &m.uri());
        let ms = std::time::Duration::from_millis(5);
        assert_eq!(s.resolve_until(&song(), || true, &[ms, ms]).await, Some((LyricsStatus::Error, false)));
    }
}
