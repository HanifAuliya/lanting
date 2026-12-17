use std::time::Duration;

/// Satu baris lirik dan waktu mulainya dihitung dari awal lagu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub time: Duration,
    pub text: String,
}

impl LyricLine {
    pub fn new(time: Duration, text: impl Into<String>) -> Self {
        Self {
            time,
            text: text.into(),
        }
    }
}

/// Lirik bertanda waktu, urut dari awal ke akhir lagu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedLyrics {
    lines: Vec<LyricLine>,
}

impl SyncedLyrics {
    pub fn new(mut lines: Vec<LyricLine>) -> Self {
        // Urutan stabil: baris dengan waktu sama tetap sesuai urutan di file.
        lines.sort_by_key(|l| l.time);
        Self { lines }
    }

    pub fn lines(&self) -> &[LyricLine] {
        &self.lines
    }

    /// Indeks baris yang sedang dinyanyikan pada `position`, atau `None` sebelum baris pertama.
    pub fn index_at(&self, position: Duration) -> Option<usize> {
        // Jumlah baris yang sudah mulai = posisi baris terakhir yang waktunya sudah lewat, plus satu.
        let started = self.lines.partition_point(|l| l.time <= position);
        started.checked_sub(1)
    }
}
