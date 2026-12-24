//! Uji regresi popup_fit.

#[cfg(test)]
mod tests {
    use crate::app::{LyricsStatus, Noktah, NotchPage};
    use crate::presentation::layout;
    use eframe::egui::{self, pos2, Event, Id, PointerButton, Pos2, RawInput, Rect};
    use noktah_core::lrc::LrcLine;
    use noktah_core::model::{FocusTaskSummary, PomodoroMode, PomodoroPrompt, Todo};
    use noktah_core::Lang;

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(layout::OPEN_W, layout::OPEN_H));
    const CONTENT: Rect =
        Rect::from_min_max(pos2(16.0, 8.0), pos2(layout::OPEN_W - 16.0, layout::CONTENT_BOTTOM));

    fn collect_text_shapes(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                out.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_text_shapes(s, out);
                }
            }
            _ => {}
        }
    }

    fn run_page_frame(
        ctx: &egui::Context,
        app: &mut Noktah,
        events: Vec<Event>,
        mut draw: impl FnMut(&mut Noktah, &mut egui::Ui, Rect),
    ) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(Id::new("popup_fit_test_page"))
                    .fixed_pos(CONTENT.min)
                    .constrain(false)
                    .show(ctx, |ui| {
                        let mut page_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(CONTENT)
                                .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        );
                        page_ui.set_clip_rect(CONTENT);
                        draw(app, &mut page_ui, CONTENT);
                    });
            },
        )
    }

    fn simulate_click(
        ctx: &egui::Context,
        app: &mut Noktah,
        pos: Pos2,
        draw: fn(&mut Noktah, &mut egui::Ui, Rect),
    ) {
        let press = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let release = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_page_frame(ctx, app, press, draw);
        let _ = run_page_frame(ctx, app, release, draw);
        let _ = run_page_frame(ctx, app, vec![], draw);
    }

    fn make_music_app(ctx: &egui::Context, lang: Lang) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        app.lang = lang;
        app.settings.language = lang;
        app.current_page = NotchPage::Music;
        app.settings.lyrics_enabled = true;
        app.settings.lyric_offset_ms = 500;
        app.media.active = true;
        app.media.playing = true;
        app.media.title = "Judul Lagu Uji Panjang Sekali Untuk Marquee Dan Popup".into();
        app.media.artist = "Artis Uji".into();
        app.media.duration_ms = 180_000;
        app.media.position_ms = 12_000;
        app.open.pos = 1.0;
        app.open.target = 1.0;
        app.open_h.pos = 1.0;
        app.open_h.target = 1.0;
        app.lyrics_anim.pos = 1.0;
        app.lyrics_anim.target = 1.0;
        app.lyrics_provider = "LRCLIB".into();
        app.lyrics_synced = true;
        app.lyrics_status = LyricsStatus::Found;
        app.lyrics = (0..6)
            .map(|i| {
                LrcLine::new(
                    i as f64 * 4.0,
                    &format!("Baris lirik nomor {i} yang cukup panjang untuk menguji batas popup"),
                )
            })
            .collect();
        app.set_track_offset_ms(-250);
        // Pulihkan lirik setelah set_track_offset_ms.
        app.lyrics_provider = "LRCLIB".into();
        app.lyrics_synced = true;
        app.lyrics_status = LyricsStatus::Found;
        app.lyrics = (0..6)
            .map(|i| {
                LrcLine::new(
                    i as f64 * 4.0,
                    &format!("Baris lirik nomor {i} yang cukup panjang untuk menguji batas popup"),
                )
            })
            .collect();
        app
    }

    fn make_focus_app(ctx: &egui::Context, lang: Lang, mode: PomodoroMode) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        app.lang = lang;
        app.settings.language = lang;
        app.current_page = NotchPage::Pomodoro;
        app.focus_recap_mode = false;
        app.pomodoro.prompt = PomodoroPrompt::None;
        app.pomodoro.mode = mode;
        app.pomodoro.running = false;
        app.pomodoro.remaining_secs = 1500;
        app.todos = (0..12)
            .map(|i| Todo {
                id: format!("todo-{i}"),
                text: format!(
                    "Tugas fokus nomor {i} dengan judul yang sangat panjang sekali supaya wajib dipotong elipsis di popup"
                ),
                done: false,
                created_at: 0,
                due_at: None,
                notified_at: None,
            })
            .collect();
        app
    }

    #[test]
    fn music_controls_popup_fits_inside_panel_and_does_not_shift() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_music_app(&ctx, lang);
            app.music_menu_open = true;
            app.music_pins_open = false;

            let popup_id = Id::new("music_controls_popup");
            let mut rect_f2 = None;
            let mut rect_f4 = None;
            for frame in 0..4 {
                let _ = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_music);
                let r = ctx.memory(|m| m.area_rect(popup_id));
                if frame == 1 {
                    rect_f2 = r;
                } else if frame == 3 {
                    rect_f4 = r;
                }
            }

            let rect = rect_f4.expect("music_controls_popup area_rect harus ada");
            let first = rect_f2.expect("music_controls_popup area_rect frame 2 harus ada");
            assert!(
                (first.min - rect.min).length() < 0.01,
                "egui menggeser music_controls_popup ({lang:?}): {first:?} -> {rect:?}"
            );
            assert!(
                rect.top() >= CONTENT.top() + 0.375,
                "atas popup keluar batas ({lang:?}): {rect:?} vs {CONTENT:?}"
            );
            assert!(
                rect.bottom() + 0.375 <= CONTENT.bottom() + 0.01,
                "bawah popup (termasuk stroke) menembus CONTENT_BOTTOM ({lang:?}): {rect:?} vs {CONTENT:?}"
            );
            assert!(
                rect.left() >= CONTENT.left() + 0.375 && rect.right() + 0.375 <= CONTENT.right() + 0.01,
                "sisi horizontal popup keluar batas ({lang:?}): {rect:?} vs {CONTENT:?}"
            );
        }
    }

    #[test]
    fn music_pins_drawer_fits_inside_panel_and_keeps_unpin_inside_width() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_music_app(&ctx, lang);
            for i in 0..6 {
                let line = LrcLine::new(
                    i as f64 * 4.0,
                    &format!(
                        "Baris lirik sematan sangat panjang nomor {i} yang pasti melebihi lebar drawer sematan"
                    ),
                );
                app.toggle_pin_lyric(&line);
            }
            app.music_menu_open = false;
            app.music_pins_open = true;

            let popup_id = Id::new("music_pins_drawer");
            let mut rect_f2 = None;
            let mut rect_f4 = None;
            let mut out = egui::FullOutput::default();
            for frame in 0..4 {
                out = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_music);
                let r = ctx.memory(|m| m.area_rect(popup_id));
                if frame == 1 {
                    rect_f2 = r;
                } else if frame == 3 {
                    rect_f4 = r;
                }
            }

            let rect = rect_f4.expect("music_pins_drawer area_rect harus ada");
            let first = rect_f2.expect("music_pins_drawer area_rect frame 2 harus ada");
            assert!(
                (first.min - rect.min).length() < 0.01,
                "egui menggeser music_pins_drawer ({lang:?}): {first:?} -> {rect:?}"
            );
            assert!(
                rect.top() >= CONTENT.top() + 0.375
                    && rect.bottom() + 0.375 <= CONTENT.bottom() + 0.01,
                "tinggi drawer menembus batas ({lang:?}): {rect:?} vs {CONTENT:?}"
            );
            assert!(
                rect.left() >= CONTENT.left() + 0.375 && rect.right() + 0.375 <= CONTENT.right() + 0.01,
                "lebar drawer menembus batas ({lang:?}): {rect:?} vs {CONTENT:?}"
            );

            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let unpin_label = noktah_core::i18n::t(lang, "music.unpin");
            let unpin_rects: Vec<Rect> = texts
                .iter()
                .filter(|(t, _)| t == unpin_label)
                .map(|(_, r)| *r)
                .collect();
            assert!(
                !unpin_rects.is_empty(),
                "tombol unpin '{unpin_label}' harus terlihat ({lang:?}): {texts:?}"
            );
            for ur in &unpin_rects {
                assert!(
                    ur.left() >= rect.left() && ur.right() <= rect.right() + 0.5,
                    "tombol unpin keluar dari popup ({lang:?}): {ur:?} vs {rect:?}"
                );
            }
            let src_rects: Vec<Rect> = texts
                .iter()
                .filter(|(t, _)| t == "LRCLIB")
                .map(|(_, r)| *r)
                .collect();
            assert!(
                !src_rects.is_empty(),
                "label sumber harus terlihat ({lang:?})"
            );
            assert!(
                src_rects[0].right() <= unpin_rects[0].left() + 1.0,
                "urutan kanan-ke-kiri salah ({lang:?}): src={:?} unpin={:?}",
                src_rects[0],
                unpin_rects[0]
            );
            assert!(
                texts.iter().any(|(t, r)| t.contains("Baris lirik sematan")
                    && t.contains('…')
                    && r.left() >= rect.left() - 0.5
                    && r.right() <= src_rects[0].left() + 1.0),
                "teks pin panjang harus dipotong elipsis di kiri label sumber ({lang:?}): {texts:?}"
            );
        }
    }

    #[test]
    fn focus_task_picker_fits_inside_panel_truncates_and_handles_clicks() {
        for (lang, mode) in [
            (Lang::Id, PomodoroMode::Focus),
            (Lang::Id, PomodoroMode::LongBreak),
            (Lang::En, PomodoroMode::Focus),
            (Lang::En, PomodoroMode::LongBreak),
        ] {
            let ctx = egui::Context::default();
            let mut app = make_focus_app(&ctx, lang, mode);
            let picker_id = Id::new("focus_task_picker_open");
            let area_id = Id::new("focus_task_picker_area");
            ctx.data_mut(|d| d.insert_temp(picker_id, true));

            let mut rect_f2 = None;
            let mut rect_f4 = None;
            let mut out = egui::FullOutput::default();
            for frame in 0..4 {
                out = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_pomodoro);
                let r = ctx.memory(|m| m.area_rect(area_id));
                if frame == 1 {
                    rect_f2 = r;
                } else if frame == 3 {
                    rect_f4 = r;
                }
            }

            let rect = rect_f4.expect("focus_task_picker_area area_rect harus ada");
            let first = rect_f2.expect("focus_task_picker_area frame 2 harus ada");
            assert!(
                (first.min - rect.min).length() < 0.01,
                "egui menggeser popup focus ({lang:?}/{mode:?}): {first:?} -> {rect:?}"
            );
            assert!(
                rect.top() >= CONTENT.top() + 0.5
                    && rect.bottom() + 0.5 <= CONTENT.bottom() + 0.01,
                "tinggi popup focus menembus batas ({lang:?}/{mode:?}): {rect:?} vs {CONTENT:?}"
            );
            assert!(
                rect.left() >= CONTENT.left() + 0.5
                    && rect.right() + 0.5 <= CONTENT.right() + 0.01,
                "lebar popup focus menembus batas ({lang:?}/{mode:?}): {rect:?} vs {CONTENT:?}"
            );
            assert!(
                rect.height() >= 80.0,
                "tinggi popup focus terlalu pendek ({lang:?}/{mode:?}): {rect:?}"
            );

            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let chip_text = noktah_core::i18n::t(lang, "focus.task_link");
            let chip_rect = texts
                .iter()
                .find(|(t, _)| t == chip_text)
                .map(|(_, r)| *r)
                .expect("label chip tautkan tugas harus ada");
            assert!(
                !rect.intersects(chip_rect),
                "popup focus menutupi chip ({lang:?}/{mode:?}): popup={rect:?} chip={chip_rect:?}"
            );
            assert!(
                texts.iter().any(|(t, r)| t.contains("Tugas fokus")
                    && t.contains('…')
                    && r.left() >= rect.left() - 0.5
                    && r.right() <= rect.right() + 0.5),
                "judul tugas panjang di popup harus dipotong elipsis ({lang:?}/{mode:?}): {texts:?}"
            );

            // Klik di area non-interaktif di dalam popup (judul) tidak boleh menutup atau menembus timer.
            let inside_header = pos2(rect.center().x, rect.top() + 10.0);
            simulate_click(&ctx, &mut app, inside_header, Noktah::draw_page_pomodoro);
            let still_open = ctx.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false);
            assert!(still_open, "klik di dalam popup tidak boleh menutup ({lang:?}/{mode:?})");
            assert!(!app.pomodoro.running, "klik di dalam popup tidak boleh menembus kontrol timer");
            assert!(
                app.pomodoro.linked_task_id.is_none(),
                "klik judul popup tidak boleh memilih tugas"
            );

            // Klik tepat di posisi tombol Mulai yang tertutup popup tidak boleh menyalakan timer.
            let start_label = noktah_core::i18n::t(lang, "focus.start");
            if let Some((_, start_rect)) = texts.iter().find(|(t, _)| t == start_label) {
                if rect.contains(start_rect.center()) {
                    simulate_click(&ctx, &mut app, start_rect.center(), Noktah::draw_page_pomodoro);
                    assert!(
                        !app.pomodoro.running,
                        "klik popup di atas tombol Mulai tidak boleh menembus ({lang:?}/{mode:?})"
                    );
                    // Jika klik mengenai baris tugas, buka lagi agar alur outside_click ikut teruji.
                    ctx.data_mut(|d| d.insert_temp(picker_id, true));
                    let _ = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_pomodoro);
                }
            }

            // Klik di luar popup dan di luar chip menutup popup.
            let outside_pos = if rect.left() > CONTENT.center().x {
                pos2(CONTENT.left() + 20.0, CONTENT.center().y)
            } else {
                pos2(CONTENT.right() - 20.0, CONTENT.center().y)
            };
            assert!(
                !rect.contains(outside_pos) && !chip_rect.contains(outside_pos),
                "titik uji outside harus di luar popup dan chip"
            );
            simulate_click(&ctx, &mut app, outside_pos, Noktah::draw_page_pomodoro);
            let after_outside = ctx.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false);
            assert!(
                !after_outside,
                "klik luar harus menutup popup ({lang:?}/{mode:?}): rect={rect:?} chip={chip_rect:?} outside={outside_pos:?}"
            );

            // Klik chip membuka lalu menutup kembali (toggle).
            simulate_click(&ctx, &mut app, chip_rect.center(), Noktah::draw_page_pomodoro);
            assert!(
                ctx.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false),
                "klik chip harus membuka popup ({lang:?}/{mode:?})"
            );
            simulate_click(&ctx, &mut app, chip_rect.center(), Noktah::draw_page_pomodoro);
            assert!(
                !ctx.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false),
                "klik chip kedua harus menutup popup ({lang:?}/{mode:?})"
            );
        }
    }

    #[test]
    fn focus_recap_keeps_metric_visible_with_long_title() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_focus_app(&ctx, lang, PomodoroMode::Focus);
            app.focus_recap_mode = true;
            app.pomodoro.sessions_today = 3;
            app.pomodoro.focus_secs_today = 4500;
            app.pomodoro.task_summaries_today = vec![FocusTaskSummary {
                task_id: Some("todo-0".into()),
                task_title: "Judul tugas rekap yang sangat panjang sekali sampai melebihi lebar satu baris penuh di panel notch".into(),
                sessions: 3,
                focus_secs: 4500,
            }];

            let mut out = egui::FullOutput::default();
            for _ in 0..2 {
                out = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_pomodoro);
            }
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let metric_rect = texts
                .iter()
                .find(|(t, _)| t == "3x • 1h 15m")
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("metrik recap tidak terlihat ({lang:?}): {texts:?}"));
            assert!(
                metric_rect.left() >= CONTENT.left()
                    && metric_rect.right() <= CONTENT.right() + 0.5,
                "metrik recap keluar batas ({lang:?}): {metric_rect:?} vs {CONTENT:?}"
            );
            let title_entry = texts
                .iter()
                .find(|(t, _)| t.contains("Judul tugas rekap"))
                .expect("judul recap harus terlihat");
            assert!(
                title_entry.0.contains('…'),
                "judul recap panjang harus dipotong elipsis ({lang:?}): {:?}",
                title_entry.0
            );
            assert!(
                title_entry.1.right() <= metric_rect.left() + 0.5,
                "judul recap menimpa metrik ({lang:?}): title={:?} metric={:?}",
                title_entry.1,
                metric_rect
            );
        }
    }

    #[test]
    fn focus_id_segmented_and_music_empty_lyrics_i18n() {
        // Focus ID: teks segmented lebih panjang harus muat tanpa menimpa tombol Reset/Mulai.
        let ctx = egui::Context::default();
        let mut app = make_focus_app(&ctx, Lang::Id, PomodoroMode::Focus);
        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            out = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_pomodoro);
        }
        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
        }
        for key in [
            "focus.header",
            "focus.tab_recap",
            "focus.tab_timer",
            "focus.ready_when",
            "focus.session_work",
            "focus.seg_focus",
            "focus.seg_short",
            "focus.seg_long",
            "focus.start",
            "focus.reset",
        ] {
            let expected = noktah_core::i18n::t(Lang::Id, key);
            assert!(
                texts.iter().any(|(t, _)| t == expected),
                "string i18n '{key}' -> '{expected}' tidak ditemukan: {texts:?}"
            );
        }
        let seg_long_r = texts
            .iter()
            .find(|(t, _)| t == noktah_core::i18n::t(Lang::Id, "focus.seg_long"))
            .unwrap()
            .1;
        let reset_r = texts
            .iter()
            .find(|(t, _)| t == noktah_core::i18n::t(Lang::Id, "focus.reset"))
            .unwrap()
            .1;
        let start_r = texts
            .iter()
            .find(|(t, _)| t == noktah_core::i18n::t(Lang::Id, "focus.start"))
            .unwrap()
            .1;
        assert!(
            seg_long_r.right() < reset_r.left(),
            "segmented ID menimpa tombol Reset: seg_long={seg_long_r:?} reset={reset_r:?}"
        );
        assert!(
            reset_r.right() < start_r.left() && start_r.right() <= CONTENT.right() + 0.5,
            "tombol Reset/Mulai ID keluar batas: reset={reset_r:?} start={start_r:?} content={CONTENT:?}"
        );

        // Music empty lyrics i18n untuk ID & EN.
        for lang in [Lang::Id, Lang::En] {
            for (status, key) in [
                (LyricsStatus::Searching, "music.searching"),
                (LyricsStatus::NotFound, "music.no_lyrics"),
                (LyricsStatus::Idle, "music.lyrics_idle"),
            ] {
                let ctx = egui::Context::default();
                let mut app = make_music_app(&ctx, lang);
                app.lyrics.clear();
                app.lyrics_status = status;
                let mut out = egui::FullOutput::default();
                for _ in 0..2 {
                    out = run_page_frame(&ctx, &mut app, vec![], Noktah::draw_page_music);
                }
                let mut texts = Vec::new();
                for cs in &out.shapes {
                    collect_text_shapes(&cs.shape, &mut texts);
                }
                let expected = noktah_core::i18n::t(lang, key);
                assert!(
                    texts.iter().any(|(t, _)| t == expected),
                    "string i18n '{key}' ({lang:?}) -> '{expected}' tidak ditemukan: {texts:?}"
                );
            }
        }
    }
}
