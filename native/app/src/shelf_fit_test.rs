//! Uji regresi shelf_fit dan marquee.

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, NotchPage, TasksView};
    use crate::presentation::{layout, style, widgets};
    use egui::{pos2, vec2, Rect};
    use noktah_core::{model::Todo, Lang};
    use std::path::PathBuf;
    use std::time::Duration;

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

    fn make_long_files(count: usize) -> Vec<widgets::ShelfFile> {
        (0..count)
            .map(|i| widgets::ShelfFile {
                name: format!(
                    "laporan_akhir_proyek_noktah_versi_revisi_ke_{i}_sangat_panjang_sekali.pdf"
                ),
                path: PathBuf::from(format!(
                    "C:\\Users\\demo\\Documents\\laporan_akhir_{i}.pdf"
                )),
                size_bytes: 2_048 * (i as u64 + 1),
            })
            .collect()
    }

    fn render_tasks_with_shelf(file_count: usize, lang: Lang) -> (Vec<(String, Rect)>, Rect) {
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.current_page = NotchPage::Tasks;
        app.tasks_view = TasksView::Tasks;
        app.settings.file_shelf_enabled = true;
        app.settings.language = lang;
        app.lang = lang;
        app.file_shelf = make_long_files(file_count);
        app.todos = vec![
            Todo::new("t1", "Tugas pertama harus terlihat utuh", 0),
            Todo::new("t2", "Tugas kedua berada di bawah guliran", 0),
        ];

        // Content rect panel asli: panel 500x148, gutter 16, top S2 (8), dock di 132..148.
        let panel_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H));
        let content_rect = layout::content_rect(panel_rect, 16.0, style::S2);
        assert_eq!(content_rect.left(), 16.0);
        assert_eq!(content_rect.right(), 484.0);
        assert_eq!(content_rect.top(), 8.0);
        assert_eq!(content_rect.bottom(), 132.0);

        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(panel_rect),
                    ..Default::default()
                },
                |ctx| {
                    egui::Area::new(egui::Id::new("shelf_fit_tasks_area"))
                        .fixed_pos(content_rect.min)
                        .show(ctx, |ui| {
                            let mut page_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(content_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            page_ui.set_clip_rect(content_rect);
                            app.draw_page_todo(&mut page_ui, content_rect);
                        });
                },
            );
        }

        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
        }
        (texts, content_rect)
    }

    #[test]
    fn shelf_fit_1_dan_5_berkas_tugas_tetap_terlihat_dan_bersihkan_dalam_batas() {
        for count in [1usize, 5usize] {
            let (texts, content_rect) = render_tasks_with_shelf(count, Lang::Id);

            // Minimal satu baris tugas tergambar utuh di atas y=132.
            let task = texts
                .iter()
                .find(|(t, _)| t.starts_with("Tugas pertama"))
                .unwrap_or_else(|| {
                    panic!("count={count}: tugas pertama tidak tergambar; texts={texts:?}")
                });
            assert!(
                task.1.bottom() <= content_rect.bottom(),
                "count={count}: tugas pertama meluap di bawah y={}: rect={:?}",
                content_rect.bottom(),
                task.1
            );
            assert!(
                task.1.top() >= content_rect.top(),
                "count={count}: tugas pertama di atas batas: rect={:?}",
                task.1
            );

            // Aksi bersihkan selalu terlihat di dalam batas panel.
            let clear_lbl = noktah_core::i18n::t(Lang::Id, "shelf.clear");
            let clear = texts
                .iter()
                .find(|(t, _)| t == clear_lbl)
                .unwrap_or_else(|| {
                    panic!("count={count}: tombol '{clear_lbl}' tidak ditemukan; texts={texts:?}")
                });
            assert!(
                clear.1.left() >= content_rect.left()
                    && clear.1.right() <= content_rect.right()
                    && clear.1.top() >= content_rect.top()
                    && clear.1.bottom() <= content_rect.bottom(),
                "count={count}: tombol '{clear_lbl}' di luar batas {content_rect:?}: {:?}",
                clear.1
            );

            // Label rak + jumlah berkas tampil tanpa emoji.
            let title_lbl = noktah_core::i18n::t(Lang::Id, "shelf.title");
            assert!(
                texts.iter().any(|(t, _)| t == title_lbl),
                "count={count}: label '{title_lbl}' tidak ditemukan; texts={texts:?}"
            );
            assert!(
                texts.iter().any(|(t, _)| t.contains(&format!("({count})"))),
                "count={count}: jumlah '({count})' tidak ditemukan; texts={texts:?}"
            );
            for (t, _) in &texts {
                for emoji in ['📁', '📄', '📋', '📂'] {
                    assert!(
                        !t.contains(emoji),
                        "count={count}: ditemukan emoji '{emoji}' pada teks '{t}'"
                    );
                }
            }
        }
    }

    #[test]
    fn shelf_fit_en_labels_render_inside_bounds() {
        let (texts, content_rect) = render_tasks_with_shelf(5, Lang::En);
        let clear_lbl = noktah_core::i18n::t(Lang::En, "shelf.clear");
        let clear = texts
            .iter()
            .find(|(t, _)| t == clear_lbl)
            .unwrap_or_else(|| panic!("tombol '{clear_lbl}' tidak ditemukan; texts={texts:?}"));
        assert!(clear.1.right() <= content_rect.right());
        assert!(texts.iter().any(|(t, _)| t == "Drop shelf"));
        assert!(texts
            .iter()
            .any(|(t, r)| t.starts_with("Tugas pertama") && r.bottom() <= content_rect.bottom()));
    }

    #[test]
    fn marquee_reduce_motion_tidak_meminta_repaint() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 40.0));
        let long_text = "Judul lagu yang sangat amat panjang sekali dan tidak muat di layar";

        let mut out = egui::FullOutput::default();
        for frame in 0..2 {
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(rect),
                    time: Some(frame as f64 * 0.5),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        widgets::marquee_title(
                            ui,
                            long_text,
                            egui::FontId::proportional(15.0),
                            egui::Color32::WHITE,
                            100.0,
                            true,
                        );
                    });
                },
            );
        }

        let delay = out
            .viewport_output
            .values()
            .next()
            .map(|v| v.repaint_delay)
            .unwrap_or(Duration::MAX);
        assert!(
            delay == Duration::MAX,
            "marquee dengan reduce_motion=true tidak boleh meminta repaint, didapat {delay:?}"
        );

        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
        }
        assert!(
            texts.iter().any(|(t, _)| t.contains('…')),
            "marquee dengan reduce_motion=true harus mengelipsis teks panjang: {texts:?}"
        );
    }

    #[test]
    fn marquee_jeda_pakai_repaint_after_dan_geser_repaint_segera() {
        let long_text = "Judul lagu yang sangat amat panjang sekali dan tidak muat di layar";

        let run_at = |time: f64| {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 40.0));
            let mut out = egui::FullOutput::default();
            for _ in 0..2 {
                out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(rect),
                        time: Some(time),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            widgets::marquee_title(
                                ui,
                                long_text,
                                egui::FontId::proportional(15.0),
                                egui::Color32::WHITE,
                                100.0,
                                false,
                            );
                        });
                    },
                );
            }
            out.viewport_output
                .values()
                .next()
                .map(|v| v.repaint_delay)
                .unwrap_or(Duration::MAX)
        };

        // Fase jeda awal (t = 0.2s < 1.8s): repaint dijadwalkan sekitar 1.6s lagi.
        let pause_delay = run_at(0.2);
        assert!(
            pause_delay > Duration::from_millis(500) && pause_delay <= Duration::from_millis(1800),
            "fase jeda harus pakai request_repaint_after(sisa jeda), didapat {pause_delay:?}"
        );

        // Fase bergeser (t = 2.0s > 1.8s): repaint segera.
        let scroll_delay = run_at(2.0);
        assert_eq!(
            scroll_delay,
            Duration::ZERO,
            "fase geser harus request_repaint(), didapat {scroll_delay:?}"
        );
    }
}
