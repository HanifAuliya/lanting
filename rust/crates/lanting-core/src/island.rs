//! Bentuk island di layar dan kapan ia berubah.
//!
//! [`IslandStateMachine`] tidak punya timer sendiri: setiap kejadian membawa waktu `now`, dan aplikasi bertanya
//! [`IslandStateMachine::next_deadline`] untuk tahu kapan harus memanggil [`IslandStateMachine::tick`] lagi.
//! Dengan begitu tidak ada thread atau polling, dan tes bisa "memajukan waktu" tanpa menunggu.

use std::time::{Duration, Instant};

/// Bentuk island di layar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandState {
    /// Tidak terlihat sama sekali.
    Hidden,
    /// Pil kecil di tengah atas.
    Compact,
    /// Pil masuk ke tepi atas layar, tinggal garis tipis, karena window aktif sedang di-maximize.
    /// Hover di garis itu tetap membuka pil.
    Peek,
    /// Pil besar (dashboard) saat di-hover.
    Expanded,
    /// Pil sedang untuk notifikasi sementara.
    Notification,
}

/// Apa yang sedang ditampilkan island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    /// Konten biasa (lagu, baterai, dan sebagainya).
    Normal,
    /// Notifikasi sementara berprioritas tinggi.
    Notification,
}

/// Pengaturan perilaku island.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandOptions {
    /// Tampilkan pil kecil walau tidak ada konten.
    pub show_when_idle: bool,
    /// Mouse harus diam di atas pil selama ini sebelum pil terbuka, supaya tidak terbuka saat sekadar lewat
    /// (misalnya menuju tab browser di tepi atas layar).
    pub expand_delay: Duration,
    /// Jeda sebelum island mengecil setelah mouse keluar, supaya tidak berkedip.
    pub collapse_delay: Duration,
}

impl Default for IslandOptions {
    fn default() -> Self {
        Self {
            show_when_idle: true,
            expand_delay: Duration::from_millis(250),
            collapse_delay: Duration::from_millis(300),
        }
    }
}

/// Menerjemahkan kejadian (konten berganti, mouse masuk/keluar, layar penuh, window di-maximize)
/// menjadi [`IslandState`]. Setiap method mengembalikan state baru bila state berubah.
#[derive(Debug)]
pub struct IslandStateMachine {
    options: IslandOptions,
    content: Option<ContentKind>,
    pointer_over: bool,
    fullscreen: bool,
    maximized: bool,
    expand_at: Option<Instant>,
    collapse_at: Option<Instant>,
    state: IslandState,
}

impl IslandStateMachine {
    pub fn new(options: IslandOptions) -> Self {
        let mut machine = Self {
            options,
            content: None,
            pointer_over: false,
            fullscreen: false,
            maximized: false,
            expand_at: None,
            collapse_at: None,
            state: IslandState::Hidden,
        };
        machine.state = machine.compute();
        machine
    }

    pub fn state(&self) -> IslandState {
        self.state
    }

    /// Kapan [`Self::tick`] perlu dipanggil lagi, atau `None` bila tidak ada yang ditunggu.
    pub fn next_deadline(&self) -> Option<Instant> {
        match (self.expand_at, self.collapse_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Jalankan jeda yang sudah lewat (buka setelah mouse diam, tutup setelah mouse keluar).
    pub fn tick(&mut self, now: Instant) -> Option<IslandState> {
        if self.expand_at.is_some_and(|at| now >= at) {
            self.expand_at = None;
            self.pointer_over = true;
        }
        if self.collapse_at.is_some_and(|at| now >= at) {
            self.collapse_at = None;
            self.pointer_over = false;
        }
        self.refresh()
    }

    pub fn set_content(&mut self, content: Option<ContentKind>) -> Option<IslandState> {
        self.content = content;
        self.refresh()
    }

    /// Mouse masuk ke pil. Pil baru terbuka setelah mouse diam selama `expand_delay`.
    pub fn pointer_entered(&mut self, now: Instant) -> Option<IslandState> {
        self.collapse_at = None;
        if self.pointer_over || self.expand_at.is_some() {
            return None;
        }
        if self.options.expand_delay.is_zero() {
            self.pointer_over = true;
            return self.refresh();
        }
        self.expand_at = Some(now + self.options.expand_delay);
        None
    }

    /// Mouse keluar dari pil. Bila pil belum sempat terbuka, cukup batalkan; bila sudah, tutup setelah `collapse_delay`.
    pub fn pointer_exited(&mut self, now: Instant) -> Option<IslandState> {
        if self.expand_at.take().is_some() {
            return None;
        }
        if self.pointer_over {
            self.collapse_at = Some(now + self.options.collapse_delay);
        }
        None
    }

    /// Pengaturan berubah (misalnya "tampilkan pil saat tidak ada lagu" dimatikan).
    pub fn set_options(&mut self, options: IslandOptions) -> Option<IslandState> {
        self.options = options;
        self.refresh()
    }

    /// Sembunyikan island saat game, video, atau presentasi layar penuh.
    pub fn set_fullscreen(&mut self, fullscreen: bool) -> Option<IslandState> {
        self.fullscreen = fullscreen;
        self.refresh()
    }

    /// Window aktif di-maximize: pil kecil masuk ke tepi atas ([`IslandState::Peek`]) supaya tidak menutupi isinya.
    pub fn set_maximized(&mut self, maximized: bool) -> Option<IslandState> {
        self.maximized = maximized;
        self.refresh()
    }

    fn refresh(&mut self) -> Option<IslandState> {
        let next = self.compute();
        (next != self.state).then(|| {
            self.state = next;
            next
        })
    }

    fn compute(&self) -> IslandState {
        if self.fullscreen || (self.content.is_none() && !self.options.show_when_idle) {
            IslandState::Hidden
        } else if self.content == Some(ContentKind::Notification) {
            IslandState::Notification
        } else if self.pointer_over {
            IslandState::Expanded
        } else if self.maximized {
            IslandState::Peek
        } else {
            IslandState::Compact
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn machine() -> (IslandStateMachine, Instant) {
        (
            IslandStateMachine::new(IslandOptions::default()),
            Instant::now(),
        )
    }

    #[test]
    fn idle_shows_compact_pill_by_default() {
        assert_eq!(machine().0.state(), IslandState::Compact);
    }

    #[test]
    fn idle_is_hidden_when_idle_pill_disabled() {
        let mut island = IslandStateMachine::new(IslandOptions {
            show_when_idle: false,
            ..Default::default()
        });
        assert_eq!(island.state(), IslandState::Hidden);

        assert_eq!(
            island.set_content(Some(ContentKind::Normal)),
            Some(IslandState::Compact)
        );
    }

    #[test]
    fn resting_on_the_pill_opens_it_after_the_expand_delay() {
        let (mut island, t) = machine();

        island.pointer_entered(t);
        assert_eq!(island.tick(t + 249 * MS), None);
        assert_eq!(island.next_deadline(), Some(t + 250 * MS));
        assert_eq!(island.tick(t + 250 * MS), Some(IslandState::Expanded));
        assert_eq!(island.next_deadline(), None);
    }

    #[test]
    fn passing_over_the_pill_quickly_does_not_open_it() {
        let (mut island, t) = machine();

        island.pointer_entered(t);
        island.pointer_exited(t + 100 * MS);

        assert_eq!(island.tick(t + 1000 * MS), None);
        assert_eq!(island.state(), IslandState::Compact);
        assert_eq!(island.next_deadline(), None);
    }

    #[test]
    fn leaving_collapses_after_the_delay() {
        let (mut island, t) = machine();
        island.pointer_entered(t);
        island.tick(t + 250 * MS);

        island.pointer_exited(t + 1000 * MS);
        assert_eq!(island.tick(t + 1299 * MS), None);
        assert_eq!(island.tick(t + 1300 * MS), Some(IslandState::Compact));
    }

    #[test]
    fn coming_back_before_the_delay_keeps_it_expanded() {
        let (mut island, t) = machine();
        island.pointer_entered(t);
        island.tick(t + 250 * MS);

        island.pointer_exited(t + 1000 * MS);
        island.pointer_entered(t + 1100 * MS);

        assert_eq!(island.tick(t + 5000 * MS), None);
        assert_eq!(island.state(), IslandState::Expanded);
    }

    #[test]
    fn zero_delay_opens_at_once() {
        let mut island = IslandStateMachine::new(IslandOptions {
            expand_delay: Duration::ZERO,
            ..Default::default()
        });

        assert_eq!(
            island.pointer_entered(Instant::now()),
            Some(IslandState::Expanded)
        );
    }

    #[test]
    fn notification_shows_even_when_hovered() {
        let (mut island, t) = machine();
        island.pointer_entered(t);
        island.tick(t + 250 * MS);

        assert_eq!(
            island.set_content(Some(ContentKind::Notification)),
            Some(IslandState::Notification)
        );
        assert_eq!(island.set_content(None), Some(IslandState::Expanded));
    }

    #[test]
    fn fullscreen_hides_everything_and_restores_after() {
        let (mut island, _) = machine();
        island.set_content(Some(ContentKind::Notification));

        assert_eq!(island.set_fullscreen(true), Some(IslandState::Hidden));
        assert_eq!(
            island.set_fullscreen(false),
            Some(IslandState::Notification)
        );
    }

    #[test]
    fn maximized_window_tucks_the_pill_and_hover_still_opens_it() {
        let (mut island, t) = machine();

        assert_eq!(island.set_maximized(true), Some(IslandState::Peek));
        island.pointer_entered(t);
        assert_eq!(island.tick(t + 250 * MS), Some(IslandState::Expanded));
        island.pointer_exited(t + 500 * MS);
        assert_eq!(island.tick(t + 800 * MS), Some(IslandState::Peek));
    }

    #[test]
    fn notification_still_shows_over_a_maximized_window() {
        let (mut island, _) = machine();
        island.set_maximized(true);

        assert_eq!(
            island.set_content(Some(ContentKind::Notification)),
            Some(IslandState::Notification)
        );
    }

    #[test]
    fn fullscreen_wins_over_maximized() {
        let (mut island, _) = machine();
        island.set_maximized(true);

        assert_eq!(island.set_fullscreen(true), Some(IslandState::Hidden));
    }

    #[test]
    fn change_is_reported_only_when_the_state_really_changes() {
        let (mut island, _) = machine();

        assert_eq!(island.set_content(Some(ContentKind::Normal)), None);
        assert_eq!(island.set_maximized(false), None);
        assert_eq!(island.set_fullscreen(false), None);
    }
}
