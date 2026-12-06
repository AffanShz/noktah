//! Parser LRC (lirik tersinkron).
//!
//! Satu baris bisa punya beberapa timestamp, dan pecahannya bisa 2 atau 3
//! digit: `[00:12.34]`, `[00:12.340]`, `[0:12]`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LrcLine {
    /// detik
    pub time: f64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub romaji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

impl LrcLine {
    pub fn new(time: f64, text: impl Into<String>) -> Self {
        Self {
            time,
            text: text.into(),
            romaji: None,
            translation: None,
        }
    }
}

/// Membaca `mm:ss`, `mm:ss.ff`, atau `mm:ss:fff` menjadi detik.
fn parse_stamp(inner: &str) -> Option<f64> {
    let (menit_raw, rest) = inner.trim().split_once(':')?;
    let menit: u64 = menit_raw.trim().parse().ok()?;
    let (detik_raw, frac_raw) = match rest.split_once(['.', ':']) {
        Some((d, f)) => (d, Some(f)),
        None => (rest, None),
    };
    let detik: f64 = detik_raw.trim().parse().ok()?;
    if !detik.is_finite() || !(0.0..60.0).contains(&detik) {
        return None;
    }

    let pecahan = match frac_raw {
        Some(f) => {
            let f_trim = f.trim();
            if f_trim.is_empty() || !f_trim.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let digits: String = f_trim.chars().take(3).collect();
            let padded = format!("{digits:0<3}");
            padded.parse::<f64>().ok()? / 1000.0
        }
        None => 0.0,
    };

    let total = (menit as f64) * 60.0 + detik + pecahan;
    total.is_finite().then_some(total)
}

/// Membuang semua kelompok `[...]` yang tertutup rapi di dalam teks.
fn strip_brackets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find(']') {
            rest = &after_open[close + 1..];
        } else {
            // Kurung '[' tanpa penutup ']': pertahankan apa adanya agar teks tidak terhapus habis.
            out.push('[');
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

pub fn parse_lrc(raw: &str) -> Vec<LrcLine> {
    let mut out: Vec<LrcLine> = Vec::new();

    for line in raw.lines() {
        let mut rest = line.trim_start();
        let mut stamps: Vec<f64> = Vec::new();

        // Hanya timestamp di awal baris yang dihitung sebagai waktu.
        loop {
            rest = rest.trim_start();
            if !rest.starts_with('[') {
                break;
            }
            let Some(end) = rest.find(']') else { break };
            let inner = &rest[1..end];
            match parse_stamp(inner) {
                Some(t) => stamps.push(t),
                None => break,
            }
            rest = &rest[end + 1..];
        }

        if stamps.is_empty() {
            continue;
        }

        let text = strip_brackets(rest).trim().to_string();
        if text.is_empty() {
            continue;
        }

        for time in stamps {
            out.push(LrcLine::new(time, text.clone()));
        }
    }

    out.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Indeks baris aktif; `None` kalau belum masuk baris pertama atau lirik polos (tanpa timestamp).
pub fn active_line(lines: &[LrcLine], position_ms: i64) -> Option<usize> {
    if lines.is_empty() || lines.first().map_or(false, |l| l.time < 0.0) {
        return None;
    }
    let now = position_ms as f64 / 1000.0;
    if now < 0.0 {
        return None;
    }
    let mut low = 0usize;
    let mut high = lines.len() - 1;
    let mut answer = None;

    while low <= high {
        let mid = (low + high) / 2;
        if lines[mid].time >= 0.0 && lines[mid].time <= now {
            answer = Some(mid);
            low = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            high = mid - 1;
        }
    }

    answer
}

/// Posisi yang harus dituju kalau satu baris lirik diklik.
///
/// Baris dianggap aktif saat `posisi + offset >= waktu baris`, jadi untuk
/// mendarat tepat di baris itu posisinya harus `waktu - offset`.
pub fn seek_target_ms(line_time_sec: f64, offset_ms: i64) -> i64 {
    if !line_time_sec.is_finite() {
        return 0;
    }
    let ms = (line_time_sec * 1000.0).round();
    let base = ms.clamp(i64::MIN as f64, i64::MAX as f64) as i64;
    base.saturating_sub(offset_ms).max(0)
}

/// Menyelaraskan LRC sekunder (`romalrc` atau `tlyric`) ke daftar baris utama
/// berdasarkan kecocokan timestamp terdekat dalam toleransi 150 ms.
pub fn align_secondary_lrc(primary: &mut [LrcLine], secondary_raw: &str, as_romaji: bool) {
    let parsed = parse_lrc(secondary_raw);
    if !parsed.is_empty() && primary.iter().any(|l| l.time >= 0.0) {
        const TOLERANCE_SEC: f64 = 0.15;
        for line in primary.iter_mut() {
            if line.time < 0.0 {
                continue;
            }
            let best = parsed
                .iter()
                .filter(|s| {
                    let t = s.text.trim();
                    !t.is_empty() && t != line.text.trim()
                })
                .filter_map(|s| {
                    let diff = (s.time - line.time).abs();
                    if diff <= TOLERANCE_SEC {
                        Some((diff, s.text.trim()))
                    } else {
                        None
                    }
                })
                .min_by(|(a, _), (b, _)| a.total_cmp(b));

            if let Some((_, txt)) = best {
                if as_romaji {
                    let clean = crate::translit::normalize_romaji(txt);
                    if crate::translit::is_clean_romaji(&clean) && clean != line.text.trim() {
                        line.romaji = Some(clean);
                    }
                } else {
                    line.translation = Some(txt.to_string());
                }
            }
        }
        return;
    }

    if !primary.is_empty() && primary.iter().all(|l| l.time < 0.0) {
        let plain: Vec<String> = secondary_raw
            .lines()
            .map(|l| strip_brackets(l).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if plain.len() == primary.len() {
            for (line, sec) in primary.iter_mut().zip(plain.into_iter()) {
                if sec != line.text.trim() {
                    if as_romaji {
                        let clean = crate::translit::normalize_romaji(&sec);
                        if crate::translit::is_clean_romaji(&clean) && clean != line.text.trim() {
                            line.romaji = Some(clean);
                        }
                    } else {
                        line.translation = Some(sec);
                    }
                }
            }
        }
    }
}

/// Memilih teks satu baris untuk mini pill dengan urutan prioritas ketat:
/// `Terjemahan -> Romaji -> Asli`.
pub fn display_for_mini(line: &LrcLine, show_romaji: bool, show_translate: bool) -> &str {
    if show_translate {
        if let Some(tr) = line
            .translation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return tr;
        }
    }
    if show_romaji {
        if let Some(ro) = line
            .romaji
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && crate::translit::is_clean_romaji(s))
        {
            return ro;
        }
    }
    &line.text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membaca_timestamp_dua_digit() {
        let lines = parse_lrc("[00:12.34]Kau datang lagi");
        assert_eq!(lines.len(), 1);
        assert!((lines[0].time - 12.34).abs() < 0.001);
        assert_eq!(lines[0].text, "Kau datang lagi");
    }

    #[test]
    fn membaca_timestamp_tiga_digit() {
        let lines = parse_lrc("[01:05.500]Halo");
        assert!((lines[0].time - 65.5).abs() < 0.001);
    }

    #[test]
    fn satu_baris_beberapa_timestamp() {
        let lines = parse_lrc("[00:10.00][00:20.00]Ulang");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "Ulang");
        assert!((lines[1].time - 20.0).abs() < 0.001);
    }

    #[test]
    fn mengabaikan_baris_tanpa_timestamp() {
        let lines = parse_lrc("judul lagu\n[00:01.00]isi");
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn mengabaikan_baris_kosong_setelah_timestamp() {
        let lines = parse_lrc("[00:01.00]   \n[00:02.00]ada");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "ada");
    }

    #[test]
    fn hasil_diurutkan() {
        let lines = parse_lrc("[00:20.00]b\n[00:10.00]a");
        assert_eq!(lines[0].text, "a");
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn tag_inline_dibuang_dari_teks() {
        let lines = parse_lrc("[00:01.00]Halo [Chorus] dunia");
        assert_eq!(lines[0].text, "Halo  dunia");
    }

    #[test]
    fn baris_aktif_sebelum_lirik_pertama() {
        let lines = parse_lrc("[00:10.00]a\n[00:20.00]b");
        assert_eq!(active_line(&lines, 0), None);
        assert_eq!(active_line(&lines, 9_999), None);
    }

    #[test]
    fn baris_aktif_tepat_di_batas() {
        let lines = parse_lrc("[00:10.00]a\n[00:20.00]b");
        assert_eq!(active_line(&lines, 10_000), Some(0));
        assert_eq!(active_line(&lines, 19_999), Some(0));
        assert_eq!(active_line(&lines, 20_000), Some(1));
        assert_eq!(active_line(&lines, 999_999), Some(1));
    }

    #[test]
    fn baris_aktif_daftar_kosong() {
        assert_eq!(active_line(&[], 1000), None);
    }

    #[test]
    fn baris_aktif_lirik_polos_tanpa_timestamp_menghasilkan_none() {
        let plain = vec![
            LrcLine::new(-1.0, "Di sore hari yang lucu"),
            LrcLine::new(-1.0, "Kita"),
        ];
        assert_eq!(active_line(&plain, 0), None);
        assert_eq!(active_line(&plain, 76_000), None);
        assert_eq!(active_line(&plain, 276_000), None);
    }

    #[test]
    fn seek_mengurangi_offset() {
        assert_eq!(seek_target_ms(12.0, 0), 12_000);
        assert_eq!(seek_target_ms(12.0, 500), 11_500);
        assert_eq!(seek_target_ms(12.0, -500), 12_500);
    }

    #[test]
    fn timestamp_rusak_dilewati() {
        let lines = parse_lrc("[xx:yy]bukan\n[NaN:00.00]nan\n[00:inf]inf\n[00:05.00]asli");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "asli");
    }

    #[test]
    fn align_secondary_lrc_dan_display_mini_serta_serde_kompatibel() {
        let legacy: LrcLine = serde_json::from_str(r#"{"time":12.5,"text":"사랑해"}"#).unwrap();
        assert_eq!(legacy.romaji, None);
        assert_eq!(legacy.translation, None);

        let mut lines = parse_lrc("[00:10.00]사랑해\n[00:15.00]밤하늘");
        align_secondary_lrc(
            &mut lines,
            "[00:10.12]saranghae\n[00:15.50]terlalu jauh",
            true,
        );
        align_secondary_lrc(&mut lines, "[00:09.95]Aku cinta kamu", false);

        assert_eq!(lines[0].romaji.as_deref(), Some("saranghae"));
        assert_eq!(lines[0].translation.as_deref(), Some("Aku cinta kamu"));
        assert_eq!(lines[1].romaji, None, "selisih 500ms di luar toleransi 150ms");

        assert_eq!(display_for_mini(&lines[0], true, true), "Aku cinta kamu");
        assert_eq!(display_for_mini(&lines[0], false, true), "Aku cinta kamu");
        assert_eq!(display_for_mini(&lines[0], true, false), "saranghae");
        assert_eq!(display_for_mini(&lines[0], false, false), "사랑해");
        assert_eq!(display_for_mini(&lines[1], true, true), "밤하늘");

        let mut dirty_jp = LrcLine::new(20.0, "頭をなでられ君が笑います");
        dirty_jp.romaji = Some("頭onaderare君ga笑imasu".into());
        assert_eq!(
            display_for_mini(&dirty_jp, true, false),
            "頭をなでられ君が笑います"
        );
        dirty_jp.romaji = Some("Atama o naderare kimi ga waraimasu".into());
        assert_eq!(
            display_for_mini(&dirty_jp, true, false),
            "Atama o naderare kimi ga waraimasu"
        );

        let mut macrons = parse_lrc("[00:10.00]夜に駆ける\n[00:15.00]東京");
        align_secondary_lrc(
            &mut macrons,
            "[00:10.00]Yoru ni kakeru\n[00:15.00]東京Tōkyō",
            true,
        );
        assert_eq!(macrons[0].romaji.as_deref(), Some("Yoru ni kakeru"));
        assert_eq!(macrons[1].romaji, None);
    }
}
