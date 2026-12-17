use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use super::{LyricsProvider, SyncedLyrics, TrackQuery};
use crate::http::HttpError;

const CACHE_SIZE: usize = 50;

/// Mencoba sumber lirik satu per satu (LRCLIB lalu NetEase) dan mengingat 50 hasil terakhir.
pub struct FallbackLyricsProvider {
    providers: Vec<Box<dyn LyricsProvider>>,
    cache: Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    results: HashMap<TrackQuery, Option<SyncedLyrics>>,
    order: VecDeque<TrackQuery>,
}

impl FallbackLyricsProvider {
    pub fn new(providers: Vec<Box<dyn LyricsProvider>>) -> Self {
        Self {
            providers,
            cache: Mutex::default(),
        }
    }

    fn remember(&self, query: &TrackQuery, lyrics: Option<SyncedLyrics>) {
        let mut cache = self.cache.lock().unwrap();
        if cache.results.contains_key(query) {
            return;
        }
        cache.results.insert(query.clone(), lyrics);
        cache.order.push_back(query.clone());
        if cache.order.len() > CACHE_SIZE
            && let Some(oldest) = cache.order.pop_front()
        {
            cache.results.remove(&oldest);
        }
    }
}

impl LyricsProvider for FallbackLyricsProvider {
    /// "Tidak ada lirik" dari satu sumber lebih penting daripada error dari sumber lain;
    /// error hanya diteruskan bila semua sumber gagal.
    fn find(&self, query: &TrackQuery) -> Result<Option<SyncedLyrics>, HttpError> {
        if let Some(cached) = self.cache.lock().unwrap().results.get(query) {
            return Ok(cached.clone());
        }

        let mut last_error = None;
        let mut failures = 0;
        for provider in &self.providers {
            match provider.find(query) {
                Ok(Some(lyrics)) => {
                    self.remember(query, Some(lyrics.clone()));
                    return Ok(Some(lyrics));
                }
                Ok(None) => {}
                Err(error) => {
                    failures += 1;
                    last_error = Some(error);
                }
            }
        }

        if failures == self.providers.len()
            && let Some(error) = last_error
        {
            return Err(error);
        }
        // Hasil "tidak ada" hanya diingat bila semua sumber benar-benar menjawab; kalau ada yang error, coba lagi nanti.
        if failures == 0 {
            self.remember(query, None);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::lyrics::parse_lrc;

    /// Sumber palsu yang selalu memberi jawaban yang sama dan menghitung berapa kali ditanya.
    struct Source {
        answer: Result<Option<SyncedLyrics>, HttpError>,
        calls: Arc<AtomicUsize>,
    }

    impl LyricsProvider for Source {
        fn find(&self, _: &TrackQuery) -> Result<Option<SyncedLyrics>, HttpError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    fn source(
        answer: Result<Option<SyncedLyrics>, HttpError>,
    ) -> (Box<dyn LyricsProvider>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        (
            Box::new(Source {
                answer,
                calls: Arc::clone(&calls),
            }),
            calls,
        )
    }

    fn found(text: &str) -> Result<Option<SyncedLyrics>, HttpError> {
        Ok(parse_lrc(&format!("[00:01.00]{text}")))
    }

    fn offline() -> Result<Option<SyncedLyrics>, HttpError> {
        Err(HttpError::Network("offline".into()))
    }

    fn query() -> TrackQuery {
        TrackQuery::new("happier", "Olivia Rodrigo", "", None).unwrap()
    }

    fn text(result: Result<Option<SyncedLyrics>, HttpError>) -> Option<String> {
        result.unwrap().map(|l| l.lines()[0].text.clone())
    }

    #[test]
    fn next_source_is_used_when_the_first_finds_nothing() {
        let (first, _) = source(Ok(None));
        let (second, _) = source(found("NetEase"));

        let provider = FallbackLyricsProvider::new(vec![first, second]);

        assert_eq!(text(provider.find(&query())).as_deref(), Some("NetEase"));
    }

    #[test]
    fn next_source_is_skipped_when_the_first_finds_lyrics() {
        let (first, _) = source(found("LRCLIB"));
        let (second, second_calls) = source(found("NetEase"));

        let provider = FallbackLyricsProvider::new(vec![first, second]);

        assert_eq!(text(provider.find(&query())).as_deref(), Some("LRCLIB"));
        assert_eq!(second_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn next_source_is_used_when_the_first_fails() {
        let (first, _) = source(offline());
        let (second, _) = source(found("NetEase"));

        let provider = FallbackLyricsProvider::new(vec![first, second]);

        assert_eq!(text(provider.find(&query())).as_deref(), Some("NetEase"));
    }

    #[test]
    fn error_is_passed_on_when_every_source_fails() {
        let (first, _) = source(offline());
        let (second, _) = source(Err(HttpError::Status(503)));

        let provider = FallbackLyricsProvider::new(vec![first, second]);

        assert_eq!(provider.find(&query()), Err(HttpError::Status(503)));
    }

    #[test]
    fn not_found_wins_over_error() {
        let (first, _) = source(offline());
        let (second, _) = source(Ok(None));

        let provider = FallbackLyricsProvider::new(vec![first, second]);

        assert_eq!(provider.find(&query()), Ok(None));
    }

    #[test]
    fn found_lyrics_are_remembered() {
        let (first, calls) = source(found("LRCLIB"));
        let provider = FallbackLyricsProvider::new(vec![first]);

        provider.find(&query()).unwrap();
        provider.find(&query()).unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn not_found_is_remembered_when_every_source_answered() {
        let (first, calls) = source(Ok(None));
        let provider = FallbackLyricsProvider::new(vec![first]);

        provider.find(&query()).unwrap();
        provider.find(&query()).unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn not_found_is_searched_again_when_a_source_failed() {
        let (first, first_calls) = source(offline());
        let (second, _) = source(Ok(None));
        let provider = FallbackLyricsProvider::new(vec![first, second]);

        provider.find(&query()).unwrap();
        provider.find(&query()).unwrap();

        assert_eq!(first_calls.load(Ordering::SeqCst), 2);
    }
}
