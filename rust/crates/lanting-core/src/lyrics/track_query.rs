use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

/// Judul dan artis yang sudah dibersihkan untuk mencari lirik.
/// Video YouTube sering berjudul "Artis - Judul (Official Video)" dengan artis "ArtisVEVO" atau "Artis - Topic";
/// bentuk seperti itu tidak akan ketemu di LRCLIB kalau tidak dirapikan dulu.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrackQuery {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
}

// "OliviaRodrigoVEVO", "Skinnyfabs - Topic", "Artis Official".
static CHANNEL_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\s*-\s*Topic|VEVO|\s+Official)$").unwrap());

// "(Official Video)", "[Lyric Video]", "(Audio)", "(Visualizer)", "(MV)", "| Official Video", dan sejenisnya.
static VIDEO_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*([\(\[][^\)\]]*\b(official|video|lyrics?|audio|visuali[sz]er|mv|hd|4k|remaster(ed)?)\b[^\)\]]*[\)\]]|\|.*$)").unwrap()
});

impl TrackQuery {
    /// `None` bila judul atau artis kosong setelah dibersihkan (tidak bisa dicari).
    pub fn new(title: &str, artist: &str, album: &str, duration: Option<Duration>) -> Option<Self> {
        let mut artist = CHANNEL_SUFFIX.replace(artist.trim(), "").trim().to_owned();
        let mut title = title.trim().to_owned();

        // "Artis - Judul": pakai bagian kiri sebagai artis bila cocok dengan nama channel atau artis kosong.
        if let Some(dash) = title.find(" - ").filter(|&i| i > 0) {
            let left = title[..dash].trim();
            if artist.is_empty() || squash(left) == squash(&artist) {
                artist = left.to_owned();
                title = title[dash + 3..].trim().to_owned();
            }
        }

        let title = VIDEO_TAG.replace_all(&title, "").trim().to_owned();
        if title.is_empty() || artist.is_empty() {
            return None;
        }
        Some(Self {
            title,
            artist,
            album: album.trim().to_owned(),
            duration,
        })
    }

    /// Teks untuk pencarian bebas, dipakai bila pencarian judul + artis tidak menemukan apa-apa.
    /// Video dari channel label ("Artis - Judul" oleh "HITS Records") masih menyimpan nama artis di judul;
    /// di situ channelnya diabaikan.
    pub fn search_text(&self) -> String {
        if self.title.contains(" - ") {
            self.title
                .split(" - ")
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            format!("{} {}", self.artist, self.title)
        }
    }
}

/// Huruf dan angka saja, huruf kecil: "Olivia Rodrigo" dan "OliviaRodrigo" menjadi sama.
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_titles_are_cleaned_for_search() {
        let cases = [
            ("happier", "Olivia Rodrigo", "happier", "Olivia Rodrigo"),
            (
                "Olivia Rodrigo - happier (Lyric Video)",
                "OliviaRodrigoVEVO",
                "happier",
                "Olivia Rodrigo",
            ),
            (
                "Alex Crichton - What If I Call",
                "Alex Crichton",
                "What If I Call",
                "Alex Crichton",
            ),
            ("happy", "Skinnyfabs - Topic", "happy", "Skinnyfabs"),
            ("blue (official video)", "yung kai", "blue", "yung kai"),
            (
                "Someone Like You [Official Music Video]",
                "Adele",
                "Someone Like You",
                "Adele",
            ),
            (
                "Lagu - Bagian Dua",
                "Band Lain",
                "Lagu - Bagian Dua",
                "Band Lain",
            ),
            ("Artis - Judul | Official Video", "", "Judul", "Artis"),
        ];
        for (title, artist, expected_title, expected_artist) in cases {
            let query = TrackQuery::new(title, artist, "", None).unwrap();
            assert_eq!(
                (query.title.as_str(), query.artist.as_str()),
                (expected_title, expected_artist),
                "{title}"
            );
        }
    }

    #[test]
    fn free_text_search_ignores_label_channels() {
        let label = TrackQuery::new(
            "ANDMESH  - ANUGERAH TERINDAH (OFFICIAL MUSIC VIDEO)",
            "HITS Records",
            "",
            None,
        );
        let normal = TrackQuery::new("happier", "Olivia Rodrigo", "", None);

        assert_eq!(label.unwrap().search_text(), "ANDMESH ANUGERAH TERINDAH");
        assert_eq!(normal.unwrap().search_text(), "Olivia Rodrigo happier");
    }

    #[test]
    fn track_without_artist_or_title_cannot_be_searched() {
        assert!(TrackQuery::new("Judul tanpa artis", "", "", None).is_none());
        assert!(TrackQuery::new(" ", "Artis", "", None).is_none());
    }
}
