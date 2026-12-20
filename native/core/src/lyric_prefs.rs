//! Preferensi lirik per lagu: offset waktu, sumber lirik, impor `.lrc` lokal,
//! dan sematan baris lirik lintas sumber.
//!
//! Modul murni tanpa ketergantungan `egui` atau `windows`.

use crate::lrc::LrcLine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Batas bawah offset lirik (ms).
pub const OFFSET_MIN_MS: i64 = -10_000;
/// Batas atas offset lirik (ms).
pub const OFFSET_MAX_MS: i64 = 10_000;
/// Batas ukuran maksimum berkas `.lrc` lokal (2 MB).
pub const LOCAL_LRC_MAX_BYTES: usize = 2 * 1024 * 1024;
/// Toleransi selisih timestamp (ms) untuk mencocokkan baris yang disematkan lintas sumber.
pub const PIN_TIME_TOLERANCE_MS: i64 = 250;

fn norm_part(input: &str) -> String {
    let n = crate::lyrics::normalize(input);
    if !n.is_empty() {
        n
    } else {
        input.trim().to_lowercase()
    }
}

/// Kunci stabil per lagu berbasis judul dan artis yang dinormalisasi.
///
/// Menyertakan judul dan artis sehingga dua lagu berjudul sama dari artis berbeda
/// (mis. `"Hello" / "Adele"` vs `"Hello" / "Lionel Richie"`) tidak pernah bertabrakan.
pub fn track_key(title: &str, artist: &str) -> String {
    format!("{}|{}", norm_part(title), norm_part(artist))
}

/// Sumber lirik yang dipilih pengguna untuk satu lagu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricSource {
    #[default]
    Auto,
    Lrclib,
    Kugou,
    Netease,
    LocalLrc,
}

impl LyricSource {
    pub const ALL: [LyricSource; 5] = [
        LyricSource::Auto,
        LyricSource::Lrclib,
        LyricSource::Kugou,
        LyricSource::Netease,
        LyricSource::LocalLrc,
    ];

    /// Penanda sumber untuk isolasi kunci cache (hanya untuk pilihan non-`Auto`).
    pub fn cache_tag(self) -> Option<&'static str> {
        match self {
            LyricSource::Auto => None,
            LyricSource::Lrclib => Some("lrclib"),
            LyricSource::Kugou => Some("kugou"),
            LyricSource::Netease => Some("netease"),
            LyricSource::LocalLrc => Some("local_lrc"),
        }
    }

    /// Nama penyedia untuk ditampilkan di UI.
    pub fn provider_name(self) -> &'static str {
        match self {
            LyricSource::Auto => "Auto",
            LyricSource::Lrclib => "LRCLIB",
            LyricSource::Kugou => "KuGou",
            LyricSource::Netease => "NetEase",
            LyricSource::LocalLrc => "Local .lrc",
        }
    }

    /// Label singkat sesuai bahasa aplikasi untuk sumber `Auto` / `Local .lrc`.
    pub fn label(self, lang: crate::settings::Lang) -> &'static str {
        match self {
            LyricSource::Auto => crate::i18n::t(lang, "music.source_auto"),
            LyricSource::Lrclib => "LRCLIB",
            LyricSource::Kugou => "KuGou",
            LyricSource::Netease => "NetEase",
            LyricSource::LocalLrc => crate::i18n::t(lang, "music.source_local"),
        }
    }
}

/// Satu baris lirik yang disematkan pengguna.
///
/// Tidak pernah menyimpan atau mencocokkan berdasarkan indeks baris `usize`,
/// karena jumlah dan urutan baris dapat berbeda antar penyedia lirik.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PinnedLyric {
    #[serde(default)]
    pub time_ms: Option<i64>,
    pub text: String,
    #[serde(default)]
    pub source: String,
}

/// Mengubah `LrcLine::time` (detik) menjadi milidetik jika baris tersinkron.
pub fn line_time_ms(line: &LrcLine) -> Option<i64> {
    if line.time.is_finite() && line.time >= 0.0 {
        let ms = (line.time * 1000.0).round();
        Some(ms.clamp(0.0, i64::MAX as f64) as i64)
    } else {
        None
    }
}

/// Mencocokkan baris yang disematkan dengan satu baris dari sumber lirik aktif.
///
/// Syarat cocok:
/// 1. Teks yang dinormalisasi identik dan tidak kosong, DAN
/// 2. Sumber sama (case-insensitive, tidak kosong) ATAU kedua timestamp tersinkron
///    berjarak `<= 250 ms`.
pub fn matches_pinned_line(
    pin: &PinnedLyric,
    active_source: &str,
    line_time_ms: Option<i64>,
    line_text: &str,
) -> bool {
    let pin_norm = norm_part(&pin.text);
    let line_norm = norm_part(line_text);
    if pin_norm.is_empty() || pin_norm != line_norm {
        return false;
    }

    let pin_src = pin.source.trim();
    let act_src = active_source.trim();
    let same_source =
        !pin_src.is_empty() && !act_src.is_empty() && pin_src.eq_ignore_ascii_case(act_src);

    let close_time = match (pin.time_ms, line_time_ms) {
        (Some(pt), Some(lt)) => pt.abs_diff(lt) <= PIN_TIME_TOLERANCE_MS as u64,
        _ => false,
    };

    same_source || close_time
}

/// Mencari indeks baris yang cocok dengan sematan pada daftar lirik aktif.
///
/// Bila ada beberapa baris dengan teks identik (mis. chorus berulang), pilih
/// kandidat dengan selisih timestamp terkecil terhadap `pin.time_ms`.
pub fn find_pinned_match(
    pin: &PinnedLyric,
    active_source: &str,
    lines: &[LrcLine],
) -> Option<usize> {
    let mut best: Option<(usize, u64)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let lt = line_time_ms(line);
        if !matches_pinned_line(pin, active_source, lt, &line.text) {
            continue;
        }
        let dist = match (pin.time_ms, lt) {
            (Some(pt), Some(t)) => pt.abs_diff(t),
            _ => u64::MAX,
        };
        if best.map_or(true, |(_, best_dist)| dist < best_dist) {
            best = Some((idx, dist));
        }
    }
    best.map(|(idx, _)| idx)
}

/// Preferensi lirik tersimpan untuk satu lagu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackLyricPrefs {
    pub offset_ms: Option<i64>,
    pub source: LyricSource,
    pub local_lrc_path: Option<String>,
    pub local_lrc_raw: Option<String>,
    pub allow_local_remote_enrich: bool,
    pub pinned: Vec<PinnedLyric>,
}

impl TrackLyricPrefs {
    /// `true` bila semua nilai kembali ke bawaan dan entri aman untuk dibersihkan.
    pub fn is_empty(&self) -> bool {
        self.offset_ms.is_none()
            && self.source == LyricSource::Auto
            && self.local_lrc_path.is_none()
            && self.local_lrc_raw.is_none()
            && !self.allow_local_remote_enrich
            && self.pinned.is_empty()
    }

    /// `true` bila lagu memiliki override offset atau sumber non-`Auto`.
    pub fn has_override(&self) -> bool {
        self.offset_ms.is_some() || self.source != LyricSource::Auto
    }
}

/// Penyimpanan seluruh preferensi lirik per lagu, terurut deterministik.
pub type LyricPrefsStore = BTreeMap<String, TrackLyricPrefs>;

/// Mem-parse berkas `.lrc` lokal secara ketat:
/// menolak teks kosong/whitespace, menolak ukuran > 2 MB, dan menolak bila tidak
/// menghasilkan satu pun baris LRC yang valid.
pub fn parse_local_lrc_strict(raw: &str) -> Result<Vec<LrcLine>, &'static str> {
    if raw.trim().is_empty() {
        return Err("local_lrc_empty");
    }
    if raw.len() > LOCAL_LRC_MAX_BYTES {
        return Err("local_lrc_too_large");
    }
    let lines = crate::lrc::parse_lrc(raw);
    if lines.is_empty() {
        return Err("local_lrc_invalid");
    }
    Ok(lines)
}

/// Menjepit nilai offset lirik ke rentang aman `-10_000..=10_000 ms`.
pub fn clamp_offset_ms(offset_ms: i64) -> i64 {
    offset_ms.clamp(OFFSET_MIN_MS, OFFSET_MAX_MS)
}

/// Offset efektif untuk sebuah lagu: override lagu jika ada, atau offset global,
/// selalu dijepit ke `-10_000..=10_000 ms`.
pub fn effective_offset_ms(store: &LyricPrefsStore, key: &str, global_offset_ms: i64) -> i64 {
    let raw = store
        .get(key)
        .and_then(|p| p.offset_ms)
        .unwrap_or(global_offset_ms);
    clamp_offset_ms(raw)
}

/// Format ringkas offset untuk chip header halaman Musik (`±0`, `+250ms`, `-100ms`).
pub fn format_offset_ms(offset_ms: i64) -> String {
    if offset_ms == 0 {
        "±0".to_string()
    } else if offset_ms > 0 {
        format!("+{offset_ms}ms")
    } else {
        format!("{offset_ms}ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_key_memisahkan_judul_sama_artis_berbeda() {
        let a = track_key("Hello", "Adele");
        let b = track_key("Hello", "Lionel Richie");
        assert_ne!(a, b);
        assert_eq!(a, track_key("Hello (Official Video)", "ADELE"));
    }

    #[test]
    fn track_key_fallback_saat_normalize_kosong() {
        assert_eq!(track_key("!!!", " ??? "), "!!!|???");
        assert_ne!(track_key("...", "A"), track_key("...", "B"));
    }

    #[test]
    fn effective_offset_fallback_override_reset_dan_clamp() {
        let mut store = LyricPrefsStore::new();
        let key = track_key("Song", "Artist");

        // Fallback ke global
        assert_eq!(effective_offset_ms(&store, &key, 300), 300);
        // Clamp global yang melampaui batas
        assert_eq!(effective_offset_ms(&store, &key, 25_000), OFFSET_MAX_MS);
        assert_eq!(effective_offset_ms(&store, &key, -25_000), OFFSET_MIN_MS);

        // Override per lagu
        store.insert(
            key.clone(),
            TrackLyricPrefs {
                offset_ms: Some(-450),
                ..Default::default()
            },
        );
        assert_eq!(effective_offset_ms(&store, &key, 300), -450);

        // Clamp override per lagu
        store.get_mut(&key).unwrap().offset_ms = Some(99_999);
        assert_eq!(effective_offset_ms(&store, &key, 300), OFFSET_MAX_MS);
        store.get_mut(&key).unwrap().offset_ms = Some(-99_999);
        assert_eq!(effective_offset_ms(&store, &key, 300), OFFSET_MIN_MS);

        // Reset kembali ke global
        store.get_mut(&key).unwrap().offset_ms = None;
        assert_eq!(effective_offset_ms(&store, &key, 300), 300);
    }

    #[test]
    fn parse_local_lrc_strict_valid_dan_menolak_rusak() {
        assert_eq!(parse_local_lrc_strict(""), Err("local_lrc_empty"));
        assert_eq!(parse_local_lrc_strict("   \n\t  "), Err("local_lrc_empty"));
        assert_eq!(
            parse_local_lrc_strict("bukan format lrc\n[ar:Artist]\n[ti:Title]"),
            Err("local_lrc_invalid")
        );

        let too_big = "a".repeat(LOCAL_LRC_MAX_BYTES + 1);
        assert_eq!(parse_local_lrc_strict(&too_big), Err("local_lrc_too_large"));

        let parsed =
            parse_local_lrc_strict("[ar:Artist]\n[00:10.00]Baris satu\n[00:14.50]Baris dua")
                .unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].text, "Baris satu");
        assert!((parsed[1].time - 14.5).abs() < 0.001);
    }

    #[test]
    fn matches_pinned_line_lintas_sumber_tanpa_indeks() {
        let pin = PinnedLyric {
            time_ms: Some(12_000),
            text: "And I will always love you!".into(),
            source: "LRCLIB".into(),
        };

        // Sumber sama dengan teks ternormalisasi sama
        assert!(matches_pinned_line(
            &pin,
            "lrclib",
            Some(15_000),
            "and i will always love you"
        ));

        // Beda sumber tapi timestamp dalam toleransi <= 250ms
        assert!(matches_pinned_line(
            &pin,
            "KuGou",
            Some(12_250),
            "And I will always love you"
        ));
        assert!(matches_pinned_line(
            &pin,
            "NetEase",
            Some(11_750),
            "And I will always love you"
        ));

        // Beda sumber dan timestamp di luar toleransi (> 250ms) -> tidak cocok
        assert!(!matches_pinned_line(
            &pin,
            "KuGou",
            Some(12_251),
            "And I will always love you"
        ));

        // Teks berbeda meski sumber & timestamp sama -> tidak cocok
        assert!(!matches_pinned_line(
            &pin,
            "LRCLIB",
            Some(12_000),
            "Completely different line"
        ));

        // Lirik polos lintas sumber tanpa timestamp -> tidak cocok
        let plain_pin = PinnedLyric {
            time_ms: None,
            text: "Chorus line".into(),
            source: "LRCLIB".into(),
        };
        assert!(matches_pinned_line(&plain_pin, "LRCLIB", None, "Chorus line"));
        assert!(!matches_pinned_line(&plain_pin, "NetEase", None, "Chorus line"));

        // find_pinned_match memilih chorus dengan timestamp terdekat
        let lines = vec![
            LrcLine::new(12.05, "And I will always love you"),
            LrcLine::new(60.0, "And I will always love you"),
        ];
        assert_eq!(find_pinned_match(&pin, "KuGou", &lines), Some(0));

        // Bila baris chorus pertama hilang dan baris kedua di luar toleransi di sumber lain
        let shifted = vec![LrcLine::new(60.0, "And I will always love you")];
        assert_eq!(find_pinned_match(&pin, "KuGou", &shifted), None);
    }

    #[test]
    fn serde_round_trip_dan_rename_snake_case() {
        let mut store = LyricPrefsStore::new();
        let key = track_key("Hello", "Adele");
        store.insert(
            key.clone(),
            TrackLyricPrefs {
                offset_ms: Some(-200),
                source: LyricSource::LocalLrc,
                local_lrc_path: Some("C:\\music\\hello.lrc".into()),
                local_lrc_raw: Some("[00:01.00]Hello".into()),
                allow_local_remote_enrich: true,
                pinned: vec![PinnedLyric {
                    time_ms: Some(1_000),
                    text: "Hello".into(),
                    source: "Local .lrc".into(),
                }],
            },
        );

        let json = serde_json::to_string(&store).unwrap();
        assert!(json.contains("\"local_lrc\""));
        let decoded: LyricPrefsStore = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, store);

        // Default fields kompatibel dengan JSON minimal lama
        let minimal: TrackLyricPrefs = serde_json::from_str("{}").unwrap();
        assert_eq!(minimal, TrackLyricPrefs::default());
        assert_eq!(minimal.source, LyricSource::Auto);
        assert!(minimal.is_empty());

        // Format offset ringkas
        assert_eq!(format_offset_ms(0), "±0");
        assert_eq!(format_offset_ms(250), "+250ms");
        assert_eq!(format_offset_ms(-100), "-100ms");
    }
}
