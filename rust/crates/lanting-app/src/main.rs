// Tanpa jendela konsol di build Release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, Timelike};
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let island = Island::new()?;
    island.set_time(now_text().into());

    // Tampilkan dulu supaya ukuran jendela (dalam piksel layar) sudah diketahui, lalu taruh di tengah atas.
    island.show()?;
    let window = island.window();
    let width = window.size().width as i32;
    window.set_position(PhysicalPosition::new((screen_width() - width) / 2, 0));

    // Jam: bangun tepat saat menit berganti, tidak tiap detik, supaya CPU tetap 0% saat diam.
    let clock = Rc::new(Timer::default());
    schedule_tick(&clock, island.as_weak());

    slint::run_event_loop()
}

fn now_text() -> String {
    Local::now().format("%H:%M").to_string()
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
            handle.set_time(now_text().into());
            schedule_tick(&next, island.clone());
        }
    });
}

#[cfg(windows)]
fn screen_width() -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
    // SAFETY: GetSystemMetrics hanya membaca angka dari sistem, tanpa pointer.
    unsafe { GetSystemMetrics(SM_CXSCREEN) }
}

#[cfg(not(windows))]
fn screen_width() -> i32 {
    1920
}
