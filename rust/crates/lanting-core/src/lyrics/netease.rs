use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use super::{LyricsProvider, SyncedLyrics, TrackQuery, closest, parse_lrc};
use crate::http::{HttpError, HttpGet, encode, get_json};

/// Lirik dari NetEase Cloud Music, dipakai bila LRCLIB tidak menemukan apa-apa.
pub struct NetEaseClient<H> {
    http: H,
}

const HEADERS: &[(&str, &str)] = &[("Referer", "https://music.163.com/")];

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct NetEaseSong {
    pub id: i64,
    pub name: Option<String>,
    /// Milidetik.
    #[serde(default)]
    pub duration: i64,
}

#[derive(Deserialize)]
struct SearchResponse {
    result: Option<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    songs: Option<Vec<NetEaseSong>>,
}

#[derive(Deserialize)]
struct LyricResponse {
    lrc: Option<LyricText>,
}

#[derive(Deserialize)]
struct LyricText {
    lyric: Option<String>,
}

// Baris kredit seperti "作词 : Nama" atau "作曲：Nama" di awal lirik NetEase.
static CREDIT_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{Han}\s/]+[:：]").unwrap());

impl<H: HttpGet> NetEaseClient<H> {
    pub fn new(http: H) -> Self {
        Self { http }
    }
}

impl<H: HttpGet> LyricsProvider for NetEaseClient<H> {
    fn find(&self, query: &TrackQuery) -> Result<Option<SyncedLyrics>, HttpError> {
        let url = format!(
            "https://music.163.com/api/search/get?s={}&type=1&limit=10",
            encode(&query.search_text())
        );
        let search: SearchResponse = get_json(&self.http, &url, HEADERS)?;
        let songs = search.result.and_then(|r| r.songs).unwrap_or_default();
        let Some(song) = pick(&songs, query) else {
            return Ok(None);
        };

        let url = format!("https://music.163.com/api/song/lyric?id={}&lv=1", song.id);
        let response: LyricResponse = get_json(&self.http, &url, HEADERS)?;
        let Some(lyrics) = response
            .lrc
            .and_then(|l| l.lyric)
            .as_deref()
            .and_then(parse_lrc)
        else {
            return Ok(None);
        };

        let lines: Vec<_> = lyrics
            .lines()
            .iter()
            .filter(|l| !is_credit(&l.text))
            .cloned()
            .collect();
        Ok((!lines.is_empty()).then(|| SyncedLyrics::new(lines)))
    }
}

pub(crate) fn pick<'a>(songs: &'a [NetEaseSong], query: &TrackQuery) -> Option<&'a NetEaseSong> {
    closest(
        songs,
        query,
        |s| {
            s.name
                .as_deref()
                .is_some_and(|name| same_title(name, &query.title))
        },
        |s| s.duration as f64 / 1000.0,
    )
}

fn same_title(name: &str, title: &str) -> bool {
    let (name, title) = (name.trim().to_lowercase(), title.to_lowercase());
    !name.is_empty() && (name.contains(&title) || title.contains(&name))
}

pub(crate) fn is_credit(text: &str) -> bool {
    CREDIT_LINE.is_match(text)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn song(id: i64, name: &str, duration: i64) -> NetEaseSong {
        NetEaseSong {
            id,
            name: Some(name.to_owned()),
            duration,
        }
    }

    fn query(seconds: Option<f64>) -> TrackQuery {
        TrackQuery::new(
            "happier",
            "Olivia Rodrigo",
            "",
            seconds.map(Duration::from_secs_f64),
        )
        .unwrap()
    }

    #[test]
    fn song_with_the_closest_duration_wins() {
        let songs = [
            song(1, "happier (live)", 219_000),
            song(2, "happier", 179_000),
            song(3, "happier", 175_933),
        ];

        assert_eq!(pick(&songs, &query(Some(176.0))).map(|s| s.id), Some(3));
        assert_eq!(pick(&songs, &query(Some(300.0))).map(|s| s.id), None);
        assert_eq!(pick(&songs, &query(None)).map(|s| s.id), Some(1));
    }

    #[test]
    fn song_with_another_title_is_rejected() {
        let songs = [song(1, "再见青春", 238_400)];
        let other = TrackQuery::new(
            "Bunga Pagi",
            "Tokoh Fiksi",
            "",
            Some(Duration::from_secs_f64(238.4)),
        )
        .unwrap();

        assert!(pick(&songs, &other).is_none());
    }

    #[test]
    fn credit_lines_are_recognized() {
        assert!(is_credit("作词 : Olivia Rodrigo"));
        assert!(is_credit("作曲：Dan Nigro"));
        assert!(!is_credit("We broke up a month ago"));
        assert!(!is_credit("Chorus: you're happier"));
    }
}
