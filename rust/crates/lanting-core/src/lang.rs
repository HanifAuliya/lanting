//! Bahasa tampilan. Teks dipilih di tempat dengan [`Lang::pick`], seperti `T("Cerah", "Clear")` di versi C#.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Indonesian,
    English,
}

impl Lang {
    pub fn pick<'a>(self, indonesian: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::Indonesian => indonesian,
            Self::English => english,
        }
    }

    /// Kode bahasa untuk API (Open-Meteo geocoding).
    pub fn code(self) -> &'static str {
        self.pick("id", "en")
    }
}
