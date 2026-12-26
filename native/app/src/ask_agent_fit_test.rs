//! Uji tata letak halaman Ask dan Agent di area konten 500x148 (x16..484 y8..132).

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, NotchPage};
    use crate::presentation::{layout, style};
    use eframe::egui::{self, pos2, Color32, Event, Id, RawInput, Rect};
    use noktah_core::model::{AgentStatus, ChatMessage, PermissionRequest, Role};
    use noktah_core::Lang;

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(layout::OPEN_W, layout::OPEN_H));
    const CONTENT: Rect = Rect::from_min_max(
        pos2(16.0, 8.0),
        pos2(layout::OPEN_W - 16.0, layout::CONTENT_BOTTOM),
    );
    const AMBER: Color32 = Color32::from_rgb(245, 158, 11);

    fn collect_text_shapes(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect, Color32)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let col = t
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|s| s.format.color)
                    .unwrap_or(t.fallback_color);
                out.push((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect(),
                    col,
                ));
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_text_shapes(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_rect_shapes(
        shape: &egui::epaint::Shape,
        out: &mut Vec<(Rect, Color32, Color32, f32)>,
    ) {
        match shape {
            egui::epaint::Shape::Rect(r) => {
                out.push((r.rect, r.fill, r.stroke.color, r.stroke.width));
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_rect_shapes(s, out);
                }
            }
            _ => {}
        }
    }

    fn make_app(ctx: &egui::Context, lang: Lang, page: NotchPage) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        app.lang = lang;
        app.settings.language = lang;
        app.current_page = page;
        app.open.pos = 1.0;
        app.open.target = 1.0;
        app.open_h.pos = 1.0;
        app.open_h.target = 1.0;
        app.api_key = "test-api-key".to_string();
        app
    }

    fn run_page_frame(
        ctx: &egui::Context,
        app: &mut Noktah,
        events: Vec<Event>,
        is_ask: bool,
    ) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(Id::new("ask_agent_fit_area"))
                    .fixed_pos(CONTENT.min)
                    .constrain(false)
                    .fade_in(false)
                    .show(ctx, |ui| {
                        // Samakan dengan root di `shell/render.rs:630-634`.
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            CONTENT.size(),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_clip_rect(CONTENT);
                                if is_ask {
                                    app.draw_page_ai(ui, CONTENT);
                                } else {
                                    app.draw_page_agent(ui, CONTENT);
                                }
                            },
                        );
                    });
            },
        )
    }

    fn render_settled(ctx: &egui::Context, app: &mut Noktah, is_ask: bool) -> egui::FullOutput {
        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            out = run_page_frame(ctx, app, vec![], is_ask);
        }
        out
    }

    fn find_ask_input_rect(rects: &[(Rect, Color32, Color32, f32)], theme_surface: Color32) -> Rect {
        rects
            .iter()
            .find(|(r, fill, _, _)| {
                *fill == theme_surface && r.width() > 300.0 && (r.height() - 32.0).abs() < 0.5
            })
            .map(|(r, _, _, _)| *r)
            .unwrap_or_else(|| panic!("pil input Ask tidak ditemukan: {rects:?}"))
    }

    #[test]
    fn ask_kosong_muat_input_dan_chip_terlihat() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_app(&ctx, lang, NotchPage::Ask);
            let out = render_settled(&ctx, &mut app, true);

            let mut texts = Vec::new();
            let mut rects = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
                collect_rect_shapes(&cs.shape, &mut rects);
            }

            let input_rect = find_ask_input_rect(&rects, app.theme.surface);
            assert!(
                input_rect.bottom() <= CONTENT.bottom() + 0.5,
                "input Ask kosong keluar bawah ({lang:?}): {input_rect:?} > {}",
                CONTENT.bottom()
            );

            // Placeholder berasal dari i18n dan memakai warna `widgets::hint`.
            let ph_lbl = noktah_core::i18n::t(lang, "ai.placeholder");
            let ph = texts
                .iter()
                .find(|(t, _, _)| t == ph_lbl)
                .unwrap_or_else(|| panic!("hint '{ph_lbl}' tidak ditemukan ({lang:?}): {texts:?}"));
            assert!(
                ph.1.bottom() <= CONTENT.bottom() + 0.5,
                "hint Ask terpotong ({lang:?}): {:?}",
                ph.1
            );
            assert_eq!(
                ph.2,
                crate::presentation::widgets::hint_color(&app.theme),
                "hint harus memakai widgets::hint"
            );

            // Judul kosong dari i18n terlihat dan di dalam area.
            let empty_title = noktah_core::i18n::t(lang, "ai.empty_title");
            let title_entry = texts
                .iter()
                .find(|(t, _, _)| t == empty_title)
                .unwrap_or_else(|| {
                    panic!("judul kosong '{empty_title}' tidak ditemukan ({lang:?}): {texts:?}")
                });
            assert!(
                title_entry.1.top() >= CONTENT.top() - 0.5
                    && title_entry.1.bottom() <= input_rect.top() + 0.5,
                "judul kosong di luar area ({lang:?}): {:?}",
                title_entry.1
            );

            // Keterangan kosong (boleh terelipsis) berada di baris yang sama & dalam batas kanan.
            let empty_desc_prefix: String = noktah_core::i18n::t(lang, "ai.empty_desc")
                .chars()
                .take(12)
                .collect();
            let desc_entry = texts
                .iter()
                .find(|(t, _, _)| t.starts_with(&empty_desc_prefix))
                .unwrap_or_else(|| {
                    panic!("keterangan kosong tidak ditemukan ({lang:?}): {texts:?}")
                });
            assert!(
                desc_entry.1.right() <= CONTENT.right() + 0.5,
                "keterangan kosong melebar keluar ({lang:?}): {:?}",
                desc_entry.1
            );
            assert!(
                (desc_entry.1.center().y - title_entry.1.center().y).abs() < 8.0,
                "judul dan keterangan kosong harus satu baris ({lang:?}): title={:?} desc={:?}",
                title_entry.1,
                desc_entry.1
            );

            // Semua chip aksi cepat terlihat di atas baris input tanpa gulir.
            for key in ["ai.quick_translate", "ai.quick_summarize", "ai.quick_explain"] {
                let lbl = noktah_core::i18n::t(lang, key);
                let chip = texts
                    .iter()
                    .find(|(t, _, _)| t == lbl)
                    .unwrap_or_else(|| {
                        panic!("chip '{lbl}' tidak terlihat ({lang:?}): {texts:?}")
                    });
                assert!(
                    chip.1.top() >= 40.0 && chip.1.bottom() <= input_rect.top() + 0.5,
                    "chip '{lbl}' terpotong ({lang:?}): chip={:?} input_top={}",
                    chip.1,
                    input_rect.top()
                );
            }
        }
    }

    #[test]
    fn ask_berisi_muat_input_dan_jarak_copy_s2() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_app(&ctx, lang, NotchPage::Ask);
            app.chat = vec![
                ChatMessage {
                    id: "m1".into(),
                    role: Role::User,
                    content: "Halo, bantu jelaskan egui ScrollArea".into(),
                    at: 1,
                },
                ChatMessage {
                    id: "m2".into(),
                    role: Role::Assistant,
                    content: "Gunakan min_scrolled_height(0.0) agar tidak mendorong input.".into(),
                    at: 2,
                },
            ];

            let out = render_settled(&ctx, &mut app, true);
            let mut rects = Vec::new();
            for cs in &out.shapes {
                collect_rect_shapes(&cs.shape, &mut rects);
            }
            let input_rect = find_ask_input_rect(&rects, app.theme.surface);
            assert!(
                input_rect.bottom() <= CONTENT.bottom() + 0.5,
                "input Ask berisi keluar bawah ({lang:?}): {input_rect:?} > {}",
                CONTENT.bottom()
            );

            // Cari bubble asisten lalu arahkan kursor ke sana agar chip salin muncul.
            let bubble_rect = rects
                .iter()
                .find(|(r, fill, _, _)| *fill == app.theme.fill2 && r.width() > 60.0)
                .map(|(r, _, _, _)| *r)
                .unwrap_or_else(|| panic!("bubble asisten tidak ditemukan ({lang:?})"));

            // `ui.rect_contains_pointer` memakai posisi pointer & layer hasil frame sebelumnya.
            let _ = run_page_frame(
                &ctx,
                &mut app,
                vec![Event::PointerMoved(bubble_rect.center())],
                true,
            );
            let out_hover = run_page_frame(&ctx, &mut app, vec![], true);
            let mut htexts = Vec::new();
            let mut hrects = Vec::new();
            for cs in &out_hover.shapes {
                collect_text_shapes(&cs.shape, &mut htexts);
                collect_rect_shapes(&cs.shape, &mut hrects);
            }

            let copy_lbl = noktah_core::i18n::t(lang, "ai.copy");
            let copy_text = htexts
                .iter()
                .find(|(t, _, _)| t == copy_lbl)
                .unwrap_or_else(|| {
                    panic!("tombol '{copy_lbl}' tidak muncul saat hover ({lang:?}): {htexts:?}")
                });
            let copy_bg = hrects
                .iter()
                .find(|(r, _, _, _)| r.contains(copy_text.1.center()) && r.width() < 100.0)
                .map(|(r, _, _, _)| *r)
                .unwrap_or_else(|| panic!("latar tombol salin tidak ditemukan ({lang:?})"));

            let gap = copy_bg.left() - bubble_rect.right();
            assert!(
                gap >= style::S2 - 0.5,
                "jarak bubble ke tombol salin kurang dari S2 ({lang:?}): gap={gap:.2} bubble={bubble_rect:?} copy={copy_bg:?}"
            );
        }
    }

    #[test]
    fn agent_permission_kotak_detail_dan_jarak_tombol() {
        let ctx = egui::Context::default();
        let mut app = make_app(&ctx, Lang::En, NotchPage::Agent);
        app.agent.active = true;
        app.agent.session_title = "Sesi Refaktor UI Panjang Sekali Untuk Tes Elipsis".into();
        app.agent.status = AgentStatus::AwaitingApproval(PermissionRequest {
            request_id: "req-1".into(),
            tool_name: "mcp__very_long_server_name__execute_shell_command".into(),
            tool_input: serde_json::json!({
                "command": "line1: echo satu\nline2: echo dua\nline3: echo tiga\nline4: echo empat\nline5: echo lima\nline6: echo enam"
            }),
            suggestions: vec![],
            session_title: Some("Judul Sesi Sangat Panjang Sekali Untuk Menguji Elipsis".into()),
        });

        let out = render_settled(&ctx, &mut app, false);
        let mut texts = Vec::new();
        let mut rects = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
            collect_rect_shapes(&cs.shape, &mut rects);
        }

        // Header sejajar x=16 memakai page_header.
        let header = texts
            .iter()
            .find(|(t, _, _)| t == "AGENT")
            .unwrap_or_else(|| panic!("header AGENT tidak ditemukan: {texts:?}"));
        assert!(
            (header.1.left() - CONTENT.left()).abs() <= 2.0,
            "header AGENT tidak sejajar x=16: {:?}",
            header.1
        );

        // Nama tool dibersihkan dengan mini::clean_tool_name & dielipsis.
        assert!(
            texts.iter().any(|(t, _, _)| t.contains("execute_shell_command")),
            "nama tool bersih tidak ditemukan: {texts:?}"
        );
        assert!(
            !texts.iter().any(|(t, _, _)| t.contains("mcp__very_long_server_name__")),
            "prefix MCP seharusnya dibersihkan: {texts:?}"
        );
        let meta = texts
            .iter()
            .find(|(t, _, _)| t.contains("execute_shell_command"))
            .unwrap();
        assert!(
            meta.1.right() <= CONTENT.right() + 0.5,
            "baris metadata tool keluar kanan: {:?}",
            meta.1
        );

        // Allow / Deny berjarak >= 8 px (S2).
        let allow_txt = texts
            .iter()
            .find(|(t, _, _)| t == "Allow (Alt+Y)")
            .unwrap_or_else(|| panic!("tombol Allow tidak ditemukan: {texts:?}"));
        let deny_txt = texts
            .iter()
            .find(|(t, _, _)| t == "Deny (Alt+D)")
            .unwrap_or_else(|| panic!("tombol Deny tidak ditemukan: {texts:?}"));
        let allow_rect = rects
            .iter()
            .find(|(r, _, _, _)| r.contains(allow_txt.1.center()) && r.height() >= 14.0 && r.width() < 160.0)
            .map(|(r, _, _, _)| *r)
            .unwrap();
        let deny_rect = rects
            .iter()
            .find(|(r, _, _, _)| r.contains(deny_txt.1.center()) && r.height() >= 14.0 && r.width() < 160.0)
            .map(|(r, _, _, _)| *r)
            .unwrap();
        let btn_gap = deny_rect.left() - allow_rect.right();
        assert!(
            btn_gap >= style::S2 - 0.5,
            "Allow/Deny harus berjarak >= 8 px, dapat {btn_gap:.2} (allow={allow_rect:?}, deny={deny_rect:?})"
        );

        // Kotak detail amber utuh di dalam y <= 132 dan selebar konten.
        let detail_rect = rects
            .iter()
            .find(|(_, _, stroke_col, stroke_w)| *stroke_col == AMBER && *stroke_w > 0.0)
            .map(|(r, _, _, _)| *r)
            .unwrap_or_else(|| panic!("kotak detail amber tidak ditemukan: {rects:?}"));
        assert!(
            detail_rect.bottom() <= CONTENT.bottom() + 0.5,
            "kotak detail Agent keluar bawah: {detail_rect:?} > {}",
            CONTENT.bottom()
        );
        assert!(
            detail_rect.left() <= CONTENT.left() + 1.0
                && detail_rect.right() >= CONTENT.right() - 1.0,
            "kotak detail Agent harus selebar konten: {detail_rect:?} vs {CONTENT:?}"
        );

        // Minimal 2 baris perintah terlihat di dalam bingkai.
        let cmd_text = texts
            .iter()
            .find(|(t, _, _)| t.contains("line1: echo satu"))
            .unwrap_or_else(|| panic!("isi perintah tidak ditemukan: {texts:?}"));
        assert!(
            cmd_text.1.top() >= detail_rect.top() && detail_rect.bottom() - cmd_text.1.top() >= 24.0,
            "ruang terlihat untuk perintah terlalu sempit (<2 baris): detail={detail_rect:?} text={:?}",
            cmd_text.1
        );
        assert!(
            texts
                .iter()
                .any(|(t, _, _)| t.contains("line2: echo dua")),
            "baris perintah kedua harus terlihat di dalam bingkai: {texts:?}"
        );
    }

    #[test]
    fn agent_summary_dan_error_panjang_dielipsis() {
        let ctx = egui::Context::default();
        let mut app = make_app(&ctx, Lang::Id, NotchPage::Agent);
        app.agent.active = true;
        app.agent.status = AgentStatus::Completed {
            summary: "Ringkasan hasil pekerjaan sangat panjang sekali sehingga wajib dipotong dengan elipsis agar tidak menembus tepi kanan panel notch".into(),
            last_message: "Baris satu jawaban lengkap\n\nBaris dua\n\nBaris tiga\n\nBaris empat".into(),
            timestamp: 0,
        };
        let out = render_settled(&ctx, &mut app, false);
        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
        }
        let sum_entry = texts
            .iter()
            .find(|(t, _, _)| t.starts_with('✔'))
            .unwrap_or_else(|| panic!("summary tidak ditemukan: {texts:?}"));
        assert!(
            sum_entry.0.contains('…') && sum_entry.1.right() <= CONTENT.right() + 0.5,
            "summary panjang harus dielipsis dan muat: {sum_entry:?}"
        );

        app.agent.status = AgentStatus::Error {
            message: "Kesalahan sangat panjang sekali ketika menjalankan perintah shell pada lingkungan produksi sehingga wajib dipotong elipsis di kartu status atas".into(),
            timestamp: 0,
        };
        let out_err = render_settled(&ctx, &mut app, false);
        let mut etexts = Vec::new();
        let mut erect = Vec::new();
        for cs in &out_err.shapes {
            collect_text_shapes(&cs.shape, &mut etexts);
            collect_rect_shapes(&cs.shape, &mut erect);
        }
        let err_entry = etexts
            .iter()
            .find(|(t, _, _)| t.starts_with("Kesalahan sangat panjang"))
            .unwrap_or_else(|| panic!("pesan error pendek tidak ditemukan: {etexts:?}"));
        assert!(
            err_entry.0.contains('…') && err_entry.1.right() <= CONTENT.right() + 0.5,
            "error panjang harus dielipsis dan muat: {err_entry:?}"
        );
        let err_box = erect
            .iter()
            .find(|(_, _, sc, sw)| *sc == Color32::from_rgb(239, 68, 68) && *sw > 0.0)
            .map(|(r, _, _, _)| *r)
            .unwrap();
        assert!(
            err_box.bottom() <= CONTENT.bottom() + 0.5,
            "kotak detail error keluar bawah: {err_box:?}"
        );
    }
}
