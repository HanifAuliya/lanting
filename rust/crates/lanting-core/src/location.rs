//! Lokasi untuk cuaca dan jadwal sholat.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::clock::Clock;
use crate::http::{HttpError, HttpGet, encode, get_json};
use crate::lang::Lang;

/// Sebuah lokasi. `time_zone` adalah zona IANA ("Asia/Makassar"), atau `None` bila tidak diketahui.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoLocation {
    pub place: String,
    pub latitude: f64,
    pub longitude: f64,
    pub time_zone: Option<String>,
}

impl GeoLocation {
    /// Koordinat untuk URL, selalu dengan titik desimal dan paling banyak 4 angka di belakang koma.
    pub fn coordinates(&self) -> String {
        format!(
            "latitude={}&longitude={}",
            round4(self.latitude),
            round4(self.longitude)
        )
    }
}

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

// Lokasi dari IP jarang berubah; cukup dicari ulang sesekali.
const AUTO_FRESH_FOR: Duration = Duration::from_secs(6 * 60 * 60);

/// Menentukan lokasi pengguna: kota yang dipilih di Pengaturan, atau perkiraan dari alamat IP (ipwho.is).
/// Lokasi otomatis terakhir bisa disimpan aplikasi (lihat [`LocationService::last_auto`]), jadi jadwal sholat
/// tetap ada walau laptop sedang offline. Pencarian kota memakai geocoding Open-Meteo (gratis, tanpa API key).
pub struct LocationService<H, C> {
    http: H,
    clock: C,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    chosen: Option<GeoLocation>,
    last_auto: Option<GeoLocation>,
    fetched_at: Option<Instant>,
}

#[derive(Deserialize)]
struct IpWhoIs {
    success: bool,
    city: Option<String>,
    country: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    timezone: Option<IpTimeZone>,
}

#[derive(Deserialize)]
struct IpTimeZone {
    id: Option<String>,
}

#[derive(Deserialize)]
struct GeocodingResult {
    results: Option<Vec<GeocodingPlace>>,
}

#[derive(Deserialize)]
struct GeocodingPlace {
    name: String,
    latitude: f64,
    longitude: f64,
    timezone: Option<String>,
    country_code: Option<String>,
    country: Option<String>,
    admin1: Option<String>,
}

impl<H: HttpGet, C: Clock> LocationService<H, C> {
    /// `chosen`: kota pilihan di Pengaturan. `last_auto`: lokasi otomatis yang disimpan dari sesi sebelumnya.
    pub fn new(
        http: H,
        clock: C,
        chosen: Option<GeoLocation>,
        last_auto: Option<GeoLocation>,
    ) -> Self {
        Self {
            http,
            clock,
            state: Mutex::new(State {
                chosen,
                last_auto,
                fetched_at: None,
            }),
        }
    }

    /// Ganti kota pilihan (`None` = otomatis).
    pub fn set_chosen(&self, city: Option<GeoLocation>) {
        self.state.lock().unwrap().chosen = city;
    }

    /// Lokasi otomatis terakhir, untuk disimpan aplikasi ke pengaturan.
    pub fn last_auto(&self) -> Option<GeoLocation> {
        self.state.lock().unwrap().last_auto.clone()
    }

    /// Lokasi yang diketahui sekarang tanpa ke internet: kota pilihan, atau lokasi otomatis terakhir.
    pub fn current(&self) -> Option<GeoLocation> {
        let state = self.state.lock().unwrap();
        state.chosen.clone().or_else(|| state.last_auto.clone())
    }

    /// Lokasi saat ini. Kota pilihan langsung dipakai; lokasi otomatis dicari ulang paling sering 6 jam sekali.
    /// Bila gagal (tidak ada internet), lokasi terakhir yang dipakai; error diteruskan bila belum pernah ada.
    pub fn get(&self) -> Result<GeoLocation, HttpError> {
        let mut state = self.state.lock().unwrap();
        if let Some(city) = &state.chosen {
            return Ok(city.clone());
        }

        let now = self.clock.now();
        if let (Some(auto), Some(at)) = (&state.last_auto, state.fetched_at)
            && now.duration_since(at) < AUTO_FRESH_FOR
        {
            return Ok(auto.clone());
        }

        match self.fetch_from_ip() {
            Ok(auto) => {
                state.last_auto = Some(auto.clone());
                state.fetched_at = Some(now);
                Ok(auto)
            }
            // Pakai lokasi terakhir; dicoba lagi lain kali.
            Err(error) => state.last_auto.clone().ok_or(error),
        }
    }

    /// Cari kota berdasarkan nama, untuk dipilih di Pengaturan.
    pub fn search(&self, name: &str, lang: Lang) -> Result<Vec<GeoLocation>, HttpError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=8&language={}&format=json",
            encode(name),
            lang.code()
        );
        let result: GeocodingResult = get_json(&self.http, &url, &[])?;
        Ok(result
            .results
            .unwrap_or_default()
            .into_iter()
            .map(|r| GeoLocation {
                place: describe(&r),
                latitude: r.latitude,
                longitude: r.longitude,
                time_zone: r.timezone,
            })
            .collect())
    }

    fn fetch_from_ip(&self) -> Result<GeoLocation, HttpError> {
        let ip: IpWhoIs = get_json(
            &self.http,
            "https://ipwho.is/?fields=success,city,country,latitude,longitude,timezone",
            &[],
        )?;
        let (true, Some(latitude), Some(longitude)) = (ip.success, ip.latitude, ip.longitude)
        else {
            return Err(HttpError::Parse("lokasi dari IP tidak ditemukan".into()));
        };
        let place = ip
            .city
            .filter(|c| !c.trim().is_empty())
            .or(ip.country)
            .unwrap_or_default();
        Ok(GeoLocation {
            place,
            latitude,
            longitude,
            time_zone: ip.timezone.and_then(|t| t.id),
        })
    }
}

/// "Banjarmasin, Kalimantan Selatan" (atau negara bila bukan Indonesia).
fn describe(place: &GeocodingPlace) -> String {
    let region = if place.country_code.as_deref() == Some("ID") {
        &place.admin1
    } else {
        &place.country
    };
    match region.as_deref().map(str::trim) {
        Some(region) if !region.is_empty() => format!("{}, {region}", place.name),
        _ => place.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::fake::FakeClock;
    use crate::http::fake::FakeHttp;

    const IP_JSON: &str = r#"{ "success": true, "city": "Banjarmasin", "country": "Indonesia",
        "latitude": -3.32, "longitude": 114.59, "timezone": { "id": "Asia/Makassar" } }"#;

    fn banjarmasin() -> GeoLocation {
        GeoLocation {
            place: "Banjarmasin".into(),
            latitude: -3.32,
            longitude: 114.59,
            time_zone: Some("Asia/Makassar".into()),
        }
    }

    #[test]
    fn chosen_city_is_used_without_asking_the_internet() {
        let http = FakeHttp::default();
        let jakarta = GeoLocation {
            place: "Jakarta".into(),
            latitude: -6.2,
            longitude: 106.8,
            time_zone: None,
        };
        let service =
            LocationService::new(&http, FakeClock::default(), Some(jakarta.clone()), None);

        assert_eq!(service.get(), Ok(jakarta));
        assert_eq!(http.count(""), 0);
    }

    #[test]
    fn automatic_location_is_reused_for_six_hours() {
        let http = FakeHttp::default();
        http.reply("ipwho.is", IP_JSON);
        let clock = FakeClock::default();
        let service = LocationService::new(&http, &clock, None, None);

        service.get().unwrap();
        clock.advance(Duration::from_secs(5 * 60 * 60));
        service.get().unwrap();
        assert_eq!(http.count("ipwho.is"), 1);

        clock.advance(Duration::from_secs(2 * 60 * 60));
        service.get().unwrap();
        assert_eq!(http.count("ipwho.is"), 2);
    }

    #[test]
    fn automatic_location_is_remembered_for_offline_use() {
        let http = FakeHttp::default();
        http.reply("ipwho.is", IP_JSON);
        let first = LocationService::new(&http, FakeClock::default(), None, None);
        assert_eq!(first.get(), Ok(banjarmasin()));

        // Sesi berikutnya, tanpa internet: lokasi yang disimpan tetap dipakai.
        http.fail("ipwho.is", HttpError::Network("offline".into()));
        let next = LocationService::new(&http, FakeClock::default(), None, first.last_auto());
        assert_eq!(next.get(), Ok(banjarmasin()));
    }

    #[test]
    fn first_failure_is_reported() {
        let http = FakeHttp::default();
        http.fail("ipwho.is", HttpError::Network("offline".into()));
        let service = LocationService::new(&http, FakeClock::default(), None, None);

        assert!(service.get().is_err());
    }

    #[test]
    fn cities_are_searched_with_their_province() {
        let http = FakeHttp::default();
        http.reply(
            "geocoding",
            r#"{ "results": [
                { "name": "Banjarmasin", "latitude": -3.3, "longitude": 114.6, "timezone": "Asia/Makassar",
                  "country_code": "ID", "country": "Indonesia", "admin1": "Kalimantan Selatan" },
                { "name": "Paris", "latitude": 48.85, "longitude": 2.35, "timezone": "Europe/Paris",
                  "country_code": "FR", "country": "Prancis", "admin1": "Île-de-France" } ] }"#,
        );
        let service = LocationService::new(&http, FakeClock::default(), None, None);

        let places: Vec<_> = service
            .search("banjar", Lang::Indonesian)
            .unwrap()
            .into_iter()
            .map(|p| p.place)
            .collect();

        assert_eq!(
            places,
            ["Banjarmasin, Kalimantan Selatan", "Paris, Prancis"]
        );
        assert_eq!(http.count("name=banjar&count=8&language=id"), 1);
    }

    #[test]
    fn coordinates_use_a_dot_and_four_decimals() {
        let place = GeoLocation {
            place: String::new(),
            latitude: -3.316694,
            longitude: 114.590111,
            time_zone: None,
        };

        assert_eq!(place.coordinates(), "latitude=-3.3167&longitude=114.5901");
    }
}
