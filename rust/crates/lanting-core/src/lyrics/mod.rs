//! Lirik bertanda waktu (format LRC).

mod lrc;
mod synced;

pub use lrc::parse_lrc;
pub use synced::{LyricLine, SyncedLyrics};
