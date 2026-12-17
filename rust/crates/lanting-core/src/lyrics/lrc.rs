use std::time::Duration;

use super::{LyricLine, SyncedLyrics};

/// Membaca format LRC, misalnya `[00:12.34]Baris lirik`. Mendukung beberapa tanda waktu di satu baris
/// (`[00:12.00][01:02.00]Reff`) dan tag `[offset:+250]`.
/// Mengembalikan `None` bila tidak ada satu pun baris bertanda waktu.
pub fn parse_lrc(lrc: &str) -> Option<SyncedLyrics> {
    let mut offset_ms: i64 = 0;
    let mut lines = Vec::new();

    for raw in lrc.split('\n') {
        let line = raw.trim();
        if let Some(ms) = offset_tag(line) {
            offset_ms = ms;
            continue;
        }

        let mut rest = line;
        let mut times = Vec::new();
        while let Some((time, len)) = time_tag(rest) {
            times.push(time);
            rest = &rest[len..];
        }

        let text = rest.trim();
        for time in times {
            lines.push((time, text.to_owned()));
        }
    }

    if lines.is_empty() {
        return None;
    }

    // Offset positif berarti lirik tampil lebih awal.
    let lines = lines
        .into_iter()
        .map(|(ms, text)| {
            LyricLine::new(Duration::from_millis((ms - offset_ms).max(0) as u64), text)
        })
        .collect();
    Some(SyncedLyrics::new(lines))
}

/// `[offset:+500]` (huruf besar/kecil bebas) menjadi 500.
fn offset_tag(line: &str) -> Option<i64> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (name, value) = inner.split_once(':')?;
    if !name.eq_ignore_ascii_case("offset") {
        return None;
    }
    let value = value.trim();
    let digits = value.strip_prefix('+').unwrap_or(value);
    let body = digits.strip_prefix('-').unwrap_or(digits);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// `[mm:ss.xx]` di awal teks: waktu dalam milidetik dan panjang tag.
/// Menit 1–3 angka, detik 1–2 angka, pecahan opsional 1–3 angka setelah `.` atau `:`.
fn time_tag(text: &str) -> Option<(i64, usize)> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1;

    let (minutes, n) = digits(&bytes[i..], 3)?;
    i += n;
    if bytes.get(i) != Some(&b':') {
        return None;
    }
    i += 1;

    let (seconds, n) = digits(&bytes[i..], 2)?;
    i += n;

    // ".5" = 500 ms, ".42" = 420 ms, ".123" = 123 ms.
    let mut millis = 0;
    if matches!(bytes.get(i), Some(b'.' | b':'))
        && let Some((value, n)) = digits(&bytes[i + 1..], 3)
    {
        millis = value * 10_i64.pow(3 - n as u32);
        i += 1 + n;
    }

    if bytes.get(i) != Some(&b']') {
        return None;
    }
    Some(((minutes * 60 + seconds) * 1000 + millis, i + 1))
}

/// 1 sampai `max` angka di awal `bytes`: nilainya dan berapa angka yang dibaca.
fn digits(bytes: &[u8], max: usize) -> Option<(i64, usize)> {
    let count = bytes
        .iter()
        .take(max)
        .take_while(|b| b.is_ascii_digit())
        .count();
    if count == 0 {
        return None;
    }
    let value = bytes[..count]
        .iter()
        .fold(0, |acc, b| acc * 10 + i64::from(b - b'0'));
    Some((value, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn lrc_lines_are_parsed_and_sorted() {
        let lyrics = parse_lrc(
            "[ar:Olivia Rodrigo]\n[00:08.57]Your friends aren't mine\n[00:04.64]We broke up a month ago\n[01:02.5]",
        )
        .unwrap();

        assert_eq!(
            lyrics.lines(),
            [
                LyricLine::new(ms(4640), "We broke up a month ago"),
                LyricLine::new(ms(8570), "Your friends aren't mine"),
                LyricLine::new(ms(62500), ""),
            ]
        );
    }

    #[test]
    fn repeated_chorus_with_several_timestamps_appears_at_each_time() {
        let lyrics = parse_lrc("[00:10.00][01:10.00]Reff").unwrap();

        let times: Vec<_> = lyrics.lines().iter().map(|l| l.time).collect();
        assert_eq!(times, [Duration::from_secs(10), Duration::from_secs(70)]);
    }

    #[test]
    fn positive_offset_shows_lyrics_earlier() {
        let lyrics = parse_lrc("[offset:+500]\n[00:02.00]Baris").unwrap();

        assert_eq!(lyrics.lines()[0].time, ms(1500));
    }

    #[test]
    fn negative_offset_shows_lyrics_later() {
        let lyrics = parse_lrc("[OFFSET: -250]\n[00:02.00]Baris").unwrap();

        assert_eq!(lyrics.lines()[0].time, ms(2250));
    }

    #[test]
    fn text_without_timestamps_is_not_synced_lyrics() {
        assert!(parse_lrc("").is_none());
        assert!(parse_lrc("Lirik tanpa tanda waktu").is_none());
        assert!(parse_lrc("[ar:Artis]\n[ti:Judul]").is_none());
    }

    #[test]
    fn index_is_the_last_line_that_has_started() {
        let lyrics = parse_lrc("[00:01.00]a\n[00:03.00]b\n[00:05.00]c").unwrap();

        assert_eq!(lyrics.index_at(ms(500)), None);
        assert_eq!(lyrics.index_at(ms(1000)), Some(0));
        assert_eq!(lyrics.index_at(ms(4900)), Some(1));
        assert_eq!(lyrics.index_at(Duration::from_secs(540)), Some(2));
    }
}
