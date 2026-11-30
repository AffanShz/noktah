//! Font yang dipakai antarmuka.
//!
//! Skynight untuk tipografi judul dan tampilan artistik modern, M PLUS Rounded 1c
//! untuk teks Jepang/CJK dengan gaya rounded yang serasi dengan Skynight,
//! Plus Jakarta Sans untuk teks isi dan fallback, JetBrains Mono untuk angka dan kode.
//!
//! Untuk bahasa Korea (Hangul) dan glif CJK yang tidak dicakup oleh M PLUS Rounded,
//! sistem memuat font bawaan Windows (Malgun Gothic `malgun.ttf` dan Microsoft YaHei `msyh.ttc`)
//! secara dinamis sebagai fallback di rantai font definitions.
//! Seluruh font esensial tetap dibundel secara statis di dalam binary.

use eframe::egui;
use std::sync::mpsc::{channel, Receiver};

pub const FAMILY_SKYNIGHT: &str = "skynight";
pub const FAMILY_SEMIBOLD: &str = "jakarta-semibold";
pub const FAMILY_BOLD: &str = "jakarta-bold";
#[allow(dead_code)]
pub const FAMILY_JAPANESE: &str = "mplus-rounded";

/// Membangun definisi font statis yang dibundel di binary (tanpa disk I/O).
fn build_fonts(cjk_loaded: Vec<(String, Vec<u8>)>) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "skynight".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Skynight.ttf")),
    );
    fonts.font_data.insert(
        "mplus-rounded".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/MPLUSRounded1c-Medium.ttf")),
    );
    fonts.font_data.insert(
        "jakarta".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/PlusJakartaSans-Regular.ttf")),
    );
    fonts.font_data.insert(
        "jakarta-semibold".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/PlusJakartaSans-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        "jakarta-bold".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/PlusJakartaSans-Bold.ttf")),
    );
    fonts.font_data.insert(
        "jetbrains".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf")),
    );

    let mut fallback_cjk: Vec<String> = Vec::with_capacity(cjk_loaded.len());
    for (name, bytes) in cjk_loaded {
        fonts
            .font_data
            .insert(name.clone(), egui::FontData::from_owned(bytes));
        fallback_cjk.push(name);
    }

    // Tipografi: Skynight sebagai font proporsional utama dengan fallback ke
    // M PLUS Rounded (Jepang/Kanji), lalu font sistem CJK (Korea/Tionghoa), lalu Jakarta.
    let mut prop = vec!["skynight".to_string(), "mplus-rounded".to_string()];
    prop.extend(fallback_cjk.iter().cloned());
    prop.push("jakarta".to_string());

    fonts
        .families
        .insert(egui::FontFamily::Proportional, prop.clone());

    let mut mono = vec!["jetbrains".to_string(), "mplus-rounded".to_string()];
    mono.extend(fallback_cjk.iter().cloned());
    fonts.families.insert(egui::FontFamily::Monospace, mono);

    // Bobot lebih tebal butuh keluarga sendiri; egui tidak punya sumbu berat.
    fonts
        .families
        .insert(egui::FontFamily::Name(FAMILY_SKYNIGHT.into()), prop);

    let mut semibold = vec![
        "jakarta-semibold".to_string(),
        "mplus-rounded".to_string(),
        "skynight".to_string(),
    ];
    semibold.extend(fallback_cjk.iter().cloned());
    semibold.push("jakarta".to_string());
    fonts
        .families
        .insert(egui::FontFamily::Name(FAMILY_SEMIBOLD.into()), semibold);

    let mut bold = vec![
        "jakarta-bold".to_string(),
        "mplus-rounded".to_string(),
        "skynight".to_string(),
    ];
    bold.extend(fallback_cjk.iter().cloned());
    bold.push("jakarta".to_string());
    fonts
        .families
        .insert(egui::FontFamily::Name(FAMILY_BOLD.into()), bold);

    fonts
}

/// Membaca font fallback CJK dari folder font tertentu (untuk worker & unit test terisolasi).
pub(crate) fn load_system_cjk_fonts_from(font_dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();

    // 1. Korea (Hangul) - Malgun Gothic mencakup seluruh 11.172 suku kata Hangul + Jamo
    for cand in ["malgun.ttf", "gulim.ttc", "batang.ttc"] {
        let p = font_dir.join(cand);
        if p.exists() {
            if let Ok(bytes) = std::fs::read(&p) {
                out.push(("korean-fallback".into(), bytes));
                break;
            }
        }
    }

    // 2. Tionghoa (Simplified/Traditional) - Microsoft YaHei / SimSun
    for cand in ["msyh.ttc", "simsun.ttc"] {
        let p = font_dir.join(cand);
        if p.exists() {
            if let Ok(bytes) = std::fs::read(&p) {
                out.push(("chinese-fallback".into(), bytes));
                break;
            }
        }
    }

    out
}

/// Membaca font fallback CJK dari folder font sistem Windows (untuk dipanggil di worker thread).
pub fn load_system_cjk_fonts() -> Vec<(String, Vec<u8>)> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    let font_dir = std::path::Path::new(&windir).join("Fonts");
    load_system_cjk_fonts_from(&font_dir)
}

/// Memasang font terbundel secara instan di frame 0 tanpa menyentuh I/O disk.
pub fn install_bundled(ctx: &egui::Context) {
    ctx.set_fonts(build_fonts(Vec::new()));
}

/// Menerapkan font fallback CJK yang sudah dibaca oleh background worker.
pub fn apply_cjk_fallbacks(ctx: &egui::Context, cjk_loaded: Vec<(String, Vec<u8>)>) {
    if !cjk_loaded.is_empty() {
        ctx.set_fonts(build_fonts(cjk_loaded));
    }
}

/// Memuat font CJK sistem di thread latar belakang lalu membangunkan UI saat siap.
pub fn spawn_cjk_loader(ctx: egui::Context) -> Receiver<Vec<(String, Vec<u8>)>> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new()
        .name("noktah-fonts".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let loaded = load_system_cjk_fonts();
            let _ = tx.send(loaded);
            ctx.request_repaint();
        });
    rx
}

/// Memasang font bundel sekaligus CJK sistem (dipakai oleh test harness sinkron).
#[allow(dead_code)]
pub fn install(ctx: &egui::Context) {
    let loaded = load_system_cjk_fonts();
    ctx.set_fonts(build_fonts(loaded));
}

/// Teks Skynight untuk judul dan tampilan.
#[allow(dead_code)]
pub fn skynight(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Name(FAMILY_SKYNIGHT.into()))
}

/// Teks semi-tebal.
#[allow(dead_code)]
pub fn semibold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

/// Teks tebal.
#[allow(dead_code)]
pub fn bold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Name(FAMILY_BOLD.into()))
}

/// Angka monospace, untuk jam dan hitungan waktu.
#[allow(dead_code)]
pub fn mono(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Monospace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fonts_install_supports_korean_and_cjk() {
        let has_system_korean = load_system_cjk_fonts()
            .iter()
            .any(|(name, _)| name == "korean-fallback");
        let ctx = egui::Context::default();
        install(&ctx);

        let _ = ctx.run(Default::default(), |ctx| {
            // Bundled M PLUS Rounded 1c selalu tersedia tanpa bergantung font sistem Windows
            let has_japanese = ctx.fonts(|f| {
                f.has_glyphs(&egui::FontId::proportional(14.0), "夜に駆ける YOASOBI")
            });
            assert!(has_japanese, "Font definitions must support Japanese lyrics!");

            if has_system_korean {
                // Uji lirik Korea (Hangul) persis seperti lagu Sour Grapes oleh LE SSERAFIM
                let has_hangul = ctx.fonts(|f| {
                    f.has_glyphs(&egui::FontId::proportional(14.0), "낭만적인 fairy-tale")
                        && f.has_glyphs(&egui::FontId::proportional(14.0), "사다리를 오를 때")
                        && f.has_glyphs(&egui::FontId::proportional(14.0), "두 발아래 난 아찔해")
                });
                assert!(has_hangul, "Font definitions must support Korean Hangul lyrics!");

                // Uji bobot bold saat font sistem Korea tersedia
                let has_korean_bold = ctx.fonts(|f| {
                    f.has_glyphs(
                        &egui::FontId::new(14.0, egui::FontFamily::Name(FAMILY_BOLD.into())),
                        "르세라핌 LE SSERAFIM",
                    )
                });
                assert!(has_korean_bold, "Bold font family must support Korean characters!");
            }
        });
    }

    #[test]
    fn install_bundled_tanpa_disk_dan_apply_cjk_fallbacks_mendukung_fixture() {
        let ctx = egui::Context::default();
        install_bundled(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            let has_latin = ctx.fonts(|f| {
                f.has_glyphs(&egui::FontId::proportional(14.0), "Noktah Dynamic Island")
            });
            assert!(has_latin, "Bundled fonts must immediately support Latin");
        });

        apply_cjk_fallbacks(&ctx, Vec::new());
        let _ = ctx.run(Default::default(), |ctx| {
            let still_has_latin = ctx.fonts(|f| {
                f.has_glyphs(&egui::FontId::proportional(14.0), "Noktah Dynamic Island")
            });
            assert!(
                still_has_latin,
                "Empty CJK fallback list must preserve bundled Latin fonts"
            );
        });

        let fixture_bytes =
            include_bytes!("../../assets/fonts/MPLUSRounded1c-Medium.ttf").to_vec();
        let defs = build_fonts(vec![("korean-fixture".to_owned(), fixture_bytes.clone())]);
        assert!(
            defs.font_data.contains_key("korean-fixture"),
            "build_fonts must insert fallback key into font_data"
        );
        for fam in [
            egui::FontFamily::Proportional,
            egui::FontFamily::Monospace,
            egui::FontFamily::Name(FAMILY_SKYNIGHT.into()),
            egui::FontFamily::Name(FAMILY_SEMIBOLD.into()),
            egui::FontFamily::Name(FAMILY_BOLD.into()),
        ] {
            let chain = defs
                .families
                .get(&fam)
                .expect("expected font family to be registered");
            let mplus_idx = chain
                .iter()
                .position(|n| n == "mplus-rounded")
                .expect("expected mplus-rounded in family");
            let cjk_idx = chain
                .iter()
                .position(|n| n == "korean-fixture")
                .expect("expected korean-fixture in family");
            assert!(
                cjk_idx > mplus_idx,
                "fallback must appear after mplus-rounded in {fam:?}"
            );
            if let Some(jakarta_idx) = chain.iter().position(|n| n == "jakarta") {
                assert!(
                    cjk_idx < jakarta_idx,
                    "fallback must appear before jakarta fallback in {fam:?}"
                );
            }
        }

        // Uji load_system_cjk_fonts_from terhadap direktori kosong & direktori mock terisi
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let empty_dir = std::env::temp_dir().join(format!(
            "noktah_fonts_empty_{}_{nanos}",
            std::process::id()
        ));
        let full_dir = std::env::temp_dir().join(format!(
            "noktah_fonts_mock_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&empty_dir).unwrap();
        std::fs::create_dir_all(&full_dir).unwrap();

        assert!(load_system_cjk_fonts_from(&empty_dir).is_empty());

        std::fs::write(full_dir.join("malgun.ttf"), b"mock-kor").unwrap();
        std::fs::write(full_dir.join("msyh.ttc"), b"mock-zho").unwrap();
        let loaded = load_system_cjk_fonts_from(&full_dir);
        assert_eq!(
            loaded,
            vec![
                ("korean-fallback".into(), b"mock-kor".to_vec()),
                ("chinese-fallback".into(), b"mock-zho".to_vec()),
            ]
        );
        let _ = std::fs::remove_dir_all(&empty_dir);
        let _ = std::fs::remove_dir_all(&full_dir);

        let fixture = vec![("cjk-fixture".to_owned(), fixture_bytes)];
        apply_cjk_fallbacks(&ctx, fixture);
        let _ = ctx.run(Default::default(), |ctx| {
            let has_japanese = ctx.fonts(|f| {
                f.has_glyphs(&egui::FontId::proportional(14.0), "夜に駆ける")
            });
            assert!(
                has_japanese,
                "CJK fallbacks applied async must support injected CJK fixture fonts"
            );
        });
    }
}
