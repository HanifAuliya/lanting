//! Cuaca dari Open-Meteo (gratis, tanpa API key).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use serde::Deserialize;

use crate::clock::Clock;
use crate::http::{HttpError, HttpGet, get_json};
use crate::lang::Lang;
use crate::location::{GeoLocation, LocationService};

/// Jenis cuaca untuk memilih ikon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherKind {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunderstorm,
}

impl WeatherKind {
    /// Jenis cuaca dari kode WMO yang dipakai Open-Meteo.
    pub fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Clear,
            1 | 2 => Self::PartlyCloudy,
            45 | 48 => Self::Fog,
            51..=57 => Self::Drizzle,
            61..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95.. => Self::Thunderstorm,
            _ => Self::Cloudy,
        }
    }
}

/// Nama cuaca dari kode WMO, dalam bahasa yang dipilih.
pub fn describe(code: i32, lang: Lang) -> &'static str {
    match code {
        0 => lang.pick("Cerah", "Clear"),
        1 => lang.pick("Cerah berawan", "Mostly clear"),
        2 => lang.pick("Berawan sebagian", "Partly cloudy"),
        45 | 48 => lang.pick("Berkabut", "Foggy"),
        51..=57 => lang.pick("Gerimis", "Drizzle"),
        61 | 80 => lang.pick("Hujan ringan", "Light rain"),
        63 | 81 => lang.pick("Hujan", "Rain"),
        65 | 82 => lang.pick("Hujan lebat", "Heavy rain"),
        66 | 67 => lang.pick("Hujan es", "Freezing rain"),
        71..=77 | 85 | 86 => lang.pick("Salju", "Snow"),
        95.. => lang.pick("Badai petir", "Thunderstorm"),
        _ => lang.pick("Berawan", "Cloudy"),
    }
}

/// Cuaca saat ini di lokasi pengguna.
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherReport {
    pub place: String,
    pub temperature_c: f64,
    pub code: i32,
    pub max_c: Option<f64>,
    pub min_c: Option<f64>,
    /// Suhu yang terasa (dengan kelembapan dan angin).
    pub feels_like_c: Option<f64>,
    /// Kelembapan udara dalam persen.
    pub humidity: Option<i32>,
    pub wind_kmh: Option<f64>,
    /// Siang (matahari di atas ufuk) atau malam; untuk ikon dan warna kartu.
    pub is_day: bool,
    /// Beberapa jam ke depan, mulai jam berikutnya.
    pub hourly: Vec<HourlyWeather>,
}

impl WeatherReport {
    pub fn kind(&self) -> WeatherKind {
        WeatherKind::from_code(self.code)
    }
}

/// Perkiraan satu jam. `time` adalah jam lokal di lokasi cuaca.
#[derive(Debug, Clone, PartialEq)]
pub struct HourlyWeather {
    pub time: NaiveDateTime,
    pub temperature_c: f64,
    pub code: i32,
    pub is_day: bool,
}

/// Cuaca dianggap masih segar selama ini.
pub const FRESH_FOR: Duration = Duration::from_secs(30 * 60);

/// Cuaca untuk lokasi dari [`LocationService`]. Tidak ada timer: data diambil saat diminta
/// (misalnya saat halaman Cuaca dibuka) dan dipakai ulang selama masih segar.
pub struct WeatherService<H, C> {
    http: H,
    clock: C,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    report: Option<WeatherReport>,
    location: Option<GeoLocation>,
    fetched_at: Option<Instant>,
}

#[derive(Deserialize)]
struct Forecast {
    current: Option<Current>,
    hourly: Option<Hourly>,
    daily: Option<Daily>,
}

#[derive(Deserialize)]
struct Current {
    time: Option<String>,
    temperature_2m: f64,
    weather_code: i32,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<i32>,
    wind_speed_10m: Option<f64>,
    #[serde(default = "one")]
    is_day: i32,
}

fn one() -> i32 {
    1
}

#[derive(Deserialize)]
struct Hourly {
    time: Option<Vec<String>>,
    temperature_2m: Option<Vec<Option<f64>>>,
    weather_code: Option<Vec<Option<i32>>>,
    is_day: Option<Vec<i32>>,
}

#[derive(Deserialize)]
struct Daily {
    temperature_2m_max: Option<Vec<Option<f64>>>,
    temperature_2m_min: Option<Vec<Option<f64>>>,
}

impl<H: HttpGet, C: Clock> WeatherService<H, C> {
    pub fn new(http: H, clock: C) -> Self {
        Self {
            http,
            clock,
            state: Mutex::default(),
        }
    }

    /// Cuaca terakhir yang diketahui, walau mungkin sudah tidak segar.
    pub fn latest(&self) -> Option<WeatherReport> {
        self.state.lock().unwrap().report.clone()
    }

    /// Cuaca saat ini. Memakai data tersimpan bila belum lewat [`FRESH_FOR`] dan kotanya sama.
    /// Bila gagal (tidak ada internet), mengembalikan data lama bila ada; error diteruskan bila belum pernah berhasil.
    pub fn get<LH: HttpGet, LC: Clock>(
        &self,
        location: &LocationService<LH, LC>,
    ) -> Result<WeatherReport, HttpError> {
        let mut state = self.state.lock().unwrap();
        let now = self.clock.now();

        // Kota yang dipilih di Pengaturan langsung berlaku, walau cuaca lama masih segar.
        if let (Some(report), Some(at)) = (&state.report, state.fetched_at)
            && now.duration_since(at) < FRESH_FOR
            && state.location == location.current()
        {
            return Ok(report.clone());
        }

        let fetched = location
            .get()
            .and_then(|place| Ok((self.fetch(&place)?, place)));
        match fetched {
            Ok((report, place)) => {
                state.report = Some(report.clone());
                state.location = Some(place);
                state.fetched_at = Some(now);
                Ok(report)
            }
            // Tetap tampilkan data lama daripada kosong; dicoba lagi saat dibuka berikutnya.
            Err(error) => state.report.clone().ok_or(error),
        }
    }

    fn fetch(&self, location: &GeoLocation) -> Result<WeatherReport, HttpError> {
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?{}\
             &current=temperature_2m,weather_code,apparent_temperature,relative_humidity_2m,wind_speed_10m,is_day\
             &hourly=temperature_2m,weather_code,is_day&forecast_hours=7\
             &daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1",
            location.coordinates()
        );
        let forecast: Forecast = get_json(&self.http, &url, &[])?;
        let current = forecast
            .current
            .ok_or_else(|| HttpError::Parse("tanpa cuaca saat ini".into()))?;
        let first =
            |values: Option<Vec<Option<f64>>>| values.and_then(|v| v.into_iter().next().flatten());
        let (max_c, min_c) = match forecast.daily {
            Some(daily) => (
                first(daily.temperature_2m_max),
                first(daily.temperature_2m_min),
            ),
            None => (None, None),
        };

        Ok(WeatherReport {
            place: location.place.clone(),
            temperature_c: current.temperature_2m,
            code: current.weather_code,
            max_c,
            min_c,
            feels_like_c: current.apparent_temperature,
            humidity: current.relative_humidity_2m,
            wind_kmh: current.wind_speed_10m,
            is_day: current.is_day != 0,
            hourly: hours(forecast.hourly, current.time.as_deref()),
        })
    }
}

/// Jam-jam setelah jam sekarang (jam pertama dari Open-Meteo adalah jam yang sedang berjalan).
fn hours(hourly: Option<Hourly>, now: Option<&str>) -> Vec<HourlyWeather> {
    let Some(Hourly {
        time: Some(times),
        temperature_2m: Some(temps),
        weather_code: Some(codes),
        is_day,
    }) = hourly
    else {
        return Vec::new();
    };
    let current = now.and_then(parse_time);
    let is_day = is_day.unwrap_or_default();

    times
        .iter()
        .zip(temps)
        .zip(codes)
        .enumerate()
        .filter_map(|(i, ((time, temperature), code))| {
            let time = parse_time(time)?;
            (current.is_none_or(|c| time > c)).then_some(HourlyWeather {
                time,
                temperature_c: temperature?,
                code: code?,
                is_day: is_day.get(i).is_none_or(|d| *d != 0),
            })
        })
        .collect()
}

/// Open-Meteo menulis jam seperti "2026-12-17T08:00".
fn parse_time(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::fake::FakeClock;
    use crate::http::fake::FakeHttp;

    const IP_JSON: &str = r#"{ "success": true, "city": "Banjarmasin", "country": "Indonesia", "latitude": -3.32, "longitude": 114.59 }"#;
    const FORECAST_JSON: &str = r#"{ "current": { "time": "2026-11-02T14:00", "temperature_2m": 31.4, "weather_code": 2 },
        "daily": { "temperature_2m_max": [33.0], "temperature_2m_min": [24.5] } }"#;

    struct Setup {
        http: FakeHttp,
        clock: FakeClock,
    }

    impl Setup {
        fn new() -> Self {
            let http = FakeHttp::default();
            http.reply("ipwho.is", IP_JSON);
            http.reply("open-meteo", FORECAST_JSON);
            Self {
                http,
                clock: FakeClock::default(),
            }
        }

        fn services(
            &self,
        ) -> (
            LocationService<&FakeHttp, &FakeClock>,
            WeatherService<&FakeHttp, &FakeClock>,
        ) {
            (
                LocationService::new(&self.http, &self.clock, None, None),
                WeatherService::new(&self.http, &self.clock),
            )
        }
    }

    #[test]
    fn weather_is_read_for_the_location_of_the_ip() {
        let setup = Setup::new();
        let (location, weather) = setup.services();

        let report = weather.get(&location).unwrap();

        assert_eq!(report.place, "Banjarmasin");
        assert_eq!(report.temperature_c, 31.4);
        assert_eq!(report.kind(), WeatherKind::PartlyCloudy);
        assert_eq!((report.max_c, report.min_c), (Some(33.0), Some(24.5)));
        assert_eq!(setup.http.count("latitude=-3.32&longitude=114.59"), 1);
    }

    #[test]
    fn details_and_the_next_hours_are_read() {
        let setup = Setup::new();
        setup.http.reply(
            "open-meteo",
            r#"{ "current": { "time": "2026-11-02T14:00", "temperature_2m": 31, "weather_code": 63,
                    "apparent_temperature": 36.2, "relative_humidity_2m": 78, "wind_speed_10m": 9.5, "is_day": 1 },
                 "hourly": { "time": ["2026-11-02T14:00", "2026-11-02T15:00", "2026-11-02T19:00"],
                    "temperature_2m": [31, 30.5, 27], "weather_code": [63, 61, 3], "is_day": [1, 1, 0] } }"#,
        );
        let (location, weather) = setup.services();

        let report = weather.get(&location).unwrap();

        assert_eq!(report.feels_like_c, Some(36.2));
        assert_eq!(report.humidity, Some(78));
        assert_eq!(report.wind_kmh, Some(9.5));
        let hours: Vec<_> = report
            .hourly
            .iter()
            .map(|h| (h.time.format("%H").to_string(), h.code, h.is_day))
            .collect();
        assert_eq!(
            hours,
            [("15".to_string(), 61, true), ("19".to_string(), 3, false)]
        );
    }

    #[test]
    fn fresh_weather_is_reused_without_new_requests() {
        let setup = Setup::new();
        let (location, weather) = setup.services();

        weather.get(&location).unwrap();
        setup.clock.advance(Duration::from_secs(29 * 60));
        weather.get(&location).unwrap();
        assert_eq!(setup.http.count("open-meteo"), 1);

        setup.clock.advance(Duration::from_secs(2 * 60));
        weather.get(&location).unwrap();
        assert_eq!(setup.http.count("open-meteo"), 2);
    }

    #[test]
    fn choosing_another_city_fetches_again() {
        let setup = Setup::new();
        let (location, weather) = setup.services();
        weather.get(&location).unwrap();

        location.set_chosen(Some(GeoLocation {
            place: "Jakarta".into(),
            latitude: -6.2,
            longitude: 106.8,
            time_zone: None,
        }));

        assert_eq!(weather.get(&location).unwrap().place, "Jakarta");
        assert_eq!(setup.http.count("open-meteo"), 2);
    }

    #[test]
    fn old_weather_is_kept_when_offline() {
        let setup = Setup::new();
        let (location, weather) = setup.services();
        weather.get(&location).unwrap();

        setup
            .http
            .fail("open-meteo", HttpError::Network("offline".into()));
        setup.clock.advance(Duration::from_secs(60 * 60));

        assert_eq!(weather.get(&location).unwrap().temperature_c, 31.4);
    }

    #[test]
    fn first_failure_is_reported_to_the_caller() {
        let setup = Setup::new();
        setup
            .http
            .fail("open-meteo", HttpError::Network("offline".into()));
        let (location, weather) = setup.services();

        assert!(weather.get(&location).is_err());
    }

    #[test]
    fn weather_codes_are_translated() {
        let cases = [
            (0, WeatherKind::Clear, "Cerah"),
            (2, WeatherKind::PartlyCloudy, "Berawan sebagian"),
            (45, WeatherKind::Fog, "Berkabut"),
            (53, WeatherKind::Drizzle, "Gerimis"),
            (81, WeatherKind::Rain, "Hujan"),
            (95, WeatherKind::Thunderstorm, "Badai petir"),
        ];
        for (code, kind, text) in cases {
            assert_eq!(WeatherKind::from_code(code), kind);
            assert_eq!(describe(code, Lang::Indonesian), text);
        }
        assert_eq!(describe(95, Lang::English), "Thunderstorm");
    }
}
