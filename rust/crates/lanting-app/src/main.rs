// Tanpa jendela konsol di build Release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod win32;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use lanting_core::island::{IslandOptions, IslandState, IslandStateMachine};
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

    if smoke_expanded {
        let changed = app.borrow_mut().machine.pointer_entered(Instant::now());
        App::apply(&app, changed);
    }

    // Jam: bangun tepat saat menit berganti, tidak tiap detik, supaya CPU tetap 0% saat diam.
    let clock = Rc::new(Timer::default());
    schedule_tick(&clock, island.as_weak());

    slint::run_event_loop()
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
