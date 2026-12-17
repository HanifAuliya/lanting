//! Coba semua layanan internet sungguhan: `cargo run -p lanting-core --example live`.
//! Bukan tes otomatis, karena hasilnya bergantung pada internet dan server luar.

use lanting_core::clock::SystemClock;
use lanting_core::http::UreqClient;
use lanting_core::lang::Lang;
use lanting_core::location::LocationService;
use lanting_core::lyrics::{
    FallbackLyricsProvider, LrcLibClient, LyricsProvider, NetEaseClient, TrackQuery,
};
use lanting_core::update::{Version, find_newer};
use lanting_core::weather::{WeatherService, describe};
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let http = Arc::new(UreqClient::new(env!("CARGO_PKG_VERSION")));

    let lyrics = FallbackLyricsProvider::new(vec![
        Box::new(LrcLibClient::new(Arc::clone(&http))),
        Box::new(NetEaseClient::new(Arc::clone(&http))),
    ]);
    let query = TrackQuery::new(
        "Olivia Rodrigo - happier (Lyric Video)",
        "OliviaRodrigoVEVO",
        "",
        Some(Duration::from_secs(176)),
    );
    match lyrics.find(&query.unwrap()) {
        Ok(Some(found)) => println!(
            "Lirik: {} baris, pertama \"{}\"",
            found.lines().len(),
            found.lines()[0].text
        ),
        other => println!("Lirik: {other:?}"),
    }

    let location = LocationService::new(Arc::clone(&http), SystemClock, None, None);
    match location.search("Banjarmasin", Lang::Indonesian) {
        Ok(places) => println!(
            "Cari kota: {:?}",
            places.iter().map(|p| &p.place).collect::<Vec<_>>()
        ),
        Err(e) => println!("Cari kota gagal: {e}"),
    }

    let weather = WeatherService::new(Arc::clone(&http), SystemClock);
    match weather.get(&location) {
        Ok(r) => println!(
            "Cuaca: {} {:.0}° {} ({} jam ke depan)",
            r.place,
            r.temperature_c,
            describe(r.code, Lang::Indonesian),
            r.hourly.len()
        ),
        Err(e) => println!("Cuaca gagal: {e}"),
    }

    match find_newer(http.as_ref(), Version::new(0, 1, 0)) {
        Ok(Some(r)) => println!(
            "Rilis terbaru: {} (installer: {})",
            r.version,
            r.installer_url.is_some()
        ),
        other => println!("Rilis: {other:?}"),
    }
}
