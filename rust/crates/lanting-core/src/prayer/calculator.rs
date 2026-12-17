use chrono::{Days, NaiveDate, NaiveDateTime, TimeDelta};

/// Waktu-waktu dalam jadwal sholat harian, berurutan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrayerName {
    Imsak,
    Subuh,
    Terbit,
    Dzuhur,
    Ashar,
    Maghrib,
    Isya,
}

impl PrayerName {
    /// Waktu sholat wajib (bukan Imsak atau Terbit); hanya ini yang diberi notifikasi.
    pub fn is_prayer(self) -> bool {
        !matches!(self, Self::Imsak | Self::Terbit)
    }
}

/// Satu waktu di jadwal, dalam jam lokal lokasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrayerTime {
    pub name: PrayerName,
    pub time: NaiveDateTime,
}

const FAJR_ANGLE: f64 = 20.0;
const ISHA_ANGLE: f64 = 18.0;

// Matahari terbit/terbenam: piringan atas menyentuh ufuk, ditambah pembiasan cahaya.
const RISE_SET_ANGLE: f64 = 0.833;

// Ihtiyat dalam menit, mengikuti jadwal Kemenag (dicocokkan di tes dengan jadwal resmi).
const IHTIYAT: f64 = 2.0;
const DZUHUR_IHTIYAT: f64 = 3.0;
const IMSAK_BEFORE_SUBUH_MINUTES: i64 = 10;

/// Jadwal satu hari dengan kriteria Kementerian Agama RI:
/// Subuh saat matahari 20° di bawah ufuk, Isya 18°, Ashar saat bayangan = tinggi benda + bayangan tengah hari (Syafi'i),
/// ditambah ihtiyat (waktu pengaman) lalu dibulatkan ke atas per menit. Imsak 10 menit sebelum Subuh.
/// Rumus posisi matahari dari praytimes.org (cukup akurat sampai kurang dari satu menit).
///
/// `utc_offset_hours`: selisih zona waktu lokasi dari UTC (WIB 7, WITA 8, WIT 9).
pub fn prayer_times(
    date: NaiveDate,
    latitude: f64,
    longitude: f64,
    utc_offset_hours: f64,
) -> [PrayerTime; 7] {
    let jd = julian_day(date) - longitude / (15.0 * 24.0);
    let zone = utc_offset_hours - longitude / 15.0;

    let noon = mid_day(jd, 12.0);
    let dzuhur = noon + zone;
    let subuh = noon - sun_angle_time(jd, latitude, FAJR_ANGLE, 5.0) + zone;
    let terbit = noon - sun_angle_time(jd, latitude, RISE_SET_ANGLE, 6.0) + zone;
    let ashar = noon + asr_time(jd, latitude, 13.0) + zone;
    let maghrib = noon + sun_angle_time(jd, latitude, RISE_SET_ANGLE, 18.0) + zone;
    let isya = noon + sun_angle_time(jd, latitude, ISHA_ANGLE, 18.0) + zone;

    let day = date
        .and_hms_opt(0, 0, 0)
        .expect("tengah malam selalu valid");
    let subuh_time = round_up(day, subuh, IHTIYAT);
    let at = |name, time| PrayerTime { name, time };
    [
        at(
            PrayerName::Imsak,
            subuh_time - TimeDelta::minutes(IMSAK_BEFORE_SUBUH_MINUTES),
        ),
        at(PrayerName::Subuh, subuh_time),
        at(PrayerName::Terbit, round_down(day, terbit, -IHTIYAT)),
        at(PrayerName::Dzuhur, round_up(day, dzuhur, DZUHUR_IHTIYAT)),
        at(PrayerName::Ashar, round_up(day, ashar, IHTIYAT)),
        at(PrayerName::Maghrib, round_up(day, maghrib, IHTIYAT)),
        at(PrayerName::Isya, round_up(day, isya, IHTIYAT)),
    ]
}

/// Waktu sholat wajib berikutnya setelah `now` (bisa Subuh besok). `now` dalam jam lokal lokasi.
pub fn next_prayer(
    now: NaiveDateTime,
    latitude: f64,
    longitude: f64,
    utc_offset_hours: f64,
) -> PrayerTime {
    let today = now.date();
    [today, today + Days::new(1)]
        .into_iter()
        .flat_map(|day| prayer_times(day, latitude, longitude, utc_offset_hours))
        .find(|t| t.name.is_prayer() && t.time > now)
        .expect("selalu ada waktu sholat dalam dua hari")
}

fn round_up(day: NaiveDateTime, hours: f64, minutes: f64) -> NaiveDateTime {
    day + TimeDelta::minutes((hours * 60.0 + minutes - 1e-9).ceil() as i64)
}

fn round_down(day: NaiveDateTime, hours: f64, minutes: f64) -> NaiveDateTime {
    day + TimeDelta::minutes((hours * 60.0 + minutes).floor() as i64)
}

fn julian_day(date: NaiveDate) -> f64 {
    use chrono::Datelike;
    let (year, month) = if date.month() <= 2 {
        (date.year() - 1, date.month() + 12)
    } else {
        (date.year(), date.month())
    };
    let (year, month) = (f64::from(year), f64::from(month));
    let a = (year / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (year + 4716.0)).floor()
        + (30.6001 * (month + 1.0)).floor()
        + f64::from(date.day())
        + b
        - 1524.5
}

/// Deklinasi matahari dan equation of time (jam) pada hari Julian tertentu.
fn sun_position(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.0;
    let g = fix_angle(357.529 + 0.98560028 * d);
    let q = fix_angle(280.459 + 0.98564736 * d);
    let l = fix_angle(q + 1.915 * sin(g) + 0.020 * sin(2.0 * g));
    let e = 23.439 - 0.00000036 * d;
    let ra = atan2(cos(e) * sin(l), cos(l)) / 15.0;
    let eqt = q / 15.0 - fix_hour(ra);
    let declination = asin(sin(e) * sin(l));
    (declination, eqt)
}

/// Tengah hari matahari (jam, sebelum koreksi zona). `hour_guess`: perkiraan jam untuk posisi matahari.
fn mid_day(jd: f64, hour_guess: f64) -> f64 {
    fix_hour(12.0 - sun_position(jd + hour_guess / 24.0).1)
}

/// Selisih jam dari tengah hari sampai matahari berada di sudut tertentu di bawah ufuk.
fn sun_angle_time(jd: f64, latitude: f64, angle: f64, hour_guess: f64) -> f64 {
    let declination = sun_position(jd + hour_guess / 24.0).0;
    let cos_value =
        (-sin(angle) - sin(declination) * sin(latitude)) / (cos(declination) * cos(latitude));
    acos(cos_value.clamp(-1.0, 1.0)) / 15.0
}

/// Ashar (Syafi'i): bayangan = 1 x tinggi benda + bayangan saat tengah hari.
fn asr_time(jd: f64, latitude: f64, hour_guess: f64) -> f64 {
    let declination = sun_position(jd + hour_guess / 24.0).0;
    let angle = -acot(1.0 + tan((latitude - declination).abs()));
    sun_angle_time(jd, latitude, angle, hour_guess)
}

// Fungsi trigonometri dalam derajat, seperti rumus praytimes.org.
fn sin(d: f64) -> f64 {
    d.to_radians().sin()
}
fn cos(d: f64) -> f64 {
    d.to_radians().cos()
}
fn tan(d: f64) -> f64 {
    d.to_radians().tan()
}
fn asin(x: f64) -> f64 {
    x.asin().to_degrees()
}
fn acos(x: f64) -> f64 {
    x.acos().to_degrees()
}
fn atan2(y: f64, x: f64) -> f64 {
    y.atan2(x).to_degrees()
}
fn acot(x: f64) -> f64 {
    (1.0 / x).atan().to_degrees()
}
fn fix_angle(a: f64) -> f64 {
    a - 360.0 * (a / 360.0).floor()
}
fn fix_hour(h: f64) -> f64 {
    h - 24.0 * (h / 24.0).floor()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveTime;

    use super::*;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    /// Jadwal resmi Kemenag (lewat api.myquran.com), urutan: imsak, subuh, terbit, dzuhur, ashar, maghrib, isya.
    #[test]
    fn matches_kemenag_schedule_within_one_minute() {
        let cases = [
            (
                "Jakarta",
                -6.1754,
                106.8272,
                7.0,
                "2026-11-02",
                "03:58 04:08 05:23 11:40 14:55 17:49 19:01",
            ),
            (
                "Jakarta",
                -6.1754,
                106.8272,
                7.0,
                "2026-06-21",
                "04:30 04:40 05:58 11:58 15:19 17:51 19:05",
            ),
            (
                "Makassar",
                -5.1477,
                119.4327,
                8.0,
                "2026-11-02",
                "04:09 04:19 05:34 11:49 15:06 17:58 19:09",
            ),
            (
                "Surabaya",
                -7.2575,
                112.7521,
                7.0,
                "2026-11-02",
                "03:33 03:43 04:58 11:16 14:31 17:27 18:39",
            ),
        ];

        for (city, lat, lon, zone, day, expected) in cases {
            let times = prayer_times(date(day), lat, lon, zone);
            for (time, official) in times.iter().zip(expected.split(' ')) {
                let official = NaiveTime::parse_from_str(official, "%H:%M").unwrap();
                let diff = (time.time.time() - official).num_minutes().abs();
                assert!(
                    diff <= 1,
                    "{city} {day} {:?}: {}, Kemenag {official}",
                    time.name,
                    time.time.time()
                );
            }
        }
    }

    #[test]
    fn next_skips_imsak_and_sunrise_and_rolls_over_to_tomorrow() {
        let at = |h| date("2026-11-02").and_hms_opt(h, 0, 0).unwrap();

        let morning = next_prayer(at(5), -6.1754, 106.8272, 7.0);
        let night = next_prayer(at(21), -6.1754, 106.8272, 7.0);

        assert_eq!(morning.name, PrayerName::Dzuhur);
        assert_eq!(night.name, PrayerName::Subuh);
        assert_eq!(night.time.date(), date("2026-11-03"));
    }
}
