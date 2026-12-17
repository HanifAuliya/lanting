//! Logika Lanting tanpa UI. Tidak boleh bergantung pada Slint atau API Windows,
//! supaya semuanya bisa dites dengan `cargo test` di mesin mana pun.

pub mod clock;
pub mod face;
pub mod http;
pub mod island;
pub mod lang;
pub mod location;
pub mod lyrics;
pub mod media;
pub mod notice;
pub mod prayer;
pub mod update;
pub mod weather;
