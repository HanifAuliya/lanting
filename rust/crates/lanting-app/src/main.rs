// Tanpa jendela konsol di build Release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod smtc;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod win32;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use std::sync::Arc;

use lanting_core::clock::SystemClock;
use lanting_core::face::{Expression as Face, FaceController, FaceState};
use lanting_core::http::UreqClient;
use lanting_core::island::{ContentKind, IslandOptions, IslandState, IslandStateMachine};
use lanting_core::lang::Lang;
use lanting_core::location::LocationService;
use lanting_core::lyrics::{FallbackLyricsProvider, LrcLibClient, LyricsProvider, NetEaseClient};
use lanting_core::media::MediaTracker;
use lanting_core::notice::{BatteryWatch, Notice, NoticeQueue, due_prayer};
use lanting_core::prayer::{PrayerName, prayer_times};
use lanting_core::weather::{WeatherKind, WeatherReport, WeatherService, describe};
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
    face: FaceController,
    notices: NoticeQueue,
    /// Bangun saat notifikasi yang tampil habis waktunya.
    notice_timer: Timer,
    battery: BatteryWatch,
    /// Bangun saat waktu sholat berikutnya (paling lama 30 menit sekali).
    prayer_timer: Timer,
    prayer_announced: Option<chrono::NaiveDateTime>,
    /// Bangun saat ekspresi sesaat berakhir.
    face_timer: Timer,
    /// Ekspresi tetap untuk tes (LANTING_SMOKE_FACE).
    face_forced: bool,
    location: Arc<Location>,
    weather: Arc<Weather>,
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
        let was_open = app
            .borrow()
            .island
            .upgrade()
            .is_some_and(|i| i.get_mode() == Mode::Expanded);
        if was_open && state == IslandState::Compact {
            // Dashboard baru ditutup: senang sebentar.
            let changed = app.borrow_mut().face.cheer(Instant::now());
            Self::face_changed(app, changed);
        }
        if state == IslandState::Expanded {
            Self::refresh_page(app);
        }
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
            let content = this.content(view.is_some());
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

    /// Notifikasi menang atas lagu; tanpa keduanya pil hanya menampilkan jam dan wajah.
    fn content(&self, has_song: bool) -> Option<ContentKind> {
        if self.notices.current().is_some() {
            Some(ContentKind::Notification)
        } else {
            has_song.then_some(ContentKind::Normal)
        }
    }

    fn push_notice(app: &Rc<RefCell<Self>>, notice: Notice) {
        if app.borrow_mut().notices.push(notice, Instant::now()) {
            Self::notice_changed(app);
        }
    }

    /// Menampilkan notifikasi yang sekarang (atau kembali ke isi biasa) dan menjadwalkan akhirnya.
    fn notice_changed(app: &Rc<RefCell<Self>>) {
        let now = Instant::now();
        let changed = {
            let mut this = app.borrow_mut();
            if let (Some(island), Some(notice)) = (this.island.upgrade(), this.notices.current()) {
                show_notice(&island, notice);
            }
            let has_song = this.media.view(now).is_some();
            let content = this.content(has_song);
            this.machine.set_content(content)
        };
        Self::apply(app, changed);
        let this = app.borrow();
        match this.notices.next_deadline() {
            Some(at) => {
                let weak = Rc::downgrade(app);
                this.notice_timer.start(
                    TimerMode::SingleShot,
                    at.saturating_duration_since(now),
                    move || {
                        if let Some(app) = weak.upgrade() {
                            let now = Instant::now();
                            // Kursor di atas notifikasi: tahan dulu supaya sempat dibaca atau diklik.
                            if app.borrow().cursor_on_pill() {
                                app.borrow_mut()
                                    .notices
                                    .extend(now + Duration::from_millis(1500));
                                Self::notice_changed(&app);
                                return;
                            }
                            let changed = app.borrow_mut().notices.tick(now);
                            if changed {
                                Self::notice_changed(&app);
                            }
                        }
                    },
                );
            }
            None => this.notice_timer.stop(),
        }
    }

    /// Memeriksa apakah waktu sholat baru masuk, lalu tidur sampai waktu berikutnya (paling lama 30 menit).
    fn check_prayer(app: &Rc<RefCell<Self>>) {
        let location = Arc::clone(&app.borrow().location);
        std::thread::spawn(move || {
            let place = location.get().ok();
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| {
                    let mut wait = Duration::from_secs(30 * 60);
                    if let Some(place) = place {
                        if let Some(island) = app.borrow().island.upgrade() {
                            island.set_prayer_place(place.place.to_uppercase().into());
                        }
                        let now = Local::now();
                        let offset = f64::from(now.offset().local_minus_utc()) / 3600.0;
                        let local = now.naive_local();
                        let times =
                            prayer_times(now.date_naive(), place.latitude, place.longitude, offset);
                        let announced = app.borrow().prayer_announced;
                        if let Some(notice) = due_prayer(&times, local, announced) {
                            if let Notice::Prayer { time, .. } = notice {
                                app.borrow_mut().prayer_announced = Some(time);
                            }
                            Self::push_notice(app, notice);
                        }
                        let next = lanting_core::prayer::next_prayer(
                            local,
                            place.latitude,
                            place.longitude,
                            offset,
                        );
                        if let Ok(until) = (next.time - local).to_std() {
                            wait = wait.min(until + Duration::from_secs(1));
                        }
                    }
                    app.borrow()
                        .prayer_timer
                        .start(TimerMode::SingleShot, wait, || with_app(App::check_prayer));
                });
            });
        });
    }

    /// Membaca baterai dan lama idle; dipanggil tiap 5 detik.
    fn sense_face(app: &Rc<RefCell<Self>>) {
        #[cfg(windows)]
        {
            let (battery_percent, plugged_in) = win32::power();
            if let Some(percent) = battery_percent {
                let notices = app.borrow_mut().battery.update(percent, plugged_in);
                for notice in notices {
                    Self::push_notice(app, notice);
                }
            }
            let state = FaceState {
                battery_percent,
                plugged_in,
                idle: win32::idle_time(),
                hour: Local::now().hour(),
            };
            let changed = app.borrow_mut().face.update(state, Instant::now());
            Self::face_changed(app, changed);
        }
    }

    /// Menampilkan ekspresi baru dan menjadwalkan akhir ekspresi sesaat.
    fn face_changed(app: &Rc<RefCell<Self>>, changed: Option<Face>) {
        let this = app.borrow();
        if this.face_forced {
            return;
        }
        if let (Some(face), Some(island)) = (changed, this.island.upgrade()) {
            island.set_expression(expression(face));
        }
        match this.face.next_deadline() {
            Some(at) => {
                let weak = Rc::downgrade(app);
                this.face_timer.start(
                    TimerMode::SingleShot,
                    at.saturating_duration_since(Instant::now()),
                    move || {
                        if let Some(app) = weak.upgrade() {
                            let changed = app.borrow_mut().face.tick(Instant::now());
                            Self::face_changed(&app, changed);
                        }
                    },
                );
            }
            None => this.face_timer.stop(),
        }
    }

    /// Halaman yang sedang dibuka diperbarui setiap kali dashboard terbuka atau tab berganti.
    /// Tema juga dibaca ulang di sini, jadi perubahan tema Windows langsung terlihat saat dashboard dibuka.
    fn refresh_page(app: &Rc<RefCell<Self>>) {
        let this = app.borrow();
        let Some(island) = this.island.upgrade() else {
            return;
        };
        apply_theme(&island);
        match island.get_tab() {
            1 => {
                if let Some(report) = this.weather.latest() {
                    show_weather(&island, Ok(&report));
                }
                let (location, weather) = (Arc::clone(&this.location), Arc::clone(&this.weather));
                std::thread::spawn(move || {
                    let result = weather.get(&location).map_err(|e| e.to_string());
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let Some(island) = app.borrow().island.upgrade() {
                                show_weather(&island, result.as_ref().map_err(|e| e.as_str()));
                            }
                        });
                    });
                });
            }
            2 => {
                let location = Arc::clone(&this.location);
                std::thread::spawn(move || {
                    let place = location.get().ok();
                    let _ = slint::invoke_from_event_loop(move || {
                        with_app(|app| {
                            if let (Some(island), Some(place)) =
                                (app.borrow().island.upgrade(), place)
                            {
                                show_prayers(&island, &place);
                            }
                        });
                    });
                });
            }
            _ => {}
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

    let http = Arc::new(UreqClient::new(env!("CARGO_PKG_VERSION")));
    let location = Arc::new(LocationService::new(
        Arc::clone(&http),
        SystemClock,
        None,
        None,
    ));
    let app = Rc::new(RefCell::new(App {
        island: island.as_weak(),
        machine: IslandStateMachine::new(options),
        deadline: Timer::default(),
        settle: Timer::default(),
        media: MediaTracker::new(Instant::now()),
        media_timer: Timer::default(),
        face: FaceController::new(),
        notices: NoticeQueue::default(),
        notice_timer: Timer::default(),
        battery: BatteryWatch::default(),
        prayer_timer: Timer::default(),
        prayer_announced: None,
        face_timer: Timer::default(),
        face_forced: false,
        progress_timer: Timer::default(),
        lyrics: lyrics_provider(Arc::clone(&http)),
        location: Arc::clone(&location),
        weather: Arc::new(WeatherService::new(Arc::clone(&http), SystemClock)),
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
    // Notifikasi diklik: tutup; untuk waktu sholat, langsung buka halaman Sholat.
    island.on_pill_clicked(|| {
        with_app(|app| {
            let dismissed = app.borrow_mut().notices.dismiss(Instant::now());
            let Some(notice) = dismissed else { return };
            if matches!(notice, Notice::Prayer { .. })
                && let Some(island) = app.borrow().island.upgrade()
            {
                island.set_tab(2);
            }
            // Kursor masih di atas pil, jadi setelah notifikasi hilang dashboard langsung terbuka.
            let changed = app.borrow_mut().machine.pointer_entered(Instant::now());
            App::apply(app, changed);
            App::notice_changed(app);
        });
    });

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
    island.on_tab_changed(|_| with_app(App::refresh_page));
    // Tes: LANTING_SMOKE_TAB=0/1/2 membuka Musik, Cuaca, atau Sholat lebih dulu.
    if let Some(tab) = std::env::var("LANTING_SMOKE_TAB")
        .ok()
        .and_then(|t| t.parse().ok())
    {
        island.set_tab(tab);
    }
    apply_theme(&island);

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

    // Wajah: baterai dan lama idle dibaca tiap 5 detik (murah, tanpa menggambar ulang bila tidak berubah).
    if let Ok(forced) = std::env::var("LANTING_SMOKE_FACE") {
        island.set_expression(match forced.to_lowercase().as_str() {
            "happy" => Expression::Happy,
            "surprised" => Expression::Surprised,
            "sleepy" => Expression::Sleepy,
            "asleep" => Expression::Asleep,
            "worried" => Expression::Worried,
            "alarm" => Expression::Alarm,
            "full" => Expression::Full,
            "charging" => Expression::Charging,
            _ => Expression::Neutral,
        });
        app.borrow_mut().face_forced = true;
    }
    App::sense_face(&app);
    App::check_prayer(&app);
    // Tes: LANTING_SMOKE_NOTICE=low|critical|charger|prayer menampilkan satu notifikasi saat mulai.
    if let Ok(kind) = std::env::var("LANTING_SMOKE_NOTICE") {
        let notice = match kind.as_str() {
            "low" => Notice::BatteryLow { percent: 18 },
            "critical" => Notice::BatteryCritical { percent: 7 },
            "charger" => Notice::Charger {
                plugged: true,
                percent: 64,
            },
            _ => Notice::Prayer {
                name: PrayerName::Ashar,
                time: Local::now().naive_local(),
            },
        };
        App::push_notice(&app, notice);
    }
    let face_sense = Timer::default();
    face_sense.start(TimerMode::Repeated, Duration::from_secs(5), || {
        with_app(App::sense_face)
    });

    // Jam: bangun tepat saat menit berganti, tidak tiap detik, supaya CPU tetap 0% saat diam.
    let clock = Rc::new(Timer::default());
    schedule_tick(&clock, island.as_weak());

    // Ikon tray hidup selama event loop berjalan.
    #[cfg(windows)]
    let _tray = tray::create();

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
fn lyrics_provider(http: Arc<UreqClient>) -> Arc<dyn LyricsProvider> {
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

type Location = LocationService<Arc<UreqClient>, SystemClock>;
type Weather = WeatherService<Arc<UreqClient>, SystemClock>;

fn apply_theme(island: &Island) {
    #[cfg(windows)]
    {
        let (dark, [r, g, b]) = win32::theme();
        let theme = island.global::<Theme>();
        theme.set_dark(dark);
        theme.set_accent(slint::Color::from_rgb_u8(r, g, b));
    }
}

fn weather_icon(kind: WeatherKind, day: bool) -> &'static str {
    match kind {
        WeatherKind::Clear if day => "☀",
        WeatherKind::Clear => "☾",
        WeatherKind::PartlyCloudy => "⛅",
        WeatherKind::Cloudy => "☁",
        WeatherKind::Fog => "≋",
        WeatherKind::Drizzle => "☂",
        WeatherKind::Rain => "☔",
        WeatherKind::Snow => "❄",
        WeatherKind::Thunderstorm => "⚡",
    }
}

fn show_weather(island: &Island, report: Result<&WeatherReport, &str>) {
    let report = match report {
        Ok(report) => report,
        Err(_) if !island.get_weather_place().is_empty() => return,
        Err(_) => {
            island.set_weather_message("Cuaca belum bisa dimuat (cek internet)".into());
            return;
        }
    };
    island.set_weather_place(report.place.to_uppercase().into());
    island.set_weather_temp(format!("{:.0}°", report.temperature_c).into());
    island.set_weather_icon(weather_icon(report.kind(), report.is_day).into());
    island.set_weather_desc(describe(report.code, Lang::Indonesian).into());
    island.set_weather_feels(
        report
            .feels_like_c
            .map(|f| format!("Terasa {f:.0}°"))
            .unwrap_or_default()
            .into(),
    );

    let mut chips = Vec::new();
    if let Some(h) = report.humidity {
        chips.push(format!("💧 {h}%"));
    }
    if let Some(w) = report.wind_kmh {
        chips.push(format!("{w:.0} km/j"));
    }
    if let (Some(hi), Some(lo)) = (report.max_c, report.min_c) {
        chips.push(format!("↑{hi:.0}° ↓{lo:.0}°"));
    }
    let chips: Vec<slint::SharedString> = chips.into_iter().map(Into::into).collect();
    island.set_weather_chips(Rc::new(slint::VecModel::from(chips)).into());

    let hours: Vec<HourItem> = report
        .hourly
        .iter()
        .take(6)
        .map(|h| HourItem {
            time: h.time.format("%H:%M").to_string().into(),
            icon: weather_icon(WeatherKind::from_code(h.code), h.is_day).into(),
            temp: format!("{:.0}°", h.temperature_c).into(),
        })
        .collect();
    island.set_weather_hours(Rc::new(slint::VecModel::from(hours)).into());
}

fn prayer_label(name: PrayerName) -> &'static str {
    match name {
        PrayerName::Imsak => "Imsak",
        PrayerName::Subuh => "Subuh",
        PrayerName::Terbit => "Terbit",
        PrayerName::Dzuhur => "Dzuhur",
        PrayerName::Ashar => "Ashar",
        PrayerName::Maghrib => "Maghrib",
        PrayerName::Isya => "Isya",
    }
}

/// Jadwal hari ini memakai zona waktu laptop (zona waktu kota pilihan menyusul bersama Pengaturan).
fn show_prayers(island: &Island, place: &lanting_core::location::GeoLocation) {
    let now = Local::now();
    let offset = f64::from(now.offset().local_minus_utc()) / 3600.0;
    let today = now.date_naive();
    let local = now.naive_local();
    let times = prayer_times(today, place.latitude, place.longitude, offset);
    let next = lanting_core::prayer::next_prayer(local, place.latitude, place.longitude, offset);
    let previous = times
        .iter()
        .rev()
        .find(|t| t.name.is_prayer() && t.time <= local)
        .map(|t| t.time);

    let items: Vec<PrayerItem> = times
        .iter()
        .map(|t| PrayerItem {
            name: prayer_label(t.name).into(),
            time: t.time.format("%H:%M").to_string().into(),
            next: t.name == next.name && t.time == next.time,
            passed: t.time <= local,
        })
        .collect();
    island.set_prayers(Rc::new(slint::VecModel::from(items)).into());
    island.set_prayer_place(place.place.to_uppercase().into());
    island.set_prayer_date(indonesian_date(today).to_uppercase().into());
    island.set_next_prayer(prayer_label(next.name).into());
    island.set_next_prayer_time(next.time.format("%H:%M").to_string().into());

    let left = (next.time - local).num_minutes().max(0);
    let left_text = if left >= 60 {
        format!("{} jam {} menit lagi", left / 60, left % 60)
    } else {
        format!("{left} menit lagi")
    };
    island.set_next_prayer_left(left_text.into());
    let fraction = previous.map_or(0.0, |start| {
        let total = (next.time - start).num_seconds().max(1) as f32;
        ((local - start).num_seconds() as f32 / total).clamp(0.0, 1.0)
    });
    island.set_next_prayer_fraction(fraction);
}

fn show_notice(island: &Island, notice: &Notice) {
    let green = slint::Color::from_rgb_u8(0x34, 0xd3, 0x99);
    let amber = slint::Color::from_rgb_u8(0xf5, 0xb0, 0x0b);
    let red = slint::Color::from_rgb_u8(0xef, 0x44, 0x44);
    let gray = slint::Color::from_rgb_u8(0xa1, 0xa8, 0xb3);
    let mut level = 1.0;
    let (icon, title, detail, tint) = match *notice {
        Notice::Charger {
            plugged: true,
            percent,
        } => (
            "bolt",
            "Mengecas".to_string(),
            format!("Baterai {percent}%"),
            green,
        ),
        Notice::Charger {
            plugged: false,
            percent,
        } => (
            "plug",
            "Charger dicabut".to_string(),
            format!("Baterai {percent}%"),
            gray,
        ),
        Notice::BatteryLow { percent } => {
            level = f32::from(percent) / 100.0;
            (
                "battery",
                "Baterai lemah".to_string(),
                format!("Tinggal {percent}%, colok charger"),
                amber,
            )
        }
        Notice::BatteryCritical { percent } => {
            level = f32::from(percent) / 100.0;
            (
                "battery",
                "Baterai hampir habis".to_string(),
                format!("Tinggal {percent}%, segera colok charger"),
                red,
            )
        }
        Notice::Prayer { name, time } => {
            let place = island.get_prayer_place().to_string();
            let when = time.format("%H:%M").to_string();
            let detail = if place.is_empty() {
                when
            } else {
                format!("{when} · {}", title_case(&place))
            };
            (
                "prayer",
                format!("Waktu {}", prayer_label(name)),
                format!("{detail} · klik untuk jadwal"),
                slint::Color::from_rgb_u8(0xf2, 0xc9, 0x4c),
            )
        }
    };
    island.set_notice_icon(icon.into());
    island.set_notice_level(level);
    island.set_notice_title(title.into());
    island.set_notice_detail(detail.into());
    island.set_notice_tint(tint);
}

/// "BANJARMASIN" -> "Banjarmasin".
fn title_case(text: &str) -> String {
    text.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| {
                    f.to_uppercase()
                        .chain(c.flat_map(char::to_lowercase))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn expression(face: Face) -> Expression {
    match face {
        Face::Neutral => Expression::Neutral,
        Face::Happy => Expression::Happy,
        Face::Surprised => Expression::Surprised,
        Face::Sleepy => Expression::Sleepy,
        Face::Asleep => Expression::Asleep,
        Face::Worried => Expression::Worried,
        Face::Alarm => Expression::Alarm,
        Face::Full => Expression::Full,
        Face::Charging => Expression::Charging,
    }
}

/// "Kamis, 17 Desember".
fn indonesian_date(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const DAYS: [&str; 7] = [
        "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
    ];
    const MONTHS: [&str; 12] = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    let day = DAYS[date.weekday().num_days_from_monday() as usize];
    format!("{day}, {} {}", date.day(), MONTHS[date.month0() as usize])
}

/// 3:07
fn minutes(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn update_clock(island: &Island) {
    let now = Local::now();
    island.set_time(now.format("%H:%M").to_string().into());
    island.set_date(indonesian_date(now.date_naive()).into());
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
