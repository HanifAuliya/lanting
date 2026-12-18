//! Notifikasi sementara di pil: charger, baterai lemah, dan waktu sholat.
//!
//! [`NoticeQueue`] menampilkan satu notifikasi pada satu waktu, masing-masing selama durasinya.
//! Seperti modul lain, tanpa timer: aplikasi memanggil [`NoticeQueue::tick`] pada [`NoticeQueue::next_deadline`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;

use crate::prayer::{PrayerName, PrayerTime};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Charger dicolok (`true`) atau dicabut (`false`), dengan persen baterai saat itu.
    Charger { plugged: bool, percent: u8 },
    /// Baterai lemah (belum kritis).
    BatteryLow { percent: u8 },
    /// Baterai hampir habis.
    BatteryCritical { percent: u8 },
    /// Masuk waktu sholat.
    Prayer {
        name: PrayerName,
        time: NaiveDateTime,
    },
}

impl Notice {
    pub fn duration(&self) -> Duration {
        match self {
            Notice::Charger { .. } => Duration::from_secs(4),
            Notice::BatteryLow { .. } => Duration::from_secs(6),
            Notice::BatteryCritical { .. } => Duration::from_secs(10),
            Notice::Prayer { .. } => Duration::from_secs(15),
        }
    }
}

#[derive(Default)]
pub struct NoticeQueue {
    waiting: VecDeque<Notice>,
    current: Option<(Notice, Instant)>,
}

impl NoticeQueue {
    pub fn current(&self) -> Option<&Notice> {
        self.current.as_ref().map(|(n, _)| n)
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.current.as_ref().map(|(_, end)| *end)
    }

    /// Menambah notifikasi. Mengembalikan `true` bila yang tampil berubah.
    pub fn push(&mut self, notice: Notice, now: Instant) -> bool {
        self.waiting.push_back(notice);
        if self.current.is_none() {
            self.advance(now);
            return true;
        }
        false
    }

    /// Mengakhiri notifikasi yang sudah habis waktunya. Mengembalikan `true` bila yang tampil berubah.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while let Some((_, end)) = self.current {
            if end > now {
                break;
            }
            self.current = None;
            self.advance(now);
            changed = true;
        }
        changed
    }

    /// Menahan notifikasi yang sedang tampil sampai paling cepat `until` (misalnya selama kursor di atasnya).
    pub fn extend(&mut self, until: Instant) {
        if let Some((_, end)) = &mut self.current {
            *end = (*end).max(until);
        }
    }

    /// Menutup notifikasi yang sedang tampil (diklik). Mengembalikan notifikasi itu.
    pub fn dismiss(&mut self, now: Instant) -> Option<Notice> {
        let (notice, _) = self.current.take()?;
        self.advance(now);
        Some(notice)
    }

    fn advance(&mut self, now: Instant) {
        self.current = self.waiting.pop_front().map(|n| {
            let end = now + n.duration();
            (n, end)
        });
    }
}

/// Batas baterai laptop.
#[derive(Clone, Copy, Debug)]
pub struct BatteryOptions {
    pub low_percent: u8,
    pub critical_percent: u8,
    /// Peringatan baru boleh muncul lagi setelah baterai dicas di atas batas ini.
    pub rearm_percent: u8,
}

impl Default for BatteryOptions {
    fn default() -> Self {
        Self {
            low_percent: 20,
            critical_percent: 10,
            rearm_percent: 30,
        }
    }
}

/// Mengubah bacaan baterai laptop menjadi notifikasi. Setiap peringatan hanya muncul sekali
/// sampai baterai dicas lagi di atas `rearm_percent`.
#[derive(Default)]
pub struct BatteryWatch {
    pub options: BatteryOptions,
    last: Option<(u8, bool)>,
    low_warned: bool,
    critical_warned: bool,
}

impl BatteryWatch {
    pub fn update(&mut self, percent: u8, plugged: bool) -> Vec<Notice> {
        let mut notices = Vec::new();
        if let Some((_, was_plugged)) = self.last
            && was_plugged != plugged
        {
            notices.push(Notice::Charger { plugged, percent });
        }
        self.last = Some((percent, plugged));

        if percent >= self.options.rearm_percent {
            self.low_warned = false;
            self.critical_warned = false;
        }
        if !plugged {
            if percent <= self.options.critical_percent && !self.critical_warned {
                self.critical_warned = true;
                self.low_warned = true;
                notices.push(Notice::BatteryCritical { percent });
            } else if percent <= self.options.low_percent && !self.low_warned {
                self.low_warned = true;
                notices.push(Notice::BatteryLow { percent });
            }
        }
        notices
    }
}

/// Lewat dari ini, waktu sholat tidak diumumkan lagi (misalnya laptop baru bangun dari sleep).
pub const PRAYER_LATE_LIMIT: chrono::Duration = chrono::Duration::minutes(5);

/// Waktu sholat yang baru saja masuk dan belum diumumkan, bila ada.
pub fn due_prayer(
    times: &[PrayerTime],
    now: NaiveDateTime,
    announced: Option<NaiveDateTime>,
) -> Option<Notice> {
    times
        .iter()
        .rev()
        .find(|t| t.name.is_prayer() && t.time <= now)
        .filter(|t| now - t.time < PRAYER_LATE_LIMIT && announced != Some(t.time))
        .map(|t| Notice::Prayer {
            name: t.name,
            time: t.time,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn queue_shows_one_at_a_time() {
        let t = Instant::now();
        let mut q = NoticeQueue::default();
        assert!(q.push(Notice::BatteryLow { percent: 20 }, t));
        assert!(!q.push(
            Notice::Charger {
                plugged: true,
                percent: 20
            },
            t
        ));
        assert_eq!(q.next_deadline(), Some(t + Duration::from_secs(6)));
        assert!(!q.tick(t + Duration::from_secs(5)));
        assert!(q.tick(t + Duration::from_secs(6)));
        assert_eq!(
            q.current(),
            Some(&Notice::Charger {
                plugged: true,
                percent: 20
            })
        );
        assert!(q.tick(t + Duration::from_secs(10)));
        assert_eq!(q.current(), None);
        assert_eq!(q.next_deadline(), None);
    }

    #[test]
    fn hover_holds_and_click_dismisses() {
        let t = Instant::now();
        let mut q = NoticeQueue::default();
        q.push(Notice::BatteryLow { percent: 20 }, t);
        q.extend(t + Duration::from_secs(30));
        assert!(!q.tick(t + Duration::from_secs(10)), "held while hovered");
        q.extend(t + Duration::from_secs(1));
        assert_eq!(
            q.next_deadline(),
            Some(t + Duration::from_secs(30)),
            "extend never shortens"
        );
        assert_eq!(q.dismiss(t), Some(Notice::BatteryLow { percent: 20 }));
        assert_eq!(q.current(), None);
        assert_eq!(q.dismiss(t), None);
    }

    #[test]
    fn battery_warns_once_until_recharged() {
        let mut w = BatteryWatch::default();
        assert!(w.update(50, false).is_empty());
        assert_eq!(
            w.update(20, false),
            vec![Notice::BatteryLow { percent: 20 }]
        );
        assert!(w.update(18, false).is_empty());
        assert_eq!(
            w.update(10, false),
            vec![Notice::BatteryCritical { percent: 10 }]
        );
        assert!(w.update(9, false).is_empty());
        assert_eq!(
            w.update(9, true),
            vec![Notice::Charger {
                plugged: true,
                percent: 9
            }]
        );
        w.update(25, true);
        assert_eq!(
            w.update(25, false),
            vec![Notice::Charger {
                plugged: false,
                percent: 25
            }]
        );
        assert!(
            w.update(20, false).is_empty(),
            "not recharged above 30% yet"
        );
        w.update(35, true);
        w.update(35, false);
        assert_eq!(
            w.update(19, false),
            vec![Notice::BatteryLow { percent: 19 }]
        );
    }

    #[test]
    fn first_reading_is_not_a_charger_change() {
        let mut w = BatteryWatch::default();
        assert!(w.update(60, true).is_empty());
    }

    #[test]
    fn prayer_is_announced_once_and_not_when_late() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let at = |h, m| day.and_hms_opt(h, m, 0).unwrap();
        let times = vec![
            PrayerTime {
                name: PrayerName::Terbit,
                time: at(6, 6),
            },
            PrayerTime {
                name: PrayerName::Dzuhur,
                time: at(12, 21),
            },
            PrayerTime {
                name: PrayerName::Ashar,
                time: at(15, 47),
            },
        ];
        assert_eq!(due_prayer(&times, at(12, 20), None), None);
        let notice = due_prayer(&times, at(12, 22), None);
        assert_eq!(
            notice,
            Some(Notice::Prayer {
                name: PrayerName::Dzuhur,
                time: at(12, 21)
            })
        );
        assert_eq!(due_prayer(&times, at(12, 23), Some(at(12, 21))), None);
        assert_eq!(
            due_prayer(&times, at(12, 30), None),
            None,
            "more than 5 minutes late"
        );
        assert_eq!(
            due_prayer(&times, at(6, 7), None),
            None,
            "Terbit is not a prayer"
        );
    }
}
