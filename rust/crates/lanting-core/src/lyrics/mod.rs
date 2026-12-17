//! Lirik bertanda waktu (format LRC) dan pencariannya di internet.

mod fallback;
mod lrc;
mod lrclib;
mod netease;
mod synced;
mod track_query;

pub use fallback::FallbackLyricsProvider;
pub use lrc::parse_lrc;
pub use lrclib::LrcLibClient;
pub use netease::NetEaseClient;
pub use synced::{LyricLine, SyncedLyrics};
pub use track_query::TrackQuery;

use crate::http::HttpError;

/// Mencari lirik bertanda waktu untuk sebuah lagu.
pub trait LyricsProvider: Send + Sync {
    /// `Ok(None)` bila liriknya tidak ada (atau lagunya instrumental).
    fn find(&self, query: &TrackQuery) -> Result<Option<SyncedLyrics>, HttpError>;
}

/// Selisih durasi terbesar yang masih dianggap lagu yang sama. Durasi dibulatkan ke detik
/// dan versi lagu bisa beda sedikit; di luar ini biasanya versi live atau remix.
const DURATION_TOLERANCE_SECS: f64 = 4.0;

/// Dari kandidat yang lolos `keep`, pilih yang durasinya paling dekat dengan lagu (bila durasinya diketahui),
/// atau kandidat pertama (bila tidak).
fn closest<'a, T>(
    candidates: &'a [T],
    query: &TrackQuery,
    keep: impl Fn(&T) -> bool,
    seconds: impl Fn(&T) -> f64,
) -> Option<&'a T> {
    let mut kept = candidates.iter().filter(|c| keep(c));
    let Some(duration) = query.duration.filter(|d| !d.is_zero()) else {
        return kept.next();
    };
    let target = duration.as_secs_f64();
    kept.map(|c| (c, (seconds(c) - target).abs()))
        .filter(|(_, gap)| *gap <= DURATION_TOLERANCE_SECS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| c)
}
