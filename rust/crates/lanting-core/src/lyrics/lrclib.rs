use std::time::Duration;

use serde::Deserialize;

use super::{LyricsProvider, SyncedLyrics, TrackQuery, closest, parse_lrc};
use crate::http::{HttpError, HttpGet, encode, get_json};

/// Lirik dari LRCLIB (<https://lrclib.net>), layanan lirik gratis tanpa API key.
pub struct LrcLibClient<H> {
    http: H,
    retry_delay: Duration,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LrcLibTrack {
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub instrumental: bool,
    pub synced_lyrics: Option<String>,
}

impl<H: HttpGet> LrcLibClient<H> {
    pub fn new(http: H) -> Self {
        // Server LRCLIB kadang sibuk sesaat (503); dicoba sekali lagi setelah jeda ini.
        Self {
            http,
            retry_delay: Duration::from_secs(2),
        }
    }

    fn search(&self, parameters: &str) -> Result<Vec<LrcLibTrack>, HttpError> {
        let url = format!("https://lrclib.net/api/search?{parameters}");
        match get_json(&self.http, &url, &[]) {
            Err(HttpError::Status(code)) if code >= 500 => {
                std::thread::sleep(self.retry_delay);
                get_json(&self.http, &url, &[])
            }
            result => result,
        }
    }
}

impl<H: HttpGet> LyricsProvider for LrcLibClient<H> {
    fn find(&self, query: &TrackQuery) -> Result<Option<SyncedLyrics>, HttpError> {
        let exact = self.search(&format!(
            "track_name={}&artist_name={}",
            encode(&query.title),
            encode(&query.artist)
        ))?;
        if let Some(track) = pick(&exact, query) {
            return Ok(track.synced_lyrics.as_deref().and_then(parse_lrc));
        }

        let loose = self.search(&format!("q={}", encode(&query.search_text())))?;
        Ok(pick(&loose, query)
            .and_then(|t| t.synced_lyrics.as_deref())
            .and_then(parse_lrc))
    }
}

/// Pilih hasil yang punya lirik bertanda waktu, dengan durasi paling dekat bila durasi lagu diketahui.
pub(crate) fn pick<'a>(results: &'a [LrcLibTrack], query: &TrackQuery) -> Option<&'a LrcLibTrack> {
    closest(
        results,
        query,
        |r| {
            !r.instrumental
                && r.synced_lyrics
                    .as_deref()
                    .is_some_and(|l| !l.trim().is_empty())
        },
        |r| r.duration,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::fake::FakeHttp;

    fn track(duration: f64, lyrics: Option<&str>) -> LrcLibTrack {
        LrcLibTrack {
            duration,
            instrumental: false,
            synced_lyrics: lyrics.map(str::to_owned),
        }
    }

    fn query(seconds: Option<u64>) -> TrackQuery {
        TrackQuery::new(
            "happier",
            "Olivia Rodrigo",
            "",
            seconds.map(Duration::from_secs),
        )
        .unwrap()
    }

    #[test]
    fn result_with_the_closest_duration_wins() {
        let results = [
            track(219.0, Some("[00:01.00]live")),
            track(176.0, None),
            track(179.0, Some("[00:01.00]video")),
            track(177.0, Some("[00:01.00]album")),
        ];

        let lyrics = |q| pick(&results, &q).and_then(|t| t.synced_lyrics.clone());
        assert_eq!(lyrics(query(Some(176))).as_deref(), Some("[00:01.00]album"));
        assert_eq!(lyrics(query(Some(300))), None);
        assert_eq!(lyrics(query(None)).as_deref(), Some("[00:01.00]live"));
    }

    #[test]
    fn free_text_search_is_tried_when_the_exact_search_finds_nothing() {
        let http = FakeHttp::default();
        http.reply("track_name=", "[]");
        http.reply(
            "q=",
            r#"[{ "duration": 176, "instrumental": false, "syncedLyrics": "[00:01.00]ketemu" }]"#,
        );

        let lyrics = LrcLibClient::new(&http)
            .find(&query(Some(176)))
            .unwrap()
            .unwrap();

        assert_eq!(lyrics.lines()[0].text, "ketemu");
        assert_eq!(http.count("q=Olivia%20Rodrigo%20happier"), 1);
    }

    #[test]
    fn busy_server_is_tried_once_more() {
        let http = FakeHttp::default();
        http.fail("lrclib", HttpError::Status(503));
        let mut client = LrcLibClient::new(&http);
        client.retry_delay = Duration::ZERO;

        assert_eq!(client.find(&query(None)), Err(HttpError::Status(503)));
        assert_eq!(http.count("lrclib"), 2);
    }
}
