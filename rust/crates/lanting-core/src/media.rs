//! Lagu yang sedang diputar dan lirik yang sedang dinyanyikan.
//!
//! Seperti [`crate::island`], tidak ada timer di sini: [`MediaTracker::next_deadline`] memberi tahu kapan
//! [`MediaTracker::tick`] perlu dipanggil (mulai mencari lirik, atau baris lirik berganti).

use std::time::{Duration, Instant};

use crate::lyrics::{SyncedLyrics, TrackQuery};

/// Lagu menurut Windows (SMTC).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NowPlaying {
    /// Id aplikasi pemutar dari Windows, misalnya "Spotify.exe" atau "MSEdge".
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
}

impl NowPlaying {
    fn same_track(&self, other: &Self) -> bool {
        self.app_id == other.app_id && self.title == other.title && self.artist == other.artist
    }
}

/// Posisi lagu yang dilaporkan pemutar. `duration` nol berarti pemutar tidak memberi posisi (Firefox/Zen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaTimeline {
    pub position: Duration,
    pub duration: Duration,
    /// Kapan posisi itu berlaku; saat diputar, posisi sekarang = position + (sekarang - updated_at).
    pub updated_at: Instant,
}

/// Posisi lagu dihitung tanpa polling: titik acuan terakhir ditambah waktu yang lewat selama lagu diputar.
#[derive(Debug, Clone, Copy)]
pub struct PlaybackClock {
    base: Duration,
    base_at: Instant,
    playing: bool,
}

impl PlaybackClock {
    pub fn new(now: Instant) -> Self {
        Self {
            base: Duration::ZERO,
            base_at: now,
            playing: false,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn position(&self, now: Instant) -> Duration {
        if self.playing {
            self.base + now.saturating_duration_since(self.base_at)
        } else {
            self.base
        }
    }

    /// Mulai dari posisi tertentu, misalnya 0 saat lagu baru terlihat dimulai.
    pub fn reset(&mut self, position: Duration, playing: bool, now: Instant) {
        *self = Self {
            base: position,
            base_at: now,
            playing,
        };
    }

    /// Posisi yang dilaporkan pemutar pada waktu `updated_at` (bisa sedikit di masa lalu).
    pub fn sync(&mut self, position: Duration, updated_at: Instant, now: Instant) {
        let elapsed = if self.playing {
            now.saturating_duration_since(updated_at)
        } else {
            Duration::ZERO
        };
        self.base = position + elapsed;
        self.base_at = now;
    }

    pub fn set_playing(&mut self, playing: bool, now: Instant) {
        if playing != self.playing {
            self.base = self.position(now);
            self.base_at = now;
            self.playing = playing;
        }
    }
}

/// Keadaan pencarian lirik lagu yang sedang diputar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricsStatus {
    #[default]
    Off,
    Searching,
    Found,
    NotFound,
    Failed,
}

/// Yang ditampilkan island untuk lagu ini.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaView {
    pub song: NowPlaying,
    /// Baris yang sedang dinyanyikan, sebelum, dan sesudahnya (kosong bila tidak ada).
    pub lyric: Option<String>,
    pub previous_lyric: Option<String>,
    pub next_lyric: Option<String>,
    /// Lirik ditemukan dan posisi lagu diketahui, jadi `lyric` akan terisi.
    pub has_lyrics: bool,
    pub lyrics_status: LyricsStatus,
    /// Posisi dan panjang lagu untuk bar progres; `None` bila pemutar tidak memberinya.
    pub progress: Option<(Duration, Duration)>,
}

/// Ditampilkan untuk baris kosong di LRC (bagian instrumental).
pub const INSTRUMENTAL_LYRIC: &str = "♪";

/// Jeda sebelum mencari lirik lagu baru: memberi waktu pemutar melaporkan durasi (untuk memilih versi lagu
/// yang cocok), dan lagu yang langsung di-skip tidak ikut dicari.
pub const LYRICS_SEARCH_DELAY: Duration = Duration::from_millis(400);

/// Mengikuti lagu yang sedang diputar dan liriknya.
#[derive(Debug)]
pub struct MediaTracker {
    song: Option<NowPlaying>,
    clock: PlaybackClock,
    position_known: bool,
    duration: Option<Duration>,
    lyrics: Option<SyncedLyrics>,
    status: LyricsStatus,
    lyrics_enabled: bool,
    search_at: Option<Instant>,
    /// Naik setiap lagu berganti, supaya hasil pencarian untuk lagu lama bisa dikenali dan dibuang.
    generation: u64,
}

impl MediaTracker {
    pub fn new(now: Instant) -> Self {
        Self {
            song: None,
            clock: PlaybackClock::new(now),
            position_known: false,
            duration: None,
            lyrics: None,
            status: LyricsStatus::Off,
            lyrics_enabled: true,
            search_at: None,
            generation: 0,
        }
    }

    /// Pemutar melapor lagu baru, status putar berubah, atau tidak ada pemutar (`None`).
    /// Mengembalikan `true` bila tampilan perlu diperbarui.
    pub fn on_changed(&mut self, song: Option<NowPlaying>, now: Instant) -> bool {
        // Saat ganti lagu, pemutar sering mengirim judul kosong sesaat sebelum judul baru. Abaikan supaya island
        // tidak berkedip; tapi pemutar lain tanpa judul berarti memang tidak ada yang tampil.
        let song = match song {
            Some(s) if s.title.trim().is_empty() => {
                if self.song.as_ref().is_some_and(|old| old.app_id == s.app_id) {
                    return false;
                }
                None
            }
            other => other,
        };
        if song == self.song {
            return false;
        }

        let previous = self.song.replace(song.clone().unwrap_or_default());
        match &song {
            None => {
                self.song = None;
                self.forget_track();
            }
            Some(next) if previous.as_ref().is_none_or(|p| !p.same_track(next)) => {
                self.forget_track();
                // Lagu berganti saat kita mengamati: anggap mulai dari 0 sampai pemutar memberi posisi sebenarnya.
                // Saat Lanting baru dinyalakan di tengah lagu, posisinya belum diketahui.
                self.position_known = previous.is_some();
                self.clock.reset(Duration::ZERO, next.is_playing, now);
                self.start_search(now);
            }
            Some(next) => self.clock.set_playing(next.is_playing, now),
        }
        true
    }

    /// Pemutar melapor posisi lagu (ganti lagu, seek, kadang berkala).
    pub fn on_timeline(&mut self, timeline: MediaTimeline, now: Instant) -> bool {
        if self.song.is_none() || timeline.duration.is_zero() {
            return false;
        }
        self.clock.sync(timeline.position, timeline.updated_at, now);
        self.position_known = true;
        self.duration = Some(timeline.duration);
        true
    }

    /// Nyalakan atau matikan lirik (dari Pengaturan).
    pub fn set_lyrics_enabled(&mut self, enabled: bool, now: Instant) -> bool {
        if enabled == self.lyrics_enabled {
            return false;
        }
        self.lyrics_enabled = enabled;
        if self.song.is_some() {
            if enabled {
                self.start_search(now);
            } else {
                self.generation += 1;
                self.search_at = None;
                self.lyrics = None;
                self.status = LyricsStatus::Off;
            }
        }
        true
    }

    /// Kapan [`Self::tick`] perlu dipanggil: saat pencarian lirik dimulai atau baris berikutnya dinyanyikan.
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let next_line = self.next_line_in(now).map(|wait| now + wait);
        match (self.search_at, next_line) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Bila sudah waktunya mencari lirik, mengembalikan pertanyaan pencarian dan nomor generasinya.
    /// Aplikasi mencari di thread lain lalu memanggil [`Self::lyrics_found`] dengan nomor yang sama.
    pub fn tick(&mut self, now: Instant) -> Option<(TrackQuery, u64)> {
        if self.search_at.is_none_or(|at| now < at) {
            return None;
        }
        self.search_at = None;
        let song = self.song.as_ref()?;
        match TrackQuery::new(&song.title, &song.artist, &song.album, self.duration) {
            Some(query) => Some((query, self.generation)),
            None => {
                self.status = LyricsStatus::NotFound;
                None
            }
        }
    }

    /// Hasil pencarian lirik. `Err(())` berarti pencarian gagal (misalnya tidak ada internet).
    /// Hasil untuk lagu yang sudah lewat diabaikan.
    pub fn lyrics_found(
        &mut self,
        generation: u64,
        result: Result<Option<SyncedLyrics>, ()>,
    ) -> bool {
        if generation != self.generation || self.song.is_none() || !self.lyrics_enabled {
            return false;
        }
        (self.lyrics, self.status) = match result {
            Ok(Some(lyrics)) => (Some(lyrics), LyricsStatus::Found),
            Ok(None) => (None, LyricsStatus::NotFound),
            Err(()) => (None, LyricsStatus::Failed),
        };
        true
    }

    /// Posisi lagu sekarang, untuk bar progres yang bergerak sendiri di UI.
    pub fn position(&self, now: Instant) -> Duration {
        self.clock.position(now)
    }

    pub fn view(&self, now: Instant) -> Option<MediaView> {
        let song = self.song.clone()?;
        let mut view = MediaView {
            song,
            lyric: None,
            previous_lyric: None,
            next_lyric: None,
            has_lyrics: false,
            lyrics_status: self.status,
            progress: self.duration.map(|d| (self.clock.position(now).min(d), d)),
        };
        if let (Some(lyrics), true) = (&self.lyrics, self.position_known) {
            let line = |i: Option<usize>| {
                let text = &lyrics.lines().get(i?)?.text;
                Some(if text.trim().is_empty() {
                    INSTRUMENTAL_LYRIC.to_owned()
                } else {
                    text.clone()
                })
            };
            let index = lyrics.index_at(self.clock.position(now));
            view.has_lyrics = true;
            view.lyric = line(index);
            view.previous_lyric = line(index.and_then(|i| i.checked_sub(1)));
            view.next_lyric = line(Some(index.map_or(0, |i| i + 1)));
        }
        Some(view)
    }

    /// Berapa lama lagi baris lirik berikutnya dimulai; `None` saat dijeda atau di baris terakhir.
    fn next_line_in(&self, now: Instant) -> Option<Duration> {
        let lyrics = self
            .lyrics
            .as_ref()
            .filter(|_| self.position_known && self.clock.is_playing())?;
        let position = self.clock.position(now);
        let next = lyrics.index_at(position).map_or(0, |i| i + 1);
        Some(lyrics.lines().get(next)?.time.saturating_sub(position))
    }

    fn start_search(&mut self, now: Instant) {
        self.generation += 1;
        if self.lyrics_enabled {
            self.search_at = Some(now + LYRICS_SEARCH_DELAY);
            self.status = LyricsStatus::Searching;
        } else {
            self.search_at = None;
            self.status = LyricsStatus::Off;
        }
    }

    fn forget_track(&mut self) {
        self.generation += 1;
        self.search_at = None;
        self.duration = None;
        self.lyrics = None;
        self.position_known = false;
        self.status = LyricsStatus::Off;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::parse_lrc;

    const S: Duration = Duration::from_secs(1);

    fn song(title: &str, playing: bool) -> NowPlaying {
        NowPlaying {
            app_id: "Spotify.exe".into(),
            title: title.into(),
            artist: "Olivia Rodrigo".into(),
            is_playing: playing,
            ..Default::default()
        }
    }

    fn lyrics() -> SyncedLyrics {
        parse_lrc("[00:01.00]satu\n[00:03.00]\n[00:05.00]tiga").unwrap()
    }

    /// Lagu baru yang terlihat dimulai (bukan saat Lanting baru menyala), lirik sudah ditemukan.
    fn playing_with_lyrics() -> (MediaTracker, Instant) {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("lagu lama", true)), t);
        media.on_changed(Some(song("happier", true)), t);
        let (_, generation) = media.tick(t + LYRICS_SEARCH_DELAY).unwrap();
        media.lyrics_found(generation, Ok(Some(lyrics())));
        (media, t)
    }

    #[test]
    fn clock_runs_only_while_playing() {
        let t = Instant::now();
        let mut clock = PlaybackClock::new(t);
        clock.reset(10 * S, true, t);
        assert_eq!(clock.position(t + 5 * S), 15 * S);

        clock.set_playing(false, t + 5 * S);
        assert_eq!(clock.position(t + 35 * S), 15 * S);

        clock.set_playing(true, t + 35 * S);
        assert_eq!(clock.position(t + 36 * S), 16 * S);
    }

    #[test]
    fn clock_sync_accounts_for_report_age_while_playing() {
        let t = Instant::now();
        let mut clock = PlaybackClock::new(t);
        clock.reset(Duration::ZERO, true, t);

        clock.sync(60 * S, t, t + 2 * S);

        assert_eq!(clock.position(t + 2 * S), 62 * S);
    }

    #[test]
    fn lyrics_are_searched_after_a_short_delay() {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("happier", true)), t);

        assert_eq!(
            media.view(t).unwrap().lyrics_status,
            LyricsStatus::Searching
        );
        assert_eq!(media.next_deadline(t), Some(t + LYRICS_SEARCH_DELAY));
        assert!(media.tick(t + Duration::from_millis(399)).is_none());
        let (query, _) = media.tick(t + LYRICS_SEARCH_DELAY).unwrap();
        assert_eq!(query.title, "happier");
    }

    #[test]
    fn lines_follow_the_song_and_wake_up_exactly_at_the_next_line() {
        let (media, t) = playing_with_lyrics();

        let at = |s: f64| media.view(t + Duration::from_secs_f64(s)).unwrap();
        assert_eq!(at(0.5).lyric, None);
        assert_eq!(at(0.5).next_lyric.as_deref(), Some("satu"));
        assert_eq!(at(1.0).lyric.as_deref(), Some("satu"));
        assert_eq!(at(3.5).lyric.as_deref(), Some(INSTRUMENTAL_LYRIC));
        assert_eq!(at(3.5).previous_lyric.as_deref(), Some("satu"));
        assert_eq!(at(3.5).next_lyric.as_deref(), Some("tiga"));
        assert_eq!(media.next_deadline(t + 2 * S), Some(t + 3 * S));
        assert_eq!(media.next_deadline(t + 6 * S), None);
    }

    #[test]
    fn paused_song_needs_no_wake_up() {
        let (mut media, t) = playing_with_lyrics();

        media.on_changed(Some(song("happier", false)), t + 2 * S);

        assert_eq!(media.next_deadline(t + 10 * S), None);
        assert_eq!(
            media.view(t + 10 * S).unwrap().lyric.as_deref(),
            Some("satu")
        );
    }

    #[test]
    fn song_already_playing_at_startup_shows_lyrics_only_after_the_player_reports_a_position() {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("happier", true)), t);
        let (_, generation) = media.tick(t + LYRICS_SEARCH_DELAY).unwrap();
        media.lyrics_found(generation, Ok(Some(lyrics())));
        assert!(!media.view(t).unwrap().has_lyrics);

        media.on_timeline(
            MediaTimeline {
                position: 4 * S,
                duration: 180 * S,
                updated_at: t,
            },
            t,
        );

        let view = media.view(t + 2 * S).unwrap();
        assert_eq!(view.lyric.as_deref(), Some("tiga"));
        assert_eq!(view.progress, Some((6 * S, 180 * S)));
    }

    #[test]
    fn result_for_a_previous_song_is_ignored() {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("satu", true)), t);
        let (_, old) = media.tick(t + LYRICS_SEARCH_DELAY).unwrap();
        media.on_changed(Some(song("dua", true)), t + S);

        assert!(!media.lyrics_found(old, Ok(Some(lyrics()))));
        assert_eq!(
            media.view(t + S).unwrap().lyrics_status,
            LyricsStatus::Searching
        );
    }

    #[test]
    fn empty_title_while_switching_songs_is_ignored() {
        let (mut media, t) = playing_with_lyrics();

        assert!(!media.on_changed(Some(song("", true)), t));
        assert_eq!(media.view(t).unwrap().song.title, "happier");
    }

    #[test]
    fn stopped_player_hides_the_song() {
        let (mut media, t) = playing_with_lyrics();

        assert!(media.on_changed(None, t));
        assert_eq!(media.view(t), None);
    }

    #[test]
    fn failed_search_is_reported() {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("happier", true)), t);
        let (_, generation) = media.tick(t + LYRICS_SEARCH_DELAY).unwrap();

        media.lyrics_found(generation, Err(()));

        assert_eq!(media.view(t).unwrap().lyrics_status, LyricsStatus::Failed);
    }

    #[test]
    fn turning_lyrics_off_stops_the_search() {
        let t = Instant::now();
        let mut media = MediaTracker::new(t);
        media.on_changed(Some(song("happier", true)), t);

        media.set_lyrics_enabled(false, t);

        assert!(media.tick(t + S).is_none());
        assert_eq!(media.view(t).unwrap().lyrics_status, LyricsStatus::Off);
    }
}
