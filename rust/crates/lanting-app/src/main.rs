// Tanpa jendela konsol di build Release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod smtc;
#[cfg(windows)]
mod win32;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use std::sync::Arc;

use lanting_core::http::UreqClient;
use lanting_core::island::{ContentKind, IslandOptions, IslandState, IslandStateMachine};
use lanting_core::lyrics::{FallbackLyricsProvider, LrcLibClient, LyricsProvider, NetEaseClient};
use lanting_core::media::MediaTracker;
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};

slint::include_modules!();

/// Ukuran pil (dalam piksel logis) untuk setiap state: lebar, tinggi, jari-jari sudut bawah.
fn shape(state: IslandState) -> (f32, f32, f32) {
    match state {
        IslandState::Expanded => (560.0, 218.0, 30.0),
        IslandState::Notification => (360.0, 64.0, 26.0),
        // Garis tipis yang tersisa saat window aktif di-maximize; cukup untuk di-hover.
        IslandState::Peek => (140.0, 5.0, 4.0),
        IslandState::Compact | IslandState::Hidden => (200.0, 34.0, 16.0),
    }
}

fn mode(state: IslandState) -> Mode {
    match state {
        IslandState::Hidden => Mode::Hidden,
        IslandState::Compact => Mode::Compact,
        IslandState::Peek => Mode::Peek,
        IslandState::Expanded => Mode::Expanded,
        IslandState::Notification => Mode::Notification,
    }
}

/// Lama animasi pegas di island.slint, ditambah sedikit cadangan.
const SPRING: Duration = Duration::from_millis(460);
/// Pantulan pegas melewati ukuran target paling jauh sebesar ini (piksel logis).
const OVERSHOOT: f32 = 32.0;
const WINDOW_WIDTH: f32 = 624.0;
const WINDOW_HEIGHT: f32 = 250.0;

struct App {
    island: slint::Weak<Island>,
    machine: IslandStateMachine,
    /// Bangun saat jeda hover (buka/tutup) selesai.
    deadline: Timer,
    /// Mengecilkan daerah klik setelah animasi selesai.
    settle: Timer,
    media: MediaTracker,
    /// Bangun saat baris lirik berganti atau pencarian lirik dimulai.
    media_timer: Timer,
    /// Menggerakkan bar progres sekali per detik, hanya selama dashboard terbuka dan lagu diputar.
    progress_timer: Timer,
    lyrics: Arc<dyn LyricsProvider>,
    #[cfg(windows)]
    controls: Option<smtc::Controls>,
    #[cfg(windows)]
    hwnd: Option<windows_sys::Win32::Foundation::HWND>,
}

impl App {
    fn apply(app: &Rc<RefCell<Self>>, changed: Option<IslandState>) {
        if let Some(state) = changed {
            Self::show(app, state);
        }
        Self::schedule(app);
    }

    fn show(app: &Rc<RefCell<Self>>, state: IslandState) {
        Self::schedule_media(app, Instant::now());
        let this = app.borrow();
        let Some(island) = this.island.upgrade() else {
            return;
        };
        let (old_w, old_h) = (island.get_pill_width(), island.get_pill_height());
        let (w, h, r) = shape(state);
        island.set_mode(mode(state));
        island.set_pill_width(w);
        island.set_pill_height(h);
        island.set_radius(r);

        // Selama animasi, daerah klik memuat ukuran lama dan baru plus ruang pantulan; setelahnya pas dengan pil.
        Self::set_region(
            &this,
            &island,
            old_w.max(w) + 2.0 * OVERSHOOT,
            old_h.max(h) + OVERSHOOT,
            r,
            false,
        );
        let weak = Rc::downgrade(app);
        this.settle.start(TimerMode::SingleShot, SPRING, move || {
            if let Some(app) = weak.upgrade() {
                let this = app.borrow();
                if let Some(island) = this.island.upgrade() {
                    let state = this.machine.state();
                    let (w, h, r) = shape(state);
                    Self::set_region(&this, &island, w, h, r, state == IslandState::Hidden);
                }
            }
        });
    }

    #[allow(unused_variables)]
    fn set_region(this: &Self, island: &Island, w: f32, h: f32, radius: f32, empty: bool) {
        #[cfg(windows)]
        if let Some(hwnd) = this.hwnd {
            if empty {
                win32::set_region(hwnd, 0, 0, 0, 0);
                return;
            }
            let scale = island.window().scale_factor();
            let ear = radius * 0.5;
            let width = (w + 2.0 * ear).min(WINDOW_WIDTH);
            let left = (WINDOW_WIDTH - width) / 2.0;
            let px = |v: f32| (v * scale).round() as i32;
            win32::set_region(
                hwnd,
                px(left),
                0,
                px(left + width),
                px(h.min(WINDOW_HEIGHT)),
            );
        }
    }

    /// Perbarui tampilan lagu, isi island, dan timer lirik setelah keadaan media berubah.
    fn refresh_media(app: &Rc<RefCell<Self>>) {
        let now = Instant::now();
        let query = app.borrow_mut().media.tick(now);
        if let Some((query, generation)) = query {
            // Cari lirik di thread lain; hasilnya dikirim balik ke thread UI.
            let provider = Arc::clone(&app.borrow().lyrics);
            std::thread::spawn(move || {
                let result = provider.find(&query).map_err(|_| ());
                let _ = slint::invoke_from_event_loop(move || {
                    with_app(|app| {
                        if app.borrow_mut().media.lyrics_found(generation, result) {
                            App::refresh_media(app);
                        }
                    });
                });
            });
        }

        let changed = {
            let mut this = app.borrow_mut();
            let view = this.media.view(now);
            if let Some(island) = this.island.upgrade() {
                show_media(&island, view.as_ref());
            }
            let content = view.map(|_| ContentKind::Normal);
            this.machine.set_content(content)
        };
        Self::apply(app, changed);
        Self::schedule_media(app, now);
    }

    fn schedule_media(app: &Rc<RefCell<Self>>, now: Instant) {
        let this = app.borrow();
        match this.media.next_deadline(now) {
            Some(at) => this.media_timer.start(
                TimerMode::SingleShot,
                at.saturating_duration_since(now),
                || {
                    with_app(App::refresh_media);
                },
            ),
            None => this.media_timer.stop(),
        }

        let expanded = this.machine.state() == IslandState::Expanded;
        let playing = this
            .media
            .view(now)
            .is_some_and(|v| v.song.is_playing && v.progress.is_some());
        if expanded && playing {
            if !this.progress_timer.running() {
                this.progress_timer
                    .start(TimerMode::Repeated, Duration::from_secs(1), || {
                        with_app(|app| {
                            let this = app.borrow();
                            if let Some(island) = this.island.upgrade() {
                                show_media(&island, this.media.view(Instant::now()).as_ref());
                            }
                        });
                    });
            }
        } else {
            this.progress_timer.stop();
        }
    }

    /// Kursor sedang berada di dalam pil (bukan telinga atau ruang transparan di sekitarnya).
    fn cursor_on_pill(&self) -> bool {
        #[cfg(windows)]
        if let (Some(hwnd), Some(island)) = (self.hwnd, self.island.upgrade()) {
            let scale = island.window().scale_factor();
            let (w, h) = (island.get_pill_width(), island.get_pill_height());
            let left = (WINDOW_WIDTH - w) / 2.0;
            let px = |v: f32| (v * scale).round() as i32;
            return win32::cursor_in(hwnd, px(left), 0, px(left + w), px(h));
        }
        false
    }

    /// Pasang timer untuk jeda hover berikutnya, bila ada.
    fn schedule(app: &Rc<RefCell<Self>>) {
        let this = app.borrow();
        let Some(at) = this.machine.next_deadline() else {
            this.deadline.stop();
            return;
        };
        let weak = Rc::downgrade(app);
        let wait = at.saturating_duration_since(Instant::now());
        this.deadline.start(TimerMode::SingleShot, wait, move || {
            if let Some(app) = weak.upgrade() {
                let changed = app.borrow_mut().machine.tick(Instant::now());
                Self::apply(&app, changed);
            }
        });
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let island = Island::new()?;
    update_clock(&island);

    let smoke_expanded = std::env::var("LANTING_SMOKE_EXPANDED").as_deref() == Ok("1");
    let options = IslandOptions {
        // Tes otomatis: buka dashboard langsung tanpa menunggu hover.
        expand_delay: if smoke_expanded {
            Duration::ZERO
        } else {
            IslandOptions::default().expand_delay
        },
        ..IslandOptions::default()
    };

    // Tampilkan dulu supaya ukuran jendela (dalam piksel layar) sudah diketahui, lalu taruh di tengah atas.
    island.show()?;
    let window = island.window();
    let width = window.size().width as i32;
    window.set_position(PhysicalPosition::new((screen_width() - width) / 2, 0));

    let app = Rc::new(RefCell::new(App {
        island: island.as_weak(),
        machine: IslandStateMachine::new(options),
        deadline: Timer::default(),
        settle: Timer::default(),
        media: MediaTracker::new(Instant::now()),
        media_timer: Timer::default(),
        progress_timer: Timer::default(),
        lyrics: lyrics_provider(),
        #[cfg(windows)]
        controls: None,
        #[cfg(windows)]
        hwnd: win32::hwnd(window),
    }));

    #[cfg(windows)]
    if let Some(hwnd) = app.borrow().hwnd {
        win32::make_tool_window(hwnd);
        let weak = Rc::downgrade(&app);
        let first = win32::watch_foreground(hwnd, move |foreground| {
            if let Some(app) = weak.upgrade() {
                let changed = {
                    let mut this = app.borrow_mut();
                    let before = this.machine.state();
                    this.machine.set_fullscreen(foreground.fullscreen);
                    this.machine.set_maximized(foreground.maximized);
                    let after = this.machine.state();
                    (after != before).then_some(after)
                };
                App::apply(&app, changed);
            }
        });
        let mut this = app.borrow_mut();
        this.machine.set_fullscreen(first.fullscreen);
        this.machine.set_maximized(first.maximized);
    }

    let initial = app.borrow().machine.state();
    App::show(&app, initial);

    let weak = Rc::downgrade(&app);
    island.on_hover_changed(move |over| {
        if let Some(app) = weak.upgrade() {
            // Windows kadang mengirim "mouse keluar" saat daerah window berubah, padahal kursor masih di atas pil.
            // Itu diabaikan; keluar yang sungguhan datang lagi begitu kursor bergerak.
            if !over && app.borrow().cursor_on_pill() {
                return;
            }
            let now = Instant::now();
            let changed = {
                let mut this = app.borrow_mut();
                if over {
                    this.machine.pointer_entered(now)
                } else {
                    this.machine.pointer_exited(now)
                }
            };
            App::apply(&app, changed);
        }
    });

    APP.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&app)));

    #[cfg(windows)]
    {
        let controls = smtc::start(|event| {
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| {
                    let now = Instant::now();
                    let changed = match event {
                        smtc::MediaEvent::Changed(song) => {
                            app.borrow_mut().media.on_changed(song, now)
                        }
                        smtc::MediaEvent::Timeline(timeline) => {
                            app.borrow_mut().media.on_timeline(timeline, now)
                        }
                    };
                    if changed {
                        App::refresh_media(app);
                    }
                });
            });
        });
        let send = |command: smtc::Command| {
            let controls = controls.clone();
            move || controls.send(command)
        };
        island.on_play_pause(send(smtc::Command::PlayPause));
        island.on_next(send(smtc::Command::Next));
        island.on_previous(send(smtc::Command::Previous));
        island.on_seek(move |fraction| {
            with_app(|app| {
                let this = app.borrow();
                let duration = this
                    .media
                    .view(Instant::now())
                    .and_then(|v| v.progress)
                    .map(|(_, d)| d);
                if let (Some(duration), Some(controls)) = (duration, &this.controls) {
                    controls.send(smtc::Command::Seek(
                        duration.mul_f32(fraction.clamp(0.0, 1.0)),
                    ));
                }
            });
        });
        app.borrow_mut().controls = Some(controls);
    }

    if smoke_expanded {
        let changed = app.borrow_mut().machine.pointer_entered(Instant::now());
        App::apply(&app, changed);
    }

    // Jam: bangun tepat saat menit berganti, tidak tiap detik, supaya CPU tetap 0% saat diam.
    let clock = Rc::new(Timer::default());
    schedule_tick(&clock, island.as_weak());

    slint::run_event_loop()
}

thread_local! {
    // Keadaan aplikasi untuk kabar yang datang dari thread lain lewat invoke_from_event_loop.
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
}

fn with_app(f: impl FnOnce(&Rc<RefCell<App>>)) {
    if let Some(app) = APP.with(|cell| cell.borrow().clone()) {
        f(&app);
    }
}

/// LRCLIB lalu NetEase, dengan 50 hasil terakhir diingat.
fn lyrics_provider() -> Arc<dyn LyricsProvider> {
    let http = Arc::new(UreqClient::new(env!("CARGO_PKG_VERSION")));
    Arc::new(FallbackLyricsProvider::new(vec![
        Box::new(LrcLibClient::new(Arc::clone(&http))),
        Box::new(NetEaseClient::new(http)),
    ]))
}

fn show_media(island: &Island, view: Option<&lanting_core::media::MediaView>) {
    island.set_has_song(view.is_some());
    let Some(view) = view else { return };
    island.set_song_title(view.song.title.as_str().into());
    island.set_song_artist(view.song.artist.as_str().into());
    island.set_playing(view.song.is_playing);
    island.set_lyric(view.lyric.as_deref().unwrap_or_default().into());
    island.set_next_lyric(view.next_lyric.as_deref().unwrap_or_default().into());
    island.set_has_progress(view.progress.is_some());
    if let Some((position, duration)) = view.progress {
        island.set_progress(position.as_secs_f32() / duration.as_secs_f32().max(1.0));
        island.set_position_text(minutes(position).into());
        island.set_duration_text(minutes(duration).into());
    }
}

/// 3:07
fn minutes(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn update_clock(island: &Island) {
    let now = Local::now();
    island.set_time(now.format("%H:%M").to_string().into());
    island.set_date(now.format("%d/%m/%Y").to_string().into());
}

/// Memperbarui jam tepat saat menit berganti, lalu menjadwalkan dirinya lagi untuk menit berikutnya.
fn schedule_tick(timer: &Rc<Timer>, island: slint::Weak<Island>) {
    let now = Local::now();
    let elapsed = Duration::new(u64::from(now.second()), now.nanosecond() % 1_000_000_000);
    let wait = Duration::from_secs(60)
        .saturating_sub(elapsed)
        .max(Duration::from_millis(10));

    let next = Rc::clone(timer);
    timer.start(TimerMode::SingleShot, wait, move || {
        if let Some(handle) = island.upgrade() {
            update_clock(&handle);
            schedule_tick(&next, island.clone());
        }
    });
}

#[cfg(windows)]
fn screen_width() -> i32 {
    win32::screen_width()
}

#[cfg(not(windows))]
fn screen_width() -> i32 {
    1920
}
