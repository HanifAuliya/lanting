//! Lagu yang sedang diputar menurut Windows (System Media Transport Controls), yaitu sumber yang sama
//! dengan kotak media saat tombol volume ditekan. Spotify, YouTube Music di browser, dan pemutar lain
//! otomatis terdeteksi. Berbasis event Windows, tanpa polling.
//!
//! Semua panggilan Windows berjalan di satu thread pekerja, supaya tampilan tidak pernah menunggu.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lanting_core::media::{MediaTimeline, NowPlaying};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs,
    TimelinePropertiesChangedEventArgs,
};

/// Kabar dari pemutar untuk tampilan.
pub enum MediaEvent {
    Changed(Option<NowPlaying>),
    Timeline(MediaTimeline),
}

/// Perintah dari tombol di island.
#[derive(Debug, Clone, Copy)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Seek(Duration),
}

enum Signal {
    SessionChanged,
    Refresh,
    Command(Command),
}

/// Pengirim perintah ke pemutar.
#[derive(Clone)]
pub struct Controls(Sender<Signal>);

impl Controls {
    pub fn send(&self, command: Command) {
        let _ = self.0.send(Signal::Command(command));
    }
}

/// Mulai mendengarkan SMTC. `on_event` dipanggil dari thread pekerja.
pub fn start(on_event: impl Fn(MediaEvent) + Send + 'static) -> Controls {
    let (tx, rx) = channel();
    let worker_tx = tx.clone();
    std::thread::Builder::new()
        .name("smtc".into())
        .spawn(move || {
            if let Err(error) = run(worker_tx, rx, on_event) {
                eprintln!("SMTC tidak tersedia: {error}");
            }
        })
        .expect("thread SMTC gagal dibuat");
    Controls(tx)
}

fn run(
    tx: Sender<Signal>,
    rx: Receiver<Signal>,
    on_event: impl Fn(MediaEvent),
) -> windows::core::Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    let changed = tx.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = changed.send(Signal::SessionChanged);
        Ok(())
    }))?;

    let mut session: Option<(Session, [i64; 3])> = None;
    let _ = tx.send(Signal::SessionChanged);
    let mut last: Option<NowPlaying> = None;

    while let Ok(signal) = rx.recv() {
        match signal {
            Signal::SessionChanged => {
                if let Some((old, tokens)) = session.take() {
                    let _ = old.RemoveMediaPropertiesChanged(tokens[0]);
                    let _ = old.RemovePlaybackInfoChanged(tokens[1]);
                    let _ = old.RemoveTimelinePropertiesChanged(tokens[2]);
                }
                session = manager
                    .GetCurrentSession()
                    .ok()
                    .and_then(|s| hook(&s, &tx).ok().map(|t| (s, t)));
                let _ = tx.send(Signal::Refresh);
            }
            Signal::Refresh => {
                // Event SMTC sering datang beruntun; kumpulkan dulu sebentar, lalu baca sekali.
                std::thread::sleep(Duration::from_millis(60));
                while let Ok(Signal::Refresh) = rx.try_recv() {}
                let Some((current, _)) = &session else {
                    if last.take().is_some() {
                        on_event(MediaEvent::Changed(None));
                    }
                    continue;
                };
                // Sesi yang baru ditutup sering gagal dibaca; refresh berikutnya yang akan membereskan.
                let Ok(song) = read_song(current) else {
                    continue;
                };
                if Some(&song) != last.as_ref() {
                    last = Some(song.clone());
                    on_event(MediaEvent::Changed(Some(song)));
                }
                if let Ok(timeline) = read_timeline(current) {
                    on_event(MediaEvent::Timeline(timeline));
                }
            }
            Signal::Command(command) => {
                if let Some((current, _)) = &session {
                    let _ = send_command(current, command);
                }
            }
        }
    }
    Ok(())
}

fn hook(session: &Session, tx: &Sender<Signal>) -> windows::core::Result<[i64; 3]> {
    Ok([
        session.MediaPropertiesChanged(&refresh::<MediaPropertiesChangedEventArgs>(tx))?,
        session.PlaybackInfoChanged(&refresh::<PlaybackInfoChangedEventArgs>(tx))?,
        session.TimelinePropertiesChanged(&refresh::<TimelinePropertiesChangedEventArgs>(tx))?,
    ])
}

/// Handler event sesi yang hanya meminta thread pekerja membaca ulang.
fn refresh<A: windows::core::RuntimeType + 'static>(
    tx: &Sender<Signal>,
) -> TypedEventHandler<Session, A> {
    let tx = tx.clone();
    TypedEventHandler::new(move |_, _| {
        let _ = tx.send(Signal::Refresh);
        Ok(())
    })
}

fn read_song(session: &Session) -> windows::core::Result<NowPlaying> {
    let properties = session.TryGetMediaPropertiesAsync()?.get()?;
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    Ok(NowPlaying {
        app_id: session.SourceAppUserModelId()?.to_string(),
        title: properties.Title()?.to_string(),
        artist: properties.Artist()?.to_string(),
        album: properties.AlbumTitle()?.to_string(),
        is_playing: playback.PlaybackStatus()? == Status::Playing,
        can_play_pause: controls.IsPlayPauseToggleEnabled()?,
        can_next: controls.IsNextEnabled()?,
        can_previous: controls.IsPreviousEnabled()?,
    })
}

/// Satuan waktu WinRT: 100 nanodetik.
fn ticks(duration: windows::Foundation::TimeSpan) -> Duration {
    Duration::from_nanos(duration.Duration.max(0) as u64 * 100)
}

fn read_timeline(session: &Session) -> windows::core::Result<MediaTimeline> {
    let timeline = session.GetTimelineProperties()?;
    let start = ticks(timeline.StartTime()?);
    // Posisi dihitung dari StartTime (biasanya nol). Firefox/Zen mengisi semuanya nol; Core yang memutuskan.
    let position = ticks(timeline.Position()?).saturating_sub(start);
    let duration = ticks(timeline.EndTime()?).saturating_sub(start);

    // LastUpdatedTime dihitung dari 1601 (FILETIME); ubah ke Instant dengan membandingkan dengan jam sekarang.
    let updated = timeline.LastUpdatedTime()?.UniversalTime;
    let now_filetime = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as i64
        / 100
        + 11_644_473_600 * 10_000_000;
    let age = Duration::from_nanos((now_filetime - updated).max(0) as u64 * 100);
    let now = Instant::now();
    Ok(MediaTimeline {
        position,
        duration,
        updated_at: now.checked_sub(age).unwrap_or(now),
    })
}

fn send_command(session: &Session, command: Command) -> windows::core::Result<()> {
    match command {
        Command::PlayPause => session.TryTogglePlayPauseAsync()?.get()?,
        Command::Next => session.TrySkipNextAsync()?.get()?,
        Command::Previous => session.TrySkipPreviousAsync()?.get()?,
        Command::Seek(position) => session
            .TryChangePlaybackPositionAsync((position.as_nanos() / 100) as i64)?
            .get()?,
    };
    Ok(())
}
