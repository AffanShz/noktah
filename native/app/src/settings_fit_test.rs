//! Uji tata letak dan konsistensi jendela Setelan (`draw_settings_window`).
//!
//! Memakai harness egui sungguhan (dengan font bawaan, bukan kosong) pada
//! lebar default 740 dan lebar minimum 640, baik pada frame pertama maupun
//! setelah stabil.

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, SettingsTab};
    use crate::presentation::theme::Theme;
    use eframe::egui::{self, epaint::Shape, pos2, Color32, RawInput, Rect};
    use noktah_core::lyric_prefs::LyricSource;
    use noktah_core::model::{FocusTaskSummary, Todo};
    use noktah_core::settings::{GlassEffect, Lang, Provider};
    use noktah_core::Accent;

    const ALL_TABS: [SettingsTab; 8] = [
        SettingsTab::General,
        SettingsTab::Display,
        SettingsTab::Appearance,
        SettingsTab::Music,
        SettingsTab::Todo,
        SettingsTab::Pomodoro,
        SettingsTab::Ai,
        SettingsTab::About,
    ];

    const CARD_FILL: Color32 = Color32::from_rgb(37, 37, 41);
    /// Warna biru bawaan `Visuals::dark().selection.bg_fill` di egui 0.29.
    const EGUI_DEFAULT_SELECTION_BLUE: Color32 = Color32::from_rgb(0, 92, 128);

    fn collect_texts(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(t) => {
                let s = t.galley.text().to_owned();
                if !s.trim().is_empty() {
                    let r = t.visual_bounding_rect().intersect(clip);
                    if r.is_positive() {
                        out.push((s, r));
                    }
                }
            }
            Shape::Vec(v) => {
                for s in v {
                    collect_texts(s, clip, out);
                }
            }
            _ => {}
        }
    }

    fn collect_cards(shape: &Shape, out: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) if r.fill == CARD_FILL && r.rect.width() > 100.0 => {
                out.push(r.rect);
            }
            Shape::Vec(v) => {
                for s in v {
                    collect_cards(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_hlines(shape: &Shape, out: &mut Vec<(Rect, f32, Color32)>) {
        match shape {
            Shape::LineSegment { points, stroke }
                if (points[0].y - points[1].y).abs() < 0.01
                    && (points[1].x - points[0].x).abs() > 20.0 =>
            {
                let x0 = points[0].x.min(points[1].x);
                let x1 = points[0].x.max(points[1].x);
                let y = points[0].y;
                let col = match stroke.color {
                    egui::epaint::ColorMode::Solid(c) => c,
                    egui::epaint::ColorMode::UV(_) => Color32::TRANSPARENT,
                };
                out.push((
                    Rect::from_min_max(pos2(x0, y), pos2(x1, y)),
                    stroke.width,
                    col,
                ));
            }
            Shape::Vec(v) => {
                for s in v {
                    collect_hlines(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_filled_rects(shape: &Shape, out: &mut Vec<(Rect, Color32)>) {
        match shape {
            Shape::Rect(r) => out.push((r.rect, r.fill)),
            Shape::Vec(v) => {
                for s in v {
                    collect_filled_rects(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_circles(shape: &Shape, out: &mut Vec<(egui::Pos2, f32, Color32)>) {
        match shape {
            Shape::Circle(c) => out.push((c.center, c.radius, c.fill)),
            Shape::Vec(v) => {
                for s in v {
                    collect_circles(s, out);
                }
            }
            _ => {}
        }
    }

    fn make_full_app(ctx: &egui::Context, lang: Lang, tab: SettingsTab) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        app.lang = lang;
        app.settings.language = lang;
        app.settings.accent = Accent::Pink;
        app.settings.notch_move_enabled = true;
        app.settings.notch_offset = 0.25;
        app.settings.calendar_enabled = true;
        app.settings.calendar_reminder_minutes = 10;
        app.settings.glass_effect = GlassEffect::Full;
        app.settings.opacity = 0.85;
        app.settings.glass_specular = 0.5;
        app.settings.lyric_offset_ms = 200;
        app.settings.focus_minutes = 30;
        app.settings.break_minutes = 10;
        app.settings.daily_focus_target = 6;
        app.settings.provider = Provider::Openai;
        app.api_key = "sk-test-1234".into();
        app.custom_accent_input = "#3B82F6".into();
        app.settings.custom_accent_hex = Some("#3B82F6".into());
        app.settings_tab = tab;
        // Gunakan accent Pink tanpa custom hex pada pemeriksaan warna slider agar tidak
        // mirip biru bawaan egui.
        app.theme = Theme::new(Accent::Pink, app.settings.opacity);

        // Track aktif + override agar seluruh kontrol tab Musik ikut digambar.
        app.media.active = true;
        app.media.title = "Judul Lagu Uji".into();
        app.media.artist = "Artis Uji".into();
        let key = noktah_core::lyric_prefs::track_key(&app.media.title, &app.media.artist);
        let entry = app.lyric_prefs.entry(key).or_default();
        entry.offset_ms = Some(150);
        entry.source = LyricSource::Lrclib;

        // Todo aktif + pengingat + selesai agar seluruh kontrol tab Tugas ikut digambar.
        app.todos = vec![
            Todo {
                id: "t1".into(),
                text: "Belajar @14:00".into(),
                done: false,
                created_at: 1,
                due_at: Some(chrono::Local::now().timestamp() + 3600),
                notified_at: None,
            },
            Todo {
                id: "t2".into(),
                text: "Selesai".into(),
                done: true,
                created_at: 2,
                due_at: None,
                notified_at: None,
            },
        ];

        // Ringkasan Pomodoro agar daftar aktivitas ikut digambar.
        app.pomodoro.sessions_today = 2;
        app.pomodoro.focus_secs_today = 3000;
        app.pomodoro.task_summaries_today.push(FocusTaskSummary {
            task_id: Some("t1".into()),
            task_title: "Belajar".into(),
            sessions: 2,
            focus_secs: 3000,
        });

        // Cegah panggilan bg_io nyata di tab AI saat test.
        app.hook_path_cached = Some(false);
        app.hook_path_checking = false;

        app
    }

    fn run_settings_frame(
        ctx: &egui::Context,
        app: &mut Noktah,
        width: f32,
        height: f32,
    ) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(width, height))),
                ..Default::default()
            },
            |ctx| {
                let _ = app.draw_settings_window(ctx);
            },
        )
    }

    fn extract_texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_texts(&cs.shape, cs.clip_rect, &mut texts);
        }
        texts
    }

    fn assert_no_overlap(texts: &[(String, Rect)], label: &str, panel_right: f32) {
        for (i, (ta, ra)) in texts.iter().enumerate() {
            assert!(
                ra.right() <= panel_right + 1.0,
                "[{label}] teks keluar batas kanan ({panel_right}): '{ta}' {ra:?}"
            );
            for (tb, rb) in texts.iter().skip(i + 1) {
                let inter = ra.intersect(*rb);
                if inter.is_positive() && inter.width() > 1.5 && inter.height() > 1.5 {
                    panic!(
                        "[{label}] teks bertabrakan: '{ta}' {ra:?} vs '{tb}' {rb:?} (overlap {inter:?})"
                    );
                }
            }
        }
    }

    fn assert_no_emoji(texts: &[(String, Rect)], label: &str) {
        for (t, _) in texts {
            for ch in t.chars() {
                let code = ch as u32;
                assert!(
                    !(0x1F300..=0x1FAFF).contains(&code),
                    "[{label}] masih mengandung emoji U+{code:X} pada teks: '{t}'"
                );
            }
        }
    }

    #[test]
    fn semua_tab_tidak_bertabrakan_frame_pertama_dan_stabil_di_740_dan_640() {
        for width in [740.0_f32, 640.0_f32] {
            for lang in [Lang::Id, Lang::En] {
                for tab in ALL_TABS {
                    let ctx = egui::Context::default();
                    let mut app = make_full_app(&ctx, lang, tab);

                    // Frame 1 (tanpa cache lebar kontrol `row_desc`).
                    let out1 = run_settings_frame(&ctx, &mut app, width, 2400.0);
                    let texts1 = extract_texts(&out1);
                    let lbl1 = format!("{tab:?}/{lang:?}/w={width}/f1");
                    assert_no_overlap(&texts1, &lbl1, width);
                    assert_no_emoji(&texts1, &lbl1);

                    // Frame stabil (setelah cache terisi).
                    let _ = run_settings_frame(&ctx, &mut app, width, 2400.0);
                    let out3 = run_settings_frame(&ctx, &mut app, width, 2400.0);
                    let texts3 = extract_texts(&out3);
                    let lbl3 = format!("{tab:?}/{lang:?}/w={width}/f3");
                    assert_no_overlap(&texts3, &lbl3, width);
                    assert_no_emoji(&texts3, &lbl3);
                }
            }
        }
    }

    #[test]
    fn urutan_chip_dan_swatch_kiri_ke_kanan_benar() {
        for width in [740.0_f32, 640.0_f32] {
            for lang in [Lang::Id, Lang::En] {
                // 1. Pengingat rapat: Mati, 5m, 10m, 15m (ID) / Off, 5m, 10m, 15m (EN).
                let ctx = egui::Context::default();
                let mut app = make_full_app(&ctx, lang, SettingsTab::Display);
                let _ = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let out = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let texts = extract_texts(&out);
                let off_lbl = noktah_core::i18n::t(lang, "settings.calendar_reminder_off");
                let rem_labels = [off_lbl, "5m", "10m", "15m"];
                let rem_xs: Vec<f32> = rem_labels
                    .iter()
                    .map(|l| {
                        texts
                            .iter()
                            .find(|(t, _)| t == l)
                            .unwrap_or_else(|| panic!("chip pengingat '{l}' hilang ({lang:?}/w={width})"))
                            .1
                            .center()
                            .x
                    })
                    .collect();
                for w in rem_xs.windows(2) {
                    assert!(
                        w[0] < w[1],
                        "urutan chip pengingat terbalik ({lang:?}/w={width}): {rem_labels:?} -> {rem_xs:?}"
                    );
                }

                // 2. Sumber lirik: Auto, LRCLIB, KuGou, NetEase, Lokal .lrc.
                let ctx = egui::Context::default();
                let mut app = make_full_app(&ctx, lang, SettingsTab::Music);
                let _ = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let out = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let texts = extract_texts(&out);
                let src_labels: Vec<&str> = LyricSource::ALL.iter().map(|s| s.label(lang)).collect();
                let src_rects: Vec<Rect> = src_labels
                    .iter()
                    .map(|l| {
                        // Ambil chip terakhir bila teks yang sama muncul juga sebagai keterangan.
                        texts
                            .iter()
                            .rev()
                            .find(|(t, _)| t == l)
                            .unwrap_or_else(|| panic!("chip sumber '{l}' hilang ({lang:?}/w={width})"))
                            .1
                    })
                    .collect();
                for i in 0..src_rects.len() - 1 {
                    let a = src_rects[i];
                    let b = src_rects[i + 1];
                    let same_row = (a.center().y - b.center().y).abs() < 4.0;
                    if same_row {
                        assert!(
                            a.center().x < b.center().x,
                            "urutan chip sumber terbalik ({lang:?}/w={width}): {src_labels:?} -> {src_rects:?}"
                        );
                    } else {
                        assert!(
                            a.center().y < b.center().y,
                            "urutan wrap chip sumber salah ({lang:?}/w={width}): {src_labels:?} -> {src_rects:?}"
                        );
                    }
                }

                // 3. Swatch warna aksen: urutan enum Accent::ALL dari kiri ke kanan.
                let ctx = egui::Context::default();
                let mut app = make_full_app(&ctx, lang, SettingsTab::Appearance);
                let _ = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let out = run_settings_frame(&ctx, &mut app, width, 2400.0);
                let mut circles = Vec::new();
                for cs in &out.shapes {
                    collect_circles(&cs.shape, &mut circles);
                }
                let swatch_xs: Vec<f32> = Accent::ALL
                    .iter()
                    .map(|accent| {
                        let [r, g, b] = accent.rgb();
                        let col = Color32::from_rgb(r, g, b);
                        circles
                            .iter()
                            .find(|(_, rad, fill)| (*rad - 8.0).abs() < 0.5 && *fill == col)
                            .unwrap_or_else(|| panic!("swatch {accent:?} tidak ditemukan ({lang:?}/w={width})"))
                            .0
                            .x
                    })
                    .collect();
                for w in swatch_xs.windows(2) {
                    assert!(
                        w[0] < w[1],
                        "urutan swatch aksen terbalik ({lang:?}/w={width}): {swatch_xs:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn kartu_mini_row_sejajar_divider_terlihat_dan_padding_seimbang() {
        for width in [740.0_f32, 640.0_f32] {
            let ctx = egui::Context::default();
            let mut app = make_full_app(&ctx, Lang::Id, SettingsTab::Music);
            let _ = run_settings_frame(&ctx, &mut app, width, 2400.0);
            let out = run_settings_frame(&ctx, &mut app, width, 2400.0);

            let mut cards = Vec::new();
            let mut hlines = Vec::new();
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_cards(&cs.shape, &mut cards);
                collect_hlines(&cs.shape, &mut hlines);
                collect_texts(&cs.shape, cs.clip_rect, &mut texts);
            }

            // Tab Musik harus punya 3 kartu sejajar: Lirik, Baris minimal, Override lagu.
            assert_eq!(
                cards.len(),
                3,
                "tab Musik harus punya 3 kartu (termasuk mini_row) pada w={width}, dapat {}",
                cards.len()
            );
            let base_left = cards[0].left();
            let base_right = cards[0].right();
            for (i, c) in cards.iter().enumerate() {
                assert!(
                    (c.left() - base_left).abs() < 1.0 && (c.right() - base_right).abs() < 1.0,
                    "kartu {i} tidak sejajar pada w={width}: {c:?} vs ({base_left}..{base_right})"
                );

                // Garis pemisah di dalam kartu harus selebar isi kartu & cukup terlihat (alpha >= 20).
                let inside_dividers: Vec<_> = hlines
                    .iter()
                    .filter(|(r, _, _)| c.contains(r.center()))
                    .collect();
                assert!(
                    !inside_dividers.is_empty(),
                    "kartu {i} tidak punya card_divider pada w={width}"
                );
                for (dr, sw, sc) in inside_dividers {
                    assert!(
                        dr.width() >= c.width() - 36.0,
                        "card_divider terlalu pendek di kartu {i}: {dr:?} vs card {c:?}"
                    );
                    assert!(
                        *sw >= 1.0 && sc.a() >= 20,
                        "card_divider terlalu tipis/transparan di kartu {i}: width={sw} color={sc:?}"
                    );
                }

                // Padding bawah baris terakhir tidak boleh jauh lebih besar dari padding atas.
                let inside_texts: Vec<_> = texts
                    .iter()
                    .filter(|(_, tr)| c.contains(tr.center()))
                    .collect();
                let min_top_entry = inside_texts
                    .iter()
                    .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
                    .unwrap();
                let max_bot_entry = inside_texts
                    .iter()
                    .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()))
                    .unwrap();
                let top_pad = min_top_entry.1.top() - c.top();
                let bot_pad = c.bottom() - max_bot_entry.1.bottom();
                assert!(
                    (bot_pad - top_pad).abs() <= 4.0,
                    "padding atas/bawah kartu {i} tidak seimbang pada w={width}: top={top_pad:.1} ({min_top_entry:?}) bot={bot_pad:.1} ({max_bot_entry:?}) card={c:?}"
                );
            }
        }
    }

    #[test]
    fn slider_trailing_fill_memakai_aksen_tema_termasuk_pomodoro() {
        for tab in [
            SettingsTab::Display,
            SettingsTab::Appearance,
            SettingsTab::Music,
            SettingsTab::Pomodoro,
        ] {
            let ctx = egui::Context::default();
            let mut app = make_full_app(&ctx, Lang::Id, tab);
            let accent = app.theme.accent;
            let _ = run_settings_frame(&ctx, &mut app, 740.0, 2400.0);
            let out = run_settings_frame(&ctx, &mut app, 740.0, 2400.0);

            let mut rects = Vec::new();
            for cs in &out.shapes {
                collect_filled_rects(&cs.shape, &mut rects);
            }
            assert!(
                !rects.iter().any(|(_, fill)| *fill == EGUI_DEFAULT_SELECTION_BLUE),
                "tab {tab:?} masih memakai warna biru bawaan egui untuk selection/slider"
            );
            assert!(
                rects
                    .iter()
                    .any(|(r, fill)| *fill == accent && r.height() >= 3.0 && r.height() <= 14.0),
                "tab {tab:?} tidak menampilkan trailing_fill slider berwarna aksen {accent:?}"
            );
        }
    }

    fn collect_text_wrap_widths(shape: &Shape, out: &mut Vec<(String, f32, Rect)>) {
        match shape {
            Shape::Text(t) => {
                let s = t.galley.text().to_owned();
                if !s.trim().is_empty() {
                    out.push((s, t.galley.job.wrap.max_width, t.visual_bounding_rect()));
                }
            }
            Shape::Vec(v) => {
                for s in v {
                    collect_text_wrap_widths(s, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn kolom_teks_kontrol_lebar_minimal_150px_pada_lebar_640() {
        let ctx = egui::Context::default();
        let mut app = make_full_app(&ctx, Lang::Id, SettingsTab::Music);
        let _ = run_settings_frame(&ctx, &mut app, 640.0, 2400.0);
        let out = run_settings_frame(&ctx, &mut app, 640.0, 2400.0);
        let mut wraps = Vec::new();
        for cs in &out.shapes {
            collect_text_wrap_widths(&cs.shape, &mut wraps);
        }

        for needle in [
            "Ukuran dasar baris lirik",
            "Skala ukuran huruf pada baris pill",
            "Lokal .lrc",
        ] {
            let (txt, max_w, r) = wraps
                .iter()
                .find(|(t, _, _)| t.contains(needle))
                .unwrap_or_else(|| panic!("teks keterangan '{needle}' tidak ditemukan"));
            assert!(
                *max_w >= 150.0,
                "kolom teks '{txt}' menyempit (wrap.max_width={max_w:.1}, rect_w={:.1}) pada lebar 640",
                r.width()
            );
        }

        let ctx = egui::Context::default();
        let mut app = make_full_app(&ctx, Lang::Id, SettingsTab::Display);
        let _ = run_settings_frame(&ctx, &mut app, 640.0, 2400.0);
        let out = run_settings_frame(&ctx, &mut app, 640.0, 2400.0);
        let mut wraps = Vec::new();
        for cs in &out.shapes {
            collect_text_wrap_widths(&cs.shape, &mut wraps);
        }
        let (txt, max_w, r) = wraps
            .iter()
            .find(|(t, _, _)| t.contains("Kiri, tengah, atau kanan"))
            .expect("keterangan Posisi notch tidak ditemukan");
        assert!(
            *max_w >= 150.0,
            "kolom teks '{txt}' menyempit (wrap.max_width={max_w:.1}, rect_w={:.1}) pada lebar 640",
            r.width()
        );
    }

    #[test]
    fn tab_tugas_tip_dan_statistik_terpisah_tanpa_emoji() {
        for width in [740.0_f32, 640.0_f32] {
            for lang in [Lang::Id, Lang::En] {
                let ctx = egui::Context::default();
                let mut app = make_full_app(&ctx, lang, SettingsTab::Todo);
                let out = run_settings_frame(&ctx, &mut app, width, 520.0);
                let texts = extract_texts(&out);
                let tip = noktah_core::i18n::t(lang, "settings.todo_tip");
                assert!(
                    !tip.contains('💡'),
                    "settings.todo_tip masih memuat emoji ({lang:?})"
                );
                let tip_r = texts
                    .iter()
                    .find(|(t, _)| t.contains("@HH:MM"))
                    .expect("tip @HH:MM tidak tampil")
                    .1;
                let stats_needle = noktah_core::i18n::t(lang, "settings.todo_stats_active");
                let stats_r = texts
                    .iter()
                    .find(|(t, _)| t.contains(stats_needle))
                    .expect("statistik tugas tidak tampil")
                    .1;
                assert!(
                    tip_r.top() >= stats_r.bottom() - 0.5,
                    "tip @HH:MM harus berada di bawah statistik ({lang:?}/w={width}): tip={tip_r:?} stats={stats_r:?}"
                );
            }
        }
    }
}
