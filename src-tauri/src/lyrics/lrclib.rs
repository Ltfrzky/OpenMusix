//! LRCLIB HTTP client. Lookup = `/api/get`, then `/api/search`, each filtered by the guard.
use super::matching::{passes_guard, to_result, LrclibRecord};
use crate::model::{LyricsResult, Track};
use crate::normalize::{clean_artist, clean_title};
use std::time::Duration;
use url::Url;

pub const DEFAULT_BASE: &str = "https://lrclib.net";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LyricsError {
    /// Transport error, timeout, 5xx or an unreadable body. Never cached.
    #[error("lyrics lookup failed: {0}")]
    Network(String),
}

#[derive(Debug)]
pub struct LookupResult {
    pub result: LyricsResult,
    /// False when a failed search prevented checking for a synced upgrade, so the result is incomplete.
    pub cacheable: bool,
}

impl LookupResult {
    pub(super) fn complete(result: LyricsResult) -> Self { Self { result, cacheable: true } }
}

pub fn user_agent() -> String {
    let repo = env!("CARGO_PKG_REPOSITORY");
    if repo.is_empty() {
        format!("OpenMusix/{}", env!("CARGO_PKG_VERSION"))
    } else {
        format!("OpenMusix/{} (+{repo})", env!("CARGO_PKG_VERSION"))
    }
}

pub struct LrclibClient {
    base: Url,
    http: reqwest::Client,
}

fn rank(q: &Track, r: &LrclibRecord) -> (u8, u64) {
    let kind = match to_result(r) {
        LyricsResult::Synced(_) => 0,
        LyricsResult::PlainOnly(_) => 1,
        _ => 2,
    };
    let delta = q.duration_ms.map(|d| (r.duration * 1000.0 - d as f64).abs() as u64).unwrap_or(0);
    (kind, delta)
}

fn has_lyrics(r: &LyricsResult) -> bool {
    matches!(r, LyricsResult::Synced(_) | LyricsResult::PlainOnly(_))
}

fn primary_artist(artist: &str) -> Option<String> {
    let lower = artist.to_ascii_lowercase();
    let split = [",", "&", ";", " x ", " feat. "].iter().filter_map(|separator| lower.find(separator)).min()?;
    let primary = artist[..split].trim();
    (!primary.is_empty()).then(|| primary.to_string())
}

impl LrclibClient {
    pub fn new(base: Url) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(user_agent())
            .timeout(Duration::from_secs(8))
            .build()
            .expect("reqwest client");
        Self { base, http }
    }

    fn url(&self, p: &str, params: &[(&str, String)]) -> Url {
        let mut u = self.base.join(p).expect("valid path");
        u.query_pairs_mut().extend_pairs(params.iter().map(|(k, v)| (*k, v.as_str())));
        u
    }

    /// GET returning `Ok(None)` on 404 and `Err` on transport/5xx/parse failure.
    async fn fetch(&self, url: Url) -> Result<Option<serde_json::Value>, LyricsError> {
        let mut resp = self.http.get(url).send().await.map_err(|e| LyricsError::Network(e.to_string()))?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(LyricsError::Network(format!("HTTP {status}")));
        }
        const MAX_RESPONSE_BYTES: usize = 8 * crate::lrc::MAX_INPUT_BYTES;
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| LyricsError::Network(e.to_string()))? {
            if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                return Err(LyricsError::Network("LRCLIB response too large".into()));
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map(Some).map_err(|e| LyricsError::Network(e.to_string()))
    }

    async fn search(&self, q: &Track, title: &str, artist: &str) -> Result<Vec<LrclibRecord>, LyricsError> {
        let params = [("track_name", title.to_string()), ("artist_name", artist.to_string())];
        let Some(found) = self.fetch(self.url("/api/search", &params)).await? else {
            return Ok(Vec::new());
        };
        let found = found.as_array().ok_or_else(|| LyricsError::Network("expected LRCLIB search array".into()))?;
        let mut passing: Vec<_> = found.iter().filter_map(LrclibRecord::from_value).filter(|r| passes_guard(q, r, true)).collect();
        passing.sort_by_key(|r| rank(q, r));
        Ok(passing)
    }

    pub async fn lookup(&self, q: &Track) -> Result<LookupResult, LyricsError> {
        let title = clean_title(&q.title, &q.artist);
        let artist = clean_artist(&q.artist);
        let mut instrumental_seen = false;
        // A plain-only exact match is kept as a fallback: LRCLIB often has a synced copy of
        // the same song under another record, which only the search step finds.
        let mut plain_fallback: Option<LyricsResult> = None;

        if let Some(d) = q.duration_ms {
            let mut params = vec![("track_name", title.clone()), ("artist_name", artist.clone())];
            if let Some(a) = q.album.as_ref().filter(|a| !a.trim().is_empty()) {
                params.push(("album_name", a.clone()));
            }
            params.push(("duration", ((d + 500) / 1000).to_string()));
            if let Some(r) = self.fetch(self.url("/api/get", &params)).await?.as_ref().and_then(LrclibRecord::from_value)
                && passes_guard(q, &r, false) {
                    match to_result(&r) {
                        res @ LyricsResult::Synced(_) => return Ok(LookupResult::complete(res)),
                        res @ LyricsResult::PlainOnly(_) => plain_fallback = Some(res),
                        _ => {}
                    }
                    instrumental_seen |= r.instrumental;
                }
        }

        let passing = match self.search(q, &title, &artist).await {
            Ok(passing) => passing,
            Err(error) => {
                let result = if let Some(p) = plain_fallback {
                    p
                } else if instrumental_seen {
                    LyricsResult::Instrumental
                } else {
                    return Err(error);
                };
                tracing::warn!(%error, "LRCLIB search failed; keeping exact match without caching");
                return Ok(LookupResult { result, cacheable: false });
            }
        };
        if let Some(best) = passing.first() {
            let res = to_result(best);
            if matches!(res, LyricsResult::Synced(_)) {
                return Ok(LookupResult::complete(res));
            }
            if let Some(p) = plain_fallback {
                return Ok(LookupResult::complete(p));
            }
            if has_lyrics(&res) {
                return Ok(LookupResult::complete(res));
            }
        }
        if let Some(p) = plain_fallback {
            return Ok(LookupResult::complete(p));
        }
        instrumental_seen |= passing.iter().any(|r| r.instrumental);
        if !instrumental_seen && let Some(primary) = primary_artist(&artist) {
            let passing = self.search(q, &title, &primary).await?;
            if let Some(best) = passing.first() {
                let res = to_result(best);
                if has_lyrics(&res) { return Ok(LookupResult::complete(res)); }
            }
            instrumental_seen |= passing.iter().any(|r| r.instrumental);
        }
        Ok(LookupResult::complete(if instrumental_seen { LyricsResult::Instrumental } else { LyricsResult::NotFound }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test] async fn oversized_response_is_rejected() {
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};
        let server = MockServer::start().await;
        Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)
            .set_body_string("x".repeat(8 * crate::lrc::MAX_INPUT_BYTES + 1))).mount(&server).await;
        let client = LrclibClient::new(Url::parse(&server.uri()).unwrap());
        assert!(matches!(client.fetch(Url::parse(&server.uri()).unwrap()).await,
            Err(LyricsError::Network(e)) if e == "LRCLIB response too large"));
    }
    use crate::lyrics::matching::tests::trk;
    use serde_json::json;
    use wiremock::matchers::{header_regex, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn primary_artist_only_splits_known_separators() {
        for artist in ["A, B", "A & B", "A; B", "A x B", "A feat. B", " A Feat. B"] {
            assert_eq!(primary_artist(artist).as_deref(), Some("A"));
        }
        assert_eq!(primary_artist("AC/DC"), None);
        assert_eq!(primary_artist("Artist"), None);
        assert_eq!(primary_artist(", B"), None);
    }

    #[tokio::test]
    async fn primary_search_runs_only_after_full_name_misses_and_keeps_guard() {
        for (record_artist, expected) in [("Artist", true), ("Unrelated", false)] {
            let s = MockServer::start().await;
            Mock::given(method("GET")).and(path("/api/get")).and(query_param("artist_name", "Artist, Guest"))
                .respond_with(ResponseTemplate::new(404)).expect(1).mount(&s).await;
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Artist, Guest"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([]))).expect(1).mount(&s).await;
            let mut record = body("Song", 200.0, Some("[00:01.00]hi"), false);
            record["artistName"] = json!(record_artist);
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Artist"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([record]))).expect(1).mount(&s).await;
            let result = client(&s).await.lookup(&trk("Song", "Artist, Guest", Some(200_000))).await.unwrap().result;
            assert_eq!(matches!(result, LyricsResult::Synced(_)), expected);
            if !expected { assert_eq!(result, LyricsResult::NotFound); }
        }
    }

    #[tokio::test]
    async fn full_artist_hits_do_not_run_primary_search() {
        for get_hit in [true, false] {
            let s = MockServer::start().await;
            let mut record = body("Song", 200.0, Some("[00:01.00]hi"), false);
            record["artistName"] = json!("Simon & Garfunkel");
            let response = if get_hit { ResponseTemplate::new(200).set_body_json(&record) } else { ResponseTemplate::new(404) };
            Mock::given(method("GET")).and(path("/api/get")).respond_with(response).expect(1).mount(&s).await;
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Simon & Garfunkel"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!([record])))
                .expect(if get_hit { 0 } else { 1 }).mount(&s).await;
            Mock::given(method("GET")).and(path("/api/search")).and(query_param("artist_name", "Simon"))
                .respond_with(ResponseTemplate::new(500)).expect(0).mount(&s).await;
            assert!(matches!(client(&s).await.lookup(&trk("Song", "Simon & Garfunkel", Some(200_000))).await.unwrap().result, LyricsResult::Synced(_)));
        }
    }

    #[tokio::test]
    async fn single_artist_miss_searches_once() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(404)).expect(1).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([]))).expect(1).mount(&s).await;
        assert_eq!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::NotFound);
    }

    fn body(title: &str, dur: f64, synced: Option<&str>, instrumental: bool) -> serde_json::Value {
        json!({"id": 7, "trackName": title, "artistName": "Artist", "albumName": "Album", "duration": dur,
               "instrumental": instrumental, "plainLyrics": synced.map(|_| "plain"), "syncedLyrics": synced})
    }
    async fn client(s: &MockServer) -> LrclibClient { LrclibClient::new(Url::parse(&s.uri()).unwrap()) }
    fn song() -> Track { trk("Song", "Artist", Some(200_000)) }

    #[tokio::test]
    async fn search_keeps_valid_records_beside_null_duration() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(404)).expect(1).mount(&s).await;
        let mut odd = body("Song", 200.0, Some("[00:01.00]wrong"), false);
        odd["duration"] = json!(null);
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                odd, body("Song", 200.0, Some("[00:01.00]right"), false)
            ]))).expect(1).mount(&s).await;
        let result = client(&s).await.lookup(&song()).await.unwrap().result;
        assert!(matches!(result, LyricsResult::Synced(ref lines) if lines[0].text == "right"));
    }

    #[tokio::test]
    async fn malformed_records_are_not_found() {
        let s = MockServer::start().await;
        let mut odd = body("Song", 200.0, Some("[00:01.00]wrong"), false);
        odd["artistName"] = json!(null);
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&odd)).expect(1).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([odd]))).expect(1).mount(&s).await;
        assert_eq!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::NotFound);
    }

    #[tokio::test]
    async fn invalid_bodies_and_search_server_errors_remain_network_errors() {
        for response in [
            ResponseTemplate::new(200).set_body_string("not json"),
            ResponseTemplate::new(200).set_body_json(json!({})),
            ResponseTemplate::new(503),
        ] {
            let s = MockServer::start().await;
            Mock::given(method("GET")).and(path("/api/get"))
                .respond_with(ResponseTemplate::new(404)).expect(1).mount(&s).await;
            Mock::given(method("GET")).and(path("/api/search"))
                .respond_with(response).expect(1).mount(&s).await;
            assert!(matches!(client(&s).await.lookup(&song()).await, Err(LyricsError::Network(_))));
        }
    }

    #[tokio::test]
    async fn get_hit_returns_synced() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body("Song", 200.0, Some("[00:01.00]hi"), false))).mount(&s).await;
        let r = client(&s).await.lookup(&song()).await.unwrap().result;
        assert!(matches!(r, LyricsResult::Synced(ref l) if !l.is_empty()));
    }

    #[tokio::test]
    async fn wrong_get_names_fall_through_to_search() {
        for search_hit in [false, true] {
            let s = MockServer::start().await;
            Mock::given(method("GET")).and(path("/api/get"))
                .respond_with(ResponseTemplate::new(200).set_body_json(body("Other", 200.0, Some("[00:01.00]wrong"), false)))
                .expect(1).mount(&s).await;
            let found = if search_hit { json!([body("Song", 200.0, Some("[00:01.00]right"), false)]) } else { json!([]) };
            Mock::given(method("GET")).and(path("/api/search"))
                .respond_with(ResponseTemplate::new(200).set_body_json(found)).expect(1).mount(&s).await;
            let result = client(&s).await.lookup(&song()).await.unwrap().result;
            if search_hit {
                assert!(matches!(result, LyricsResult::Synced(ref lines) if lines[0].text == "right"));
            } else {
                assert_eq!(result, LyricsResult::NotFound);
            }
        }
    }

    #[tokio::test]
    async fn get_404_then_search_hit() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(404)).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([body("Song", 201.0, Some("[00:01.00]hi"), false)]))).mount(&s).await;
        assert!(matches!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::Synced(_)));
    }

    #[tokio::test]
    async fn instrumental_from_get_falls_through_to_search() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body("Song", 200.0, None, true))).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([body("Song", 200.0, Some("[00:01.00]hi"), false)]))).mount(&s).await;
        assert!(matches!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::Synced(_)));
    }

    fn plain_body(title: &str, dur: f64) -> serde_json::Value {
        json!({"id": 8, "trackName": title, "artistName": "Artist", "albumName": "Album", "duration": dur,
               "instrumental": false, "plainLyrics": "plain words", "syncedLyrics": null})
    }

    #[tokio::test]
    async fn exact_fallback_survives_search_failure() {
        for instrumental in [false, true] {
            for response in [ResponseTemplate::new(503), ResponseTemplate::new(200).set_body_string("not json")] {
                let s = MockServer::start().await;
                let record = if instrumental { body("Song", 200.0, None, true) } else { plain_body("Song", 200.0) };
                Mock::given(method("GET")).and(path("/api/get"))
                    .respond_with(ResponseTemplate::new(200).set_body_json(record)).expect(1).mount(&s).await;
                Mock::given(method("GET")).and(path("/api/search"))
                    .respond_with(response).expect(1).mount(&s).await;
                let expected = if instrumental { LyricsResult::Instrumental } else { LyricsResult::PlainOnly("plain words".into()) };
                let result = client(&s).await.lookup(&song()).await.unwrap();
                assert_eq!(result.result, expected);
                assert!(!result.cacheable);
            }
        }
    }

    #[tokio::test]
    async fn search_failure_without_guarded_exact_answer_is_network_error() {
        for response in [ResponseTemplate::new(503), ResponseTemplate::new(200).set_body_string("not json")] {
            for (record, duration) in [
                (None, Some(200_000)),
                (Some(plain_body("Other", 200.0)), Some(200_000)),
                (Some(body("Other", 200.0, None, true)), Some(200_000)),
                (Some(plain_body("Song", 200.0)), None),
            ] {
                let s = MockServer::start().await;
                let get_response = match record {
                    Some(record) => ResponseTemplate::new(200).set_body_json(record),
                    None => ResponseTemplate::new(404),
                };
                Mock::given(method("GET")).and(path("/api/get"))
                    .respond_with(get_response).expect(if duration.is_some() { 1 } else { 0 }).mount(&s).await;
                Mock::given(method("GET")).and(path("/api/search"))
                    .respond_with(response.clone()).expect(1).mount(&s).await;
                assert!(matches!(client(&s).await.lookup(&trk("Song", "Artist", duration)).await, Err(LyricsError::Network(_))));
            }
        }
    }

    #[tokio::test]
    async fn plain_only_get_still_searches_for_synced() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(plain_body("Song", 200.0))).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([plain_body("Song", 200.0), body("Song", 201.0, Some("[00:01.00]hi"), false)])))
            .expect(1).mount(&s).await;
        assert!(matches!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::Synced(_)));
    }

    #[tokio::test]
    async fn plain_only_get_kept_when_search_has_no_synced() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(plain_body("Song", 200.0))).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([]))).mount(&s).await;
        assert_eq!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::PlainOnly("plain words".into()));
    }

    #[tokio::test]
    async fn instrumental_kept_when_nothing_better() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body("Song", 200.0, None, true))).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([]))).mount(&s).await;
        assert_eq!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::Instrumental);
    }

    #[tokio::test]
    async fn wrong_duration_everywhere_is_not_found() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body("Song", 230.0, Some("[00:01.00]hi"), false))).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([body("Song", 230.0, Some("[00:01.00]hi"), false)]))).mount(&s).await;
        assert_eq!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::NotFound);
    }

    #[tokio::test]
    async fn server_error_is_not_not_found() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(503)).mount(&s).await;
        assert!(matches!(client(&s).await.lookup(&song()).await, Err(LyricsError::Network(_))));
    }

    #[tokio::test]
    async fn sends_user_agent_and_seconds() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).and(query_param("duration", "200"))
            .and(query_param("track_name", "Song")).and(header_regex("user-agent", "^OpenMusix/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body("Song", 200.0, Some("[00:01.00]hi"), false)))
            .expect(1).mount(&s).await;
        assert!(matches!(client(&s).await.lookup(&song()).await.unwrap().result, LyricsResult::Synced(_)));
    }

    #[tokio::test]
    async fn unknown_duration_skips_get() {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/api/get")).respond_with(ResponseTemplate::new(500)).expect(0).mount(&s).await;
        Mock::given(method("GET")).and(path("/api/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([body("Song", 200.0, Some("[00:01.00]hi"), false)]))).mount(&s).await;
        let q = trk("Artist - Song (Official Video)", "ArtistVEVO", None);
        assert!(matches!(client(&s).await.lookup(&q).await.unwrap().result, LyricsResult::Synced(_)));
    }
}
