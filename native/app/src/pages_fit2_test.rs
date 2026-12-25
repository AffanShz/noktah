//! Uji regresi tata letak halaman System, Home, Focus, dan Tasks.

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, NotchPage, TasksView};
    use crate::presentation::layout;
    use crate::presentation::style;
    use crate::presentation::theme::Theme;
    use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, RawInput, Rect};
    use noktah_core::model::{PomodoroMode, PomodoroPrompt, Todo, WeatherNow};
    use noktah_core::reminders::{ReminderHistoryEntry, ReminderOutcome};
    use noktah_core::tile::{CustomTile, TileTone};
    use noktah_core::{CalendarEvent, HomeWidget, Lang};

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(layout::OPEN_W, layout::OPEN_H));
    const CONTENT: Rect =
        Rect::from_min_max(pos2(16.0, 8.0), pos2(layout::OPEN_W - 16.0, layout::CONTENT_BOTTOM));

    #[derive(Clone, Debug)]
    enum FlatShape {
        Text {
            text: String,
            rect: Rect,
            color: Color32,
            order: usize,
        },
        RectShape {
            rect: Rect,
            rounding: f32,
        },
        CircleStroke {
            center: Pos2,
            radius: f32,
            stroke_w: f32,
        },
        Mesh {
            points: Vec<Pos2>,
            alpha: u8,
            order: usize,
        },
        Line {
            points: Vec<Pos2>,
            alpha: u8,
            order: usize,
        },
    }

    fn flatten_shapes(shape: &egui::epaint::Shape, out: &mut Vec<FlatShape>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let order = out.len();
                let color = t.override_text_color.unwrap_or_else(|| {
                    t.galley
                        .job
                        .sections
                        .first()
                        .map(|s| s.format.color)
                        .filter(|c| *c != Color32::PLACEHOLDER)
                        .unwrap_or(t.fallback_color)
                });
                out.push(FlatShape::Text {
                    text: t.galley.text().to_owned(),
                    rect: t.visual_bounding_rect(),
                    color,
                    order,
                });
            }
            egui::epaint::Shape::Rect(r) => {
                out.push(FlatShape::RectShape {
                    rect: r.rect,
                    rounding: r.rounding.nw,
                });
            }
            egui::epaint::Shape::Circle(c) if c.stroke.width > 0.0 => {
                out.push(FlatShape::CircleStroke {
                    center: c.center,
                    radius: c.radius,
                    stroke_w: c.stroke.width,
                });
            }
            egui::epaint::Shape::Mesh(m) => {
                let order = out.len();
                let points = m.vertices.iter().map(|v| v.pos).collect();
                let alpha = m.vertices.first().map(|v| v.color.a()).unwrap_or(0);
                out.push(FlatShape::Mesh {
                    points,
                    alpha,
                    order,
                });
            }
            egui::epaint::Shape::Path(p) => {
                let order = out.len();
                let alpha = match p.stroke.color {
                    egui::epaint::ColorMode::Solid(c) => c.a(),
                    egui::epaint::ColorMode::UV(_) => 255,
                };
                out.push(FlatShape::Line {
                    points: p.points.clone(),
                    alpha,
                    order,
                });
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    flatten_shapes(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_flat(out: &egui::FullOutput) -> Vec<FlatShape> {
        let mut flat = Vec::new();
        for cs in &out.shapes {
            flatten_shapes(&cs.shape, &mut flat);
        }
        flat
    }

    fn run_page(
        ctx: &egui::Context,
        app: &mut Noktah,
        id: &'static str,
        mut draw: impl FnMut(&mut Noktah, &mut egui::Ui, Rect),
    ) -> Vec<FlatShape> {
        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            out = ctx.run(
                RawInput {
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    egui::Area::new(Id::new(id))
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
            );
        }
        collect_flat(&out)
    }

    fn inside_rounded_rect(p: Pos2, r: Rect, rad: f32, eps: f32) -> bool {
        if p.x < r.left() - eps
            || p.x > r.right() + eps
            || p.y < r.top() - eps
            || p.y > r.bottom() + eps
        {
            return false;
        }
        let rad = rad.min(r.width() * 0.5).min(r.height() * 0.5);
        let cx = if p.x < r.left() + rad {
            r.left() + rad
        } else if p.x > r.right() - rad {
            r.right() - rad
        } else {
            return true;
        };
        let cy = if p.y < r.top() + rad {
            r.top() + rad
        } else if p.y > r.bottom() - rad {
            r.bottom() - rad
        } else {
            return true;
        };
        let dx = p.x - cx;
        let dy = p.y - cy;
        (dx * dx + dy * dy).sqrt() <= rad + eps
    }

    fn find_card_rects(shapes: &[FlatShape]) -> Vec<Rect> {
        let mut cards: Vec<Rect> = shapes
            .iter()
            .filter_map(|s| match s {
                FlatShape::RectShape { rect, rounding, .. }
                    if (*rounding - style::R_CARD).abs() < 0.5 && rect.height() >= 50.0 =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .collect();
        cards.sort_by(|a, b| a.left().total_cmp(&b.left()));
        cards
    }

    fn find_text<'a>(shapes: &'a [FlatShape], predicate: impl Fn(&str) -> bool) -> (String, Rect, Color32, usize) {
        shapes
            .iter()
            .find_map(|s| match s {
                FlatShape::Text {
                    text,
                    rect,
                    color,
                    order,
                } if predicate(text) => Some((text.clone(), *rect, *color, *order)),
                _ => None,
            })
            .unwrap_or_else(|| {
                let all: Vec<_> = shapes
                    .iter()
                    .filter_map(|s| match s {
                        FlatShape::Text { text, rect, .. } => Some((text.as_str(), *rect)),
                        _ => None,
                    })
                    .collect();
                panic!("teks tidak ditemukan dalam {all:?}");
            })
    }

    fn find_button_rect(shapes: &[FlatShape], text_rect: Rect) -> Rect {
        shapes
            .iter()
            .filter_map(|s| match s {
                FlatShape::RectShape { rect, .. }
                    if rect.contains(text_rect.center())
                        && rect.width() < 200.0
                        && rect.height() < 36.0 =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.width().total_cmp(&b.width()))
            .unwrap_or(text_rect)
    }

    #[test]
    fn system_cards_sparkline_weather_and_padding() {
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::Id;
        app.settings.language = Lang::Id;
        app.sys.cpu = 72.0;
        app.sys.history.clear();
        for v in [10.0, 40.0, 20.0, 80.0, 50.0, 90.0, 72.0] {
            app.sys.history.push_back(v);
        }
        // Nilai ekstrem "100.0 / 128.0 GB" harus muat penuh tanpa terpotong.
        app.sys.ram_used = 100 * 1_073_741_824;
        app.sys.ram_total = 128 * 1_073_741_824;
        app.weather_now = Some(WeatherNow {
            place: "Kota Sangat Panjang Sekali Untuk Menguji Elipsis Cuaca".into(),
            temp_c: 29.0,
            feels_c: 31.0,
            humidity: 70,
            wind_kmh: 12.0,
            code: 95,
            is_day: true,
            hours: vec![],
            days: vec![],
            fetched_at: 0,
        });

        let shapes = run_page(&ctx, &mut app, "pages_fit2_sys", Noktah::draw_page_system);
        let cards = find_card_rects(&shapes);
        assert_eq!(cards.len(), 3, "harus ada 3 kartu sistem: {cards:?}");
        let (wx_card, cpu_card, ram_card) = (cards[0], cards[1], cards[2]);

        // 1. Padding seragam pada label CPU & Memory serta konten cuaca.
        let (_, cpu_lbl_r, _, _) = find_text(&shapes, |t| t == "CPU");
        let (_, ram_lbl_r, _, _) = find_text(&shapes, |t| t == "Memory");
        let (_, temp_r, _, _) = find_text(&shapes, |t| t == "29°");
        let (cond_t, cond_r, _, _) = find_text(&shapes, |t| {
            t.starts_with(crate::infrastructure::weather::label(95)) || t.contains("Badai")
        });
        let (place_t, place_r, _, _) = find_text(&shapes, |t| t.starts_with("Kota Sangat"));

        assert!(
            ((cpu_lbl_r.left() - cpu_card.left()) - style::CARD_PAD).abs() < 2.0,
            "padding kiri CPU tidak seragam: {} vs {}",
            cpu_lbl_r.left() - cpu_card.left(),
            style::CARD_PAD
        );
        assert!(
            ((ram_lbl_r.left() - ram_card.left()) - style::CARD_PAD).abs() < 2.0,
            "padding kiri RAM tidak seragam: {} vs {}",
            ram_lbl_r.left() - ram_card.left(),
            style::CARD_PAD
        );
        assert!(
            ((cond_r.left() - wx_card.left()) - style::CARD_PAD).abs() < 2.0,
            "padding kiri cuaca tidak seragam: {} vs {}",
            cond_r.left() - wx_card.left(),
            style::CARD_PAD
        );

        // 2. Cuaca: suhu tidak menimpa kondisi, padding bawah >= 6, kota dielipsis.
        assert!(
            temp_r.bottom() <= cond_r.top() + 0.5,
            "suhu menimpa kondisi: temp={temp_r:?} cond={cond_r:?}"
        );
        assert!(
            wx_card.bottom() - place_r.bottom() >= 6.0,
            "padding bawah cuaca < 6px: card_b={} place_b={}",
            wx_card.bottom(),
            place_r.bottom()
        );
        assert!(
            place_t.contains('…') && place_r.right() <= wx_card.right() - style::CARD_PAD + 1.5,
            "nama kota cuaca panjang harus dielipsis: '{place_t}' {place_r:?} vs {wx_card:?}"
        );
        assert!(
            cond_r.right() <= wx_card.right() - style::CARD_PAD + 1.5,
            "kondisi cuaca keluar batas: '{cond_t}' {cond_r:?} vs {wx_card:?}"
        );

        // Ikon cuaca (garis di dalam wx_card) sejajar tengah vertikal dengan suhu.
        let wx_icon_pts: Vec<Pos2> = shapes
            .iter()
            .filter_map(|s| match s {
                FlatShape::Line { points, .. }
                    if points
                        .iter()
                        .all(|p| wx_card.contains(*p) && p.x < temp_r.left()) =>
                {
                    Some(points.clone())
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!wx_icon_pts.is_empty(), "ikon cuaca harus tergambar");
        let icon_y0 = wx_icon_pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let icon_y1 = wx_icon_pts
            .iter()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let icon_cy = (icon_y0 + icon_y1) * 0.5;
        assert!(
            (icon_cy - temp_r.center().y).abs() <= 2.5,
            "ikon dan suhu harus sejajar tengah vertikal: icon_cy={icon_cy} temp_cy={}",
            temp_r.center().y
        );

        // 3. Sparkline digambar SEBELUM angka, alpha rendah, dan di dalam R_CARD=20.
        let theme = Theme::new(app.settings.accent, 1.0);
        let (_, cpu_val_r, cpu_val_col, cpu_val_order) = find_text(&shapes, |t| t == "72%");
        let (_, ram_val_r, ram_val_col, ram_val_order) = find_text(&shapes, |t| t == "100.0");
        let (_, ram_unit_r, _, _) = find_text(&shapes, |t| t == "/ 128.0 GB");

        assert_eq!(cpu_val_col, theme.ink, "angka CPU harus memakai theme.ink");
        assert_eq!(ram_val_col, theme.ink, "angka RAM harus memakai theme.ink");
        assert!(
            ram_val_r.left() >= ram_card.left() + style::CARD_PAD - 1.0
                && ram_unit_r.right() <= ram_card.right() - style::CARD_PAD + 1.5,
            "100.0 / 128.0 GB harus muat dalam tile_w - 2*pad: val={ram_val_r:?} unit={ram_unit_r:?} card={ram_card:?}"
        );

        for (name, card, val_r, val_order) in [
            ("CPU", cpu_card, cpu_val_r, cpu_val_order),
            ("RAM", ram_card, ram_val_r, ram_val_order),
        ] {
            let mesh = shapes
                .iter()
                .find_map(|s| match s {
                    FlatShape::Mesh {
                        points,
                        alpha,
                        order,
                    } if points.iter().all(|p| card.contains(*p)) => Some((points, *alpha, *order)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("mesh sparkline {name} tidak ditemukan"));
            assert!(mesh.2 < val_order, "sparkline {name} harus digambar sebelum angka");
            assert!(mesh.1 < 40, "alpha isi sparkline {name} harus rendah, didapat {}", mesh.1);
            for p in mesh.0 {
                assert!(
                    inside_rounded_rect(*p, card, style::R_CARD, 0.5),
                    "titik mesh sparkline {name} keluar sudut R_CARD=20: {p:?} vs {card:?}"
                );
            }

            let line = shapes
                .iter()
                .find_map(|s| match s {
                    FlatShape::Line {
                        points,
                        alpha,
                        order,
                    } if points.len() >= 2 && points.iter().all(|p| card.contains(*p)) => {
                        Some((points, *alpha, *order))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("garis sparkline {name} tidak ditemukan"));
            assert!(line.2 < val_order, "garis sparkline {name} harus digambar sebelum angka");
            assert!(line.1 < 160, "garis sparkline {name} harus redup, didapat alpha={}", line.1);
            for p in line.0 {
                assert!(
                    inside_rounded_rect(*p, card, style::R_CARD, 0.5),
                    "titik garis sparkline {name} keluar sudut R_CARD=20: {p:?} vs {card:?}"
                );
                assert!(
                    p.y >= val_r.bottom() - 0.5,
                    "garis sparkline {name} bersinggungan dengan angka: p={p:?} val={val_r:?}"
                );
            }
        }
    }

    #[test]
    fn system_custom_tiles_ellipsis_padding_and_header_chip() {
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::Id;
        app.settings.language = Lang::Id;
        app.settings.custom_tiles_enabled = true;
        app.system_tiles_mode = true;
        app.custom_tiles.upsert(
            CustomTile {
                id: "long1".into(),
                title: "Judul Tile Sangat Panjang Sekali".into(),
                value: "Nilai Status Sangat Panjang Sekali".into(),
                subtitle: Some("Subjudul Panjang Tidak Boleh Terpotong Vertikal".into()),
                tone: TileTone::Success,
                ..Default::default()
            },
            1_000,
        );
        app.custom_tiles.upsert(
            CustomTile {
                id: "long2".into(),
                title: "Tile Kedua".into(),
                value: "42%".into(),
                subtitle: Some("Sub 2".into()),
                tone: TileTone::Accent,
                ..Default::default()
            },
            1_001,
        );
        app.custom_tiles.upsert(
            CustomTile {
                id: "long3".into(),
                title: "Tile Ketiga".into(),
                value: "OK".into(),
                subtitle: Some("Sub 3".into()),
                tone: TileTone::Warning,
                ..Default::default()
            },
            1_002,
        );

        let shapes = run_page(&ctx, &mut app, "pages_fit2_tiles", Noktah::draw_page_system);
        let cards = find_card_rects(&shapes);
        assert_eq!(cards.len(), 3);
        let c0 = cards[0];

        let (t, tr, _, _) = find_text(&shapes, |s| s.starts_with("Judul Tile"));
        let (v, vr, _, _) = find_text(&shapes, |s| s.starts_with("Nilai Status"));
        let (sub, sr, _, _) = find_text(&shapes, |s| s.starts_with("Subjudul Panjang"));

        assert!(t.contains('…'), "title tile panjang harus dielipsis: '{t}'");
        assert!(v.contains('…'), "value tile panjang harus dielipsis: '{v}'");
        assert!(sub.contains('…'), "subtitle tile panjang harus dielipsis: '{sub}'");
        assert!(
            c0.bottom() - sr.bottom() >= 6.0,
            "subtitle tile terpotong vertikal: card={c0:?} sub={sr:?}"
        );
        assert!(
            tr.bottom() <= vr.top() + 0.5 && vr.bottom() <= sr.top() + 0.5,
            "baris custom tile bertumpuk: title={tr:?} val={vr:?} sub={sr:?}"
        );
        assert!(
            ((vr.left() - c0.left()) - style::CARD_PAD).abs() < 2.0,
            "padding kiri custom tile harus CARD_PAD: {} vs {}",
            vr.left() - c0.left(),
            style::CARD_PAD
        );

        // Pengalih header pakai header_chip (tinggi <= 20 px) dan urut kiri->kanan.
        let (_, m_r, _, _) = find_text(&shapes, |s| s == "Sistem");
        let (_, ti_r, _, _) = find_text(&shapes, |s| s == "Tile (3)");
        let (_, cl_r, _, _) = find_text(&shapes, |s| s == "Bersihkan");
        let mb = find_button_rect(&shapes, m_r);
        let tib = find_button_rect(&shapes, ti_r);
        let clb = find_button_rect(&shapes, cl_r);
        assert!(mb.height() <= 20.0 && tib.height() <= 20.0 && clb.height() <= 20.0);
        assert!(mb.min.x < tib.min.x && tib.min.x < clb.min.x);
        assert!(clb.right() <= CONTENT.right() + 0.5);
    }

    #[test]
    fn home_system_rings_centered_player_no_overlap_no_emoji_and_180min() {
        // 1. Cincin CPU/RAM terpusat di CONTENT.center().y.
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::Id;
        app.settings.language = Lang::Id;
        app.settings.home_widget = HomeWidget::System;
        app.sys.cpu = 55.0;
        app.sys.ram_used = 8_000_000_000;
        app.sys.ram_total = 16_000_000_000;
        app.media.active = true;
        app.media.title = "Judul Lagu Sangat Panjang Untuk Cek Bertumpuk".into();
        app.media.artist = "Nama Artis".into();
        app.media.duration_ms = 200_000;
        app.media.position_ms = 40_000;

        let shapes = run_page(&ctx, &mut app, "pages_fit2_home_sys", Noktah::draw_page_home);
        let (_, cpu_pct_r, _, _) = find_text(&shapes, |t| t == "55%");
        assert!(
            (cpu_pct_r.center().y - CONTENT.center().y).abs() <= 1.5,
            "cincin CPU/RAM harus terpusat di rect.center().y ({}): got {}",
            CONTENT.center().y,
            cpu_pct_r.center().y
        );

        let (_, title_r, _, _) = find_text(&shapes, |t| t.starts_with("Judul Lagu"));
        let (_, sub_r, _, _) = find_text(&shapes, |t| t == "Nama Artis");
        let (_, time_r, _, _) = find_text(&shapes, |t| t.starts_with("00:40"));
        assert!(
            title_r.bottom() <= sub_r.top() + 0.5,
            "judul dan subjudul pemutar bertumpuk: title={title_r:?} sub={sub_r:?}"
        );
        assert!(
            sub_r.bottom() <= time_r.top() + 0.5,
            "subjudul dan waktu bertumpuk: sub={sub_r:?} time={time_r:?}"
        );

        // 2. Tidak ada emoji kalender.
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::Id;
        app.settings.language = Lang::Id;
        app.settings.home_widget = HomeWidget::None;
        app.media.active = false;
        app.settings.calendar_enabled = true;
        app.calendar_events = vec![CalendarEvent {
            uid: "c1".into(),
            summary: "Rapat Harian".into(),
            description: None,
            location: None,
            start_timestamp: chrono::Local::now().timestamp() + 600,
            end_timestamp: None,
            all_day: false,
            recurrence_unsupported: false,
            recurrence_id: None,
            meeting_url: None,
        }];
        let shapes = run_page(&ctx, &mut app, "pages_fit2_home_cal", Noktah::draw_page_home);
        for s in &shapes {
            if let FlatShape::Text { text, .. } = s {
                assert!(!text.contains('📅'), "emoji kalender tidak boleh tampil: '{text}'");
            }
        }
        let _ = find_text(&shapes, |t| t.starts_with("Rapat Harian"));

        // 3. Home Focus "180:00" muat dalam cincin tanpa menyentuh busur.
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::Id;
        app.settings.language = Lang::Id;
        app.settings.home_widget = HomeWidget::Focus;
        app.pomodoro.remaining_secs = 180 * 60;
        let shapes = run_page(&ctx, &mut app, "pages_fit2_home_180", Noktah::draw_page_home);
        let (_, r180, _, _) = find_text(&shapes, |t| t == "180:00");
        let ring = shapes
            .iter()
            .find_map(|s| match s {
                FlatShape::CircleStroke {
                    center,
                    radius,
                    stroke_w,
                } if *radius > 15.0 => Some((*center, *radius, *stroke_w)),
                _ => None,
            })
            .expect("cincin fokus home harus ada");
        let inner_r = ring.1 - ring.2 * 0.5;
        for corner in [
            r180.left_top(),
            r180.right_top(),
            r180.left_bottom(),
            r180.right_bottom(),
        ] {
            let d = (corner - ring.0).length();
            assert!(
                d <= inner_r - 1.0,
                "teks 180:00 di Home menyentuh cincin: corner={corner:?} d={d:.2} inner_r={inner_r:.2}"
            );
        }
    }

    #[test]
    fn focus_spacing_header_chip_180min_and_popup_below_header() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let hover = crate::infrastructure::platform::Hover::new(false);
            let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
            app.lang = lang;
            app.settings.language = lang;
            app.current_page = NotchPage::Pomodoro;
            app.pomodoro.mode = PomodoroMode::Focus;
            app.pomodoro.prompt = PomodoroPrompt::None;
            app.pomodoro.remaining_secs = 180 * 60;
            app.todos = vec![Todo::new("t1", "Tugas Fokus Panjang Sekali Untuk Popup", 0)];
            ctx.data_mut(|d| d.insert_temp(Id::new("focus_task_picker_open"), true));

            let shapes = run_page(&ctx, &mut app, "pages_fit2_focus", Noktah::draw_page_pomodoro);

            // 1. Jarak Ulang-Mulai = S2 (8 px), bukan dobel 16 px.
            let (_, reset_txt_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "focus.reset"));
            let (_, start_txt_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "focus.start"));
            let reset_btn = find_button_rect(&shapes, reset_txt_r);
            let start_btn = find_button_rect(&shapes, start_txt_r);
            let gap = start_btn.left() - reset_btn.right();
            assert!(
                (gap - style::S2).abs() <= 1.0,
                "jarak Ulang-Mulai harus S2={} ({lang:?}), didapat {gap:.2}",
                style::S2
            );

            // 2. Pengalih header memakai header_chip (tinggi <= 20 px).
            let (_, recap_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "focus.tab_recap"));
            let (_, timer_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "focus.tab_timer"));
            assert!(find_button_rect(&shapes, recap_r).height() <= 20.0);
            assert!(find_button_rect(&shapes, timer_r).height() <= 20.0);

            // 3. "180:00" tidak menyentuh cincin.
            let (_, r180, _, _) = find_text(&shapes, |t| t == "180:00");
            let ring = shapes
                .iter()
                .find_map(|s| match s {
                    FlatShape::CircleStroke {
                        center,
                        radius,
                        stroke_w,
                    } if *radius > 25.0 => Some((*center, *radius, *stroke_w)),
                    _ => None,
                })
                .expect("cincin fokus harus ada");
            let inner_r = ring.1 - ring.2 * 0.5;
            for corner in [
                r180.left_top(),
                r180.right_top(),
                r180.left_bottom(),
                r180.right_bottom(),
            ] {
                let d = (corner - ring.0).length();
                assert!(
                    d <= inner_r - 1.0,
                    "teks 180:00 di Focus menyentuh cincin ({lang:?}): d={d:.2} inner_r={inner_r:.2}"
                );
            }

            // 4. Popup pemilih tugas tidak menutupi judul header.
            let (_, header_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "focus.header"));
            let popup_rect = ctx
                .memory(|m| m.area_rect(Id::new("focus_task_picker_area")))
                .expect("popup rect harus ada");
            assert!(
                popup_rect.top() >= header_r.bottom(),
                "popup menutupi judul header ({lang:?}): popup={popup_rect:?} header={header_r:?}"
            );
            assert!(popup_rect.bottom() <= CONTENT.bottom() + 0.5);
        }
    }

    #[test]
    fn tasks_header_order_ellipsis_hint_chip_gap_and_dnd_summary() {
        for lang in [Lang::Id, Lang::En] {
            // 1. Mode Tasks: jumlah tersisa < Tugas < Riwayat < Catatan, nama panjang dielipsis, jarak chip 5m ke teks S2.
            let ctx = egui::Context::default();
            let hover = crate::infrastructure::platform::Hover::new(false);
            let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
            app.lang = lang;
            app.settings.language = lang;
            app.settings.user_name = "NamaPenggunaYangSangatPanjangSekaliUntukMengujiElipsisHeader".into();
            app.tasks_view = TasksView::Tasks;
            app.todos = vec![Todo::new(
                "t1",
                "Ini adalah tugas yang sangat panjang sekali supaya tepat menyentuh batas kanan sebelum chip lima menit",
                0,
            )];
            app.selected_task_id = Some("t1".into());
            app.pending_dnd_summary = vec!["t1".into()];

            let shapes = run_page(&ctx, &mut app, "pages_fit2_tasks", Noktah::draw_page_todo);
            let hdr_base = noktah_core::i18n::t(lang, "tasks.header");
            let (hdr_t, hdr_r, _, _) = find_text(&shapes, |t| t.starts_with(hdr_base));
            assert!(hdr_t.contains('…'), "judul header panjang harus dielipsis ({lang:?}): '{hdr_t}'");

            let count_lbl = format!("1 {}", noktah_core::i18n::t(lang, "tasks.left"));
            let (_, count_r, _, _) = find_text(&shapes, |t| t == count_lbl);
            let (_, tasks_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.mode_tasks"));
            let hist_lbl = format!("{} (1)", noktah_core::i18n::t(lang, "tasks.mode_history"));
            let (_, hist_r, _, _) = find_text(&shapes, |t| t == hist_lbl);
            let (_, notes_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.mode_notes"));

            let tb = find_button_rect(&shapes, tasks_r);
            let hb = find_button_rect(&shapes, hist_r);
            let nb = find_button_rect(&shapes, notes_r);
            assert!(
                count_r.right() < tb.left() && tb.right() < hb.left() && hb.right() < nb.left(),
                "urutan header Tasks salah ({lang:?}): count={count_r:?} tasks={tb:?} hist={hb:?} notes={nb:?}"
            );
            assert!(hdr_r.right() <= count_r.left() + 0.5, "judul header menabrak jumlah ({lang:?})");
            assert!(nb.right() <= CONTENT.right() + 0.5, "chip Catatan meluap ({lang:?})");
            assert!(tb.height() <= 20.0 && hb.height() <= 20.0 && nb.height() <= 20.0);

            // Hint input memakai widgets::hint.
            let theme = Theme::new(app.settings.accent, 1.0);
            let (_, _, hint_col, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.input_hint"));
            assert_eq!(
                hint_col,
                crate::presentation::widgets::hint_color(&theme),
                "hint input Tasks harus memakai widgets::hint ({lang:?})"
            );

            // Jarak chip 5m ke teks tugas >= S2 (8 px).
            let (_, chip5_txt_r, _, _) = find_text(&shapes, |t| t == "5m");
            let chip5_r = find_button_rect(&shapes, chip5_txt_r);
            let (_, task_txt_r, _, _) = find_text(&shapes, |t| t.starts_with("Ini adalah tugas"));
            let gap = chip5_r.left() - task_txt_r.right();
            assert!(
                gap >= style::S2 - 1.0,
                "jarak chip 5m ke teks tugas kurang dari S2={} ({lang:?}): gap={gap:.2} task={task_txt_r:?} chip5={chip5_r:?}",
                style::S2
            );

            // 2. Mode Notes: tombol Salin di kiri chip Tugas < Riwayat < Catatan.
            app.tasks_view = TasksView::Notes;
            app.scratchpad.content = "isi catatan".into();
            let shapes = run_page(&ctx, &mut app, "pages_fit2_tasks_notes", Noktah::draw_page_todo);
            let (_, copy_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.copy"));
            let (_, tasks_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.mode_tasks"));
            let (_, hist_r, _, _) = find_text(&shapes, |t| t == hist_lbl);
            let (_, notes_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.mode_notes"));
            let cb = find_button_rect(&shapes, copy_r);
            let tb = find_button_rect(&shapes, tasks_r);
            let hb = find_button_rect(&shapes, hist_r);
            let nb = find_button_rect(&shapes, notes_r);
            assert!(
                cb.right() < tb.left() && tb.right() < hb.left() && hb.right() < nb.left(),
                "urutan header Notes salah ({lang:?}): copy={cb:?} tasks={tb:?} hist={hb:?} notes={nb:?}"
            );
            assert!(nb.right() <= CONTENT.right() + 0.5);

            // 3. Mode History: ringkasan DND dielipsis sebelum tombol hapus.
            app.tasks_view = TasksView::History;
            app.pending_dnd_summary = (0..120).map(|i| format!("id_{i}")).collect();
            app.reminder_history = vec![ReminderHistoryEntry {
                task_id: "t1".into(),
                text: "Riwayat panjang".into(),
                due_at: 0,
                triggered_at: 0,
                outcome: ReminderOutcome::MissedDnd,
            }];
            let shapes = run_page(&ctx, &mut app, "pages_fit2_tasks_hist", Noktah::draw_page_todo);
            let (_, clear_txt_r, _, _) =
                find_text(&shapes, |t| t == noktah_core::i18n::t(lang, "tasks.clear_history"));
            let clear_btn = find_button_rect(&shapes, clear_txt_r);
            let (_, sum_r, _, _) = find_text(&shapes, |t| t.starts_with("120 "));
            assert!(
                sum_r.right() <= clear_btn.left() - style::S2 + 1.0,
                "ringkasan DND menabrak tombol hapus ({lang:?}): sum={sum_r:?} clear={clear_btn:?}"
            );

            // Uji pula ringkasan DND sangat panjang memakai bahasa EN/ID terhadap area sempit.
            let narrow = Rect::from_min_size(pos2(16.0, 8.0), vec2(220.0, layout::CONTENT_BOTTOM - 8.0));
            let mut out_narrow = egui::FullOutput::default();
            for _ in 0..2 {
                out_narrow = ctx.run(
                    RawInput {
                        screen_rect: Some(SCREEN),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::Area::new(Id::new("pages_fit2_tasks_hist_narrow"))
                            .fixed_pos(narrow.min)
                            .constrain(false)
                            .show(ctx, |ui| {
                                let mut page_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(narrow)
                                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                                );
                                page_ui.set_clip_rect(narrow);
                                app.draw_page_todo(&mut page_ui, narrow);
                            });
                    },
                );
            }
            let narrow_shapes = collect_flat(&out_narrow);
            let (_, n_clear_txt_r, _, _) =
                find_text(&narrow_shapes, |t| t == noktah_core::i18n::t(lang, "tasks.clear_history"));
            let n_clear_btn = find_button_rect(&narrow_shapes, n_clear_txt_r);
            let (n_sum_t, n_sum_r, _, _) = find_text(&narrow_shapes, |t| t.starts_with("120 "));
            assert!(
                n_sum_t.contains('…') && n_sum_r.right() <= n_clear_btn.left() - style::S2 + 1.0,
                "ringkasan DND pada lebar sempit harus dielipsis ({lang:?}): '{n_sum_t}' {n_sum_r:?} clear={n_clear_btn:?}"
            );
        }
    }
}
