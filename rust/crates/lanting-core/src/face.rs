//! Ekspresi wajah di pil kecil: ekspresi dasar dari keadaan laptop (baterai, lama tidak dipakai, jam malam),
//! ditambah ekspresi sesaat untuk kejadian (charger dicolok, pengguna kembali, dashboard ditutup).
//!
//! Tanpa timer: aplikasi memanggil [`FaceController::tick`] pada [`FaceController::next_deadline`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    /// Mata biasa: berkedip dan melirik.
    Neutral,
    /// Mata melengkung (^ ^).
    Happy,
    /// Mata membesar.
    Surprised,
    /// Mata setengah tertutup.
    Sleepy,
    /// Mata tertutup jadi garis, dengan "z".
    Asleep,
    /// Baterai lemah: mata kuning, cemas.
    Worried,
    /// Baterai hampir habis: mata merah berdenyut.
    Alarm,
    /// Baterai penuh saat dicas: senyum hijau.
    Full,
    /// Charger baru dicolok: senang, dengan petir.
    Charging,
}

/// Keadaan laptop yang memengaruhi ekspresi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceState {
    /// Baterai laptop, atau `None` bila tidak ada baterai (PC).
    pub battery_percent: Option<u8>,
    pub plugged_in: bool,
    /// Lama tidak ada sentuhan keyboard/mouse.
    pub idle: Duration,
    /// Jam lokal (0–23).
    pub hour: u32,
}

pub const SLEEPY_AFTER: Duration = Duration::from_secs(5 * 60);
pub const ASLEEP_AFTER: Duration = Duration::from_secs(20 * 60);
/// Dianggap "kembali" bila tadi sudah ngantuk dan sekarang baru saja ada sentuhan.
const BACK_WITHIN: Duration = Duration::from_secs(60);

/// Ekspresi dasar. Urutan penting: baterai dulu, lalu ngantuk/tidur.
pub fn base(state: &FaceState) -> Expression {
    if let Some(percent) = state.battery_percent {
        if state.plugged_in && percent >= 100 {
            return Expression::Full;
        }
        if !state.plugged_in && percent <= 10 {
            return Expression::Alarm;
        }
        if !state.plugged_in && percent <= 20 {
            return Expression::Worried;
        }
    }
    if state.idle >= ASLEEP_AFTER {
        Expression::Asleep
    } else if state.idle >= SLEEPY_AFTER || state.hour >= 23 || state.hour < 4 {
        Expression::Sleepy
    } else {
        Expression::Neutral
    }
}

#[derive(Default)]
pub struct FaceController {
    state: Option<FaceState>,
    base: Option<Expression>,
    moments: VecDeque<(Expression, Duration)>,
    /// Ekspresi sesaat yang sedang tampil dan kapan berakhir.
    moment: Option<(Expression, Instant)>,
}

impl FaceController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current(&self) -> Expression {
        self.moment
            .map(|(e, _)| e)
            .or(self.base)
            .unwrap_or(Expression::Neutral)
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.moment.map(|(_, end)| end)
    }

    /// Keadaan laptop terbaru. Mengembalikan ekspresi baru bila berubah.
    pub fn update(&mut self, state: FaceState, now: Instant) -> Option<Expression> {
        let before = self.current();
        if let Some(prev) = self.state {
            if !prev.plugged_in && state.plugged_in && state.battery_percent.is_some() {
                self.queue(Expression::Charging, Duration::from_secs(4), now);
            }
            if prev.idle >= SLEEPY_AFTER && state.idle < BACK_WITHIN {
                self.queue(Expression::Surprised, Duration::from_millis(1200), now);
                self.queue(Expression::Happy, Duration::from_secs(2), now);
            }
        }
        self.state = Some(state);
        self.base = Some(base(&state));
        self.changed(before)
    }

    /// Senang sebentar (misalnya dashboard baru ditutup).
    pub fn cheer(&mut self, now: Instant) -> Option<Expression> {
        let before = self.current();
        if matches!(
            self.base,
            None | Some(Expression::Neutral | Expression::Sleepy)
        ) {
            self.queue(Expression::Happy, Duration::from_millis(1500), now);
        }
        self.changed(before)
    }

    /// Mengakhiri ekspresi sesaat yang sudah lewat waktunya.
    pub fn tick(&mut self, now: Instant) -> Option<Expression> {
        let before = self.current();
        while let Some((_, end)) = self.moment {
            if end > now {
                break;
            }
            self.moment = None;
            self.start_next(end);
        }
        self.changed(before)
    }

    fn queue(&mut self, expression: Expression, duration: Duration, now: Instant) {
        self.moments.push_back((expression, duration));
        if self.moment.is_none() {
            self.start_next(now);
        }
    }

    fn start_next(&mut self, now: Instant) {
        if let Some((expression, duration)) = self.moments.pop_front() {
            self.moment = Some((expression, now + duration));
        }
    }

    fn changed(&self, before: Expression) -> Option<Expression> {
        let now = self.current();
        (now != before).then_some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(battery: Option<u8>, plugged: bool, idle_min: u64, hour: u32) -> FaceState {
        FaceState {
            battery_percent: battery,
            plugged_in: plugged,
            idle: Duration::from_secs(idle_min * 60),
            hour,
        }
    }

    #[test]
    fn base_follows_battery_then_idle_then_night() {
        assert_eq!(base(&state(Some(100), true, 0, 12)), Expression::Full);
        assert_eq!(base(&state(Some(8), false, 30, 12)), Expression::Alarm);
        assert_eq!(base(&state(Some(18), false, 0, 12)), Expression::Worried);
        assert_eq!(base(&state(Some(18), true, 0, 12)), Expression::Neutral);
        assert_eq!(base(&state(Some(60), false, 25, 12)), Expression::Asleep);
        assert_eq!(base(&state(Some(60), false, 6, 12)), Expression::Sleepy);
        assert_eq!(base(&state(None, false, 0, 23)), Expression::Sleepy);
        assert_eq!(base(&state(None, false, 0, 3)), Expression::Sleepy);
        assert_eq!(base(&state(None, false, 0, 4)), Expression::Neutral);
    }

    #[test]
    fn plugging_in_shows_charging_then_returns() {
        let t = Instant::now();
        let mut face = FaceController::new();
        face.update(state(Some(50), false, 0, 12), t);
        assert_eq!(
            face.update(state(Some(50), true, 0, 12), t),
            Some(Expression::Charging)
        );
        assert_eq!(face.next_deadline(), Some(t + Duration::from_secs(4)));
        assert_eq!(face.tick(t + Duration::from_secs(3)), None);
        assert_eq!(
            face.tick(t + Duration::from_secs(4)),
            Some(Expression::Neutral)
        );
        assert_eq!(face.next_deadline(), None);
    }

    #[test]
    fn coming_back_is_surprised_then_happy() {
        let t = Instant::now();
        let mut face = FaceController::new();
        face.update(state(None, false, 6, 12), t);
        assert_eq!(face.current(), Expression::Sleepy);
        assert_eq!(
            face.update(state(None, false, 0, 12), t),
            Some(Expression::Surprised)
        );
        assert_eq!(
            face.tick(t + Duration::from_millis(1200)),
            Some(Expression::Happy)
        );
        assert_eq!(
            face.tick(t + Duration::from_millis(3200)),
            Some(Expression::Neutral)
        );
    }

    #[test]
    fn a_late_tick_skips_moments_that_already_ended() {
        let t = Instant::now();
        let mut face = FaceController::new();
        face.update(state(None, false, 6, 12), t);
        face.update(state(None, false, 0, 12), t);
        assert_eq!(
            face.tick(t + Duration::from_secs(60)),
            Some(Expression::Neutral)
        );
    }

    #[test]
    fn cheer_only_when_calm() {
        let t = Instant::now();
        let mut face = FaceController::new();
        assert_eq!(face.cheer(t), Some(Expression::Happy));
        face.tick(t + Duration::from_secs(2));
        face.update(state(Some(15), false, 0, 12), t);
        assert_eq!(face.cheer(t), None);
        assert_eq!(face.current(), Expression::Worried);
    }
}
