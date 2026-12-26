//! Halaman Sistem — tiga kartu `.tile` dari prototipe `noktah-redesign.html`:
//! cuaca 1.2fr, CPU 1fr, memori 1fr, serta mode kartu status kustom dari noktah-hook.

use crate::app::Noktah;
use crate::presentation::{style, widgets};
use eframe::egui::{self, Rect, Rounding, Sense};
use noktah_core::format;

impl Noktah {
    /// Halaman 5: System & Weather Page
    ///
    /// Tiga tile pada satu baris: cuaca, CPU, memori.
    /// Atau switcher kartu status kustom bila ada data dari noktah-hook.
    pub(crate) fn draw_page_system(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;

        if !self.settings.custom_tiles_enabled || self.custom_tiles.is_empty() {
            self.system_tiles_mode = false;
        }

        let mut new_tiles_mode = self.system_tiles_mode;
        let mut clear_tiles = false;
        let show_switcher = self.settings.custom_tiles_enabled && !self.custom_tiles.is_empty();

        let lbl_metrics = self.tr("system.view_metrics").to_string();
        let lbl_tiles = format!("{} ({})", self.tr("system.view_tiles"), self.custom_tiles.len());
        let lbl_clear = self.tr("system.tiles_clear").to_string();

        let header_h = widgets::page_header(ui, "SYSTEM", &theme, |ui| {
            if show_switcher {
                // `page_header` memakai layout `right_to_left`, jadi tambahkan
                // dari kanan ke kiri agar urutan visual tetap: System, Tiles, Clear.
                ui.spacing_mut().item_spacing.x = style::S1;
                if self.system_tiles_mode {
                    if widgets::header_chip(ui, &lbl_clear, false, &theme) {
                        clear_tiles = true;
                    }
                }
                if widgets::header_chip(ui, &lbl_tiles, self.system_tiles_mode, &theme) {
                    new_tiles_mode = true;
                }
                if widgets::header_chip(ui, &lbl_metrics, !self.system_tiles_mode, &theme) {
                    new_tiles_mode = false;
                }
            }
        });

        if clear_tiles {
            self.custom_tiles.clear();
            self.system_tiles_mode = false;
        } else {
            self.system_tiles_mode = new_tiles_mode;
        }

        const FOOTER_H: f32 = 18.0;
        let body_h = (area.height() - header_h - FOOTER_H - style::S1).clamp(50.0, 64.0);

        if self.system_tiles_mode {
            let mut id_to_remove: Option<String> = None;
            let n = self.custom_tiles.len();

            let draw_tile = |ui: &mut egui::Ui, tile: &noktah_core::CustomTile, card_rect: Rect, id_out: &mut Option<String>| {
                let pad_x = style::CARD_PAD;
                let pad_y = style::S2;
                let inner_w = (card_rect.width() - pad_x * 2.0).max(20.0);
                ui.painter().rect_filled(card_rect, Rounding::same(style::R_CARD), theme.surface);
                let tile_painter = ui.painter().with_clip_rect(card_rect);

                let close_size = egui::vec2(14.0, 14.0);
                let close_rect = Rect::from_min_size(
                    egui::pos2(card_rect.right() - pad_x - close_size.x, card_rect.top() + pad_y - 1.0),
                    close_size,
                );
                let close_id = ui.id().with(("tile_close", &tile.id));
                let close_resp = ui.interact(close_rect, close_id, Sense::click());
                let close_col = if close_resp.hovered() { theme.ink } else { theme.faint };
                tile_painter.text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    egui::FontId::proportional(style::T_SUBTITLE),
                    close_col,
                );
                if close_resp.clicked() {
                    *id_out = Some(tile.id.clone());
                }

                let dot_r = 3.0;
                let dot_x = card_rect.left() + pad_x + dot_r;
                let title_left = dot_x + dot_r + style::S1;
                let title_max_w = (close_rect.left() - style::S1 - title_left).max(0.0);
                let title_disp = widgets::ellipsis_sized(ui, &tile.title, title_max_w, style::T_CAPTION);
                let title_galley = tile_painter.layout_no_wrap(title_disp, style::caption(), theme.dim);
                let title_h = title_galley.size().y;
                let title_y = card_rect.top() + pad_y;
                let tone_col = crate::presentation::mini::tone_color(tile.tone, &theme);
                tile_painter.circle_filled(egui::pos2(dot_x, title_y + title_h * 0.5), dot_r, tone_col);
                tile_painter.galley(egui::pos2(title_left, title_y), title_galley, theme.dim);

                let bottom_top = if let Some(p) = tile.progress {
                    let bar_h = 2.0;
                    let bar_rect = Rect::from_min_size(
                        egui::pos2(card_rect.left() + pad_x, card_rect.bottom() - pad_y - bar_h),
                        egui::vec2(inner_w, bar_h),
                    );
                    tile_painter.rect_filled(bar_rect, Rounding::same(1.0), theme.fill2);
                    let fill_w = (bar_rect.width() * p.clamp(0.0, 1.0)).max(0.0);
                    if fill_w > 0.0 {
                        let fill_rect = Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, bar_h));
                        tile_painter.rect_filled(fill_rect, Rounding::same(1.0), tone_col);
                    }
                    bar_rect.top() - 2.0
                } else if let Some(sub) = &tile.subtitle {
                    let sub_disp = widgets::ellipsis_sized(ui, sub, inner_w, style::T_CAPTION);
                    let sub_galley = tile_painter.layout_no_wrap(sub_disp, style::caption(), theme.faint);
                    let sub_y = card_rect.bottom() - pad_y - sub_galley.size().y;
                    tile_painter.galley(egui::pos2(card_rect.left() + pad_x, sub_y), sub_galley, theme.faint);
                    sub_y
                } else {
                    card_rect.bottom() - pad_y
                };

                let val_size = if tile.value.chars().count() > 10 {
                    style::T_TITLE
                } else {
                    style::T_TITLE_LG
                };
                let val_disp = widgets::ellipsis_sized(ui, &tile.value, inner_w, val_size);
                let val_galley = tile_painter.layout_no_wrap(
                    val_disp,
                    egui::FontId::proportional(val_size),
                    tone_col,
                );
                let band_top = title_y + title_h;
                let val_y = band_top + ((bottom_top - band_top - val_galley.size().y) * 0.5).max(0.0);
                tile_painter.galley(egui::pos2(card_rect.left() + pad_x, val_y), val_galley, tone_col);
            };

            let tiles: Vec<noktah_core::CustomTile> = self.custom_tiles.items().to_vec();
            if tiles.is_empty() {
                let (empty_rect, _) = ui.allocate_exact_size(egui::vec2(area.width(), body_h), Sense::hover());
                ui.painter().rect_filled(empty_rect, Rounding::same(style::R_CARD), theme.surface);
                ui.painter().text(
                    empty_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    self.tr("system.tiles_empty"),
                    style::body(),
                    theme.faint,
                );
            } else if n > 3 {
                let tile_w = 140.0;
                egui::ScrollArea::horizontal()
                    .id_salt("custom_tiles_scroll")
                    .max_height(body_h)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::S2;
                            for tile in &tiles {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(tile_w, body_h), Sense::hover());
                                draw_tile(ui, tile, rect, &mut id_to_remove);
                            }
                        });
                    });
            } else {
                let gap = style::S2;
                let tile_w = ((area.width() - gap * (n as f32 - 1.0).max(0.0)) / (n as f32)).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, tile) in tiles.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(gap);
                        }
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(tile_w, body_h), Sense::hover());
                        draw_tile(ui, tile, rect, &mut id_to_remove);
                    }
                });
            }

            if let Some(id) = id_to_remove {
                self.custom_tiles.remove(&id);
                if self.custom_tiles.is_empty() {
                    self.system_tiles_mode = false;
                }
            }
        } else {
            // `.sys{grid-template-columns:1.2fr 1fr 1fr;gap:10px}`
            let gap = style::S2;
            let unit = ((area.width() - gap * 2.0) / 3.2).max(60.0);
            let wx_w = (unit * 1.2).floor();
            let tile_w = unit.floor();

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // ---- Kartu cuaca (`.tile.wx`) ----
                let (wx_rect, _) = ui.allocate_exact_size(egui::vec2(wx_w, body_h), Sense::hover());
                ui.painter()
                    .rect_filled(wx_rect, Rounding::same(style::R_CARD), theme.surface);

                if let Some(cuaca) = &self.weather_now {
                    let pad_x = style::CARD_PAD;
                    let pad_y = style::S2;
                    let left = wx_rect.left() + pad_x;
                    let inner_w = (wx_rect.width() - pad_x * 2.0).max(20.0);
                    let wx_painter = ui.painter().with_clip_rect(wx_rect);

                    let icon_sz: f32 = 18.0;
                    let temp_galley = wx_painter.layout_no_wrap(
                        format!("{:.0}°", cuaca.temp_c),
                        egui::FontId::proportional(18.0),
                        theme.ink,
                    );
                    let row1_h = icon_sz.max(temp_galley.size().y);
                    let row1_top = wx_rect.top() + pad_y;
                    let row1_cy = row1_top + row1_h * 0.5;

                    // Ikon kondisi sejajar tengah vertikal dengan suhu (`.wx .row1`).
                    widgets::glyph(
                        &wx_painter,
                        crate::infrastructure::weather::icon_for(cuaca.code, cuaca.is_day),
                        Rect::from_center_size(
                            egui::pos2(left + icon_sz * 0.5, row1_cy),
                            egui::vec2(icon_sz, icon_sz),
                        ),
                        theme.accent,
                        1.5,
                    );

                    wx_painter.galley(
                        egui::pos2(left + icon_sz + style::S1, row1_cy - temp_galley.size().y * 0.5),
                        temp_galley,
                        theme.ink,
                    );

                    // Kondisi & kota dielipsis dengan padding bawah >= pad_y (8 px).
                    let cond_text = widgets::ellipsis_sized(
                        ui,
                        crate::infrastructure::weather::label(cuaca.code),
                        inner_w,
                        style::T_SUBTITLE,
                    );
                    let cond_galley = wx_painter.layout_no_wrap(
                        cond_text,
                        egui::FontId::proportional(style::T_SUBTITLE),
                        theme.ink,
                    );
                    let place_text = widgets::ellipsis_sized(
                        ui,
                        &cuaca.place,
                        inner_w,
                        style::T_CAPTION,
                    );
                    let place_galley = wx_painter.layout_no_wrap(
                        place_text,
                        style::caption(),
                        theme.dim,
                    );

                    let place_y = wx_rect.bottom() - pad_y - place_galley.size().y;
                    let row1_bottom = row1_top + row1_h;
                    let extra = (place_y - (row1_bottom + cond_galley.size().y)).max(0.0);
                    let cond_y = (row1_bottom + extra * 0.5).min(place_y - cond_galley.size().y);

                    wx_painter.galley(egui::pos2(left, cond_y), cond_galley, theme.ink);
                    wx_painter.galley(egui::pos2(left, place_y), place_galley, theme.dim);
                } else {
                    ui.painter().text(
                        wx_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "—",
                        egui::FontId::proportional(style::T_STAT),
                        theme.faint,
                    );
                }

                ui.add_space(gap);

                // ---- Kartu CPU ----
                let data: Vec<f32> = self.sys.history.iter().copied().collect();
                widgets::spark_tile(
                    ui,
                    tile_w,
                    body_h,
                    "CPU",
                    &format!("{:.0}%", self.sys.cpu),
                    None,
                    &data,
                    0.0,
                    100.0,
                    theme.accent,
                    &theme,
                );

                ui.add_space(gap);

                // ---- Kartu memori ----
                let ram_used = self.sys.ram_used as f32 / 1_073_741_824.0;
                let ram_total = self.sys.ram_total as f32 / 1_073_741_824.0;
                // Riwayat RAM tidak disimpan sampler; pakai garis datar supaya
                // kartunya tidak kosong tanpa mengarang data.
                let datar = vec![ram_used; 2];
                widgets::spark_tile(
                    ui,
                    tile_w,
                    body_h,
                    "Memory",
                    &format!("{ram_used:.1}"),
                    Some(&format!("/ {ram_total:.1} GB")),
                    &datar,
                    (ram_used - 1.0).max(0.0),
                    (ram_used + 1.0).max(1.0),
                    theme.accent,
                    &theme,
                );
            });
        }

        ui.add_space(style::S1);

        // ---- Footer: fakta sekunder, satu baris ----
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = style::S3;
            ui.label(style::cap(
                format!("Uptime {}", format::uptime_text(self.sys.uptime_secs)),
                theme.faint,
            ));
            ui.label(style::cap(format!("{} cores", self.sys.cores), theme.faint));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut renderer = self.renderer.clone();
                if renderer.chars().count() > 22 {
                    renderer = renderer.chars().take(22).collect::<String>() + "…";
                }
                ui.label(style::cap(renderer, theme.faint));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::platform::Hover;
    use crate::presentation::layout;
    use noktah_core::tile::{CustomTile, TileTone};
    use noktah_core::Lang;

    #[test]
    fn system_header_switcher_buttons_are_left_to_right_ordered() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.lang = Lang::En;
        app.settings.language = Lang::En;
        app.settings.custom_tiles_enabled = true;
        app.system_tiles_mode = true;
        app.custom_tiles.upsert(
            CustomTile {
                id: "t1".into(),
                title: "Build".into(),
                value: "OK".into(),
                tone: TileTone::Success,
                ..Default::default()
            },
            1_000,
        );

        let area = Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(layout::OPEN_W, layout::OPEN_H),
        );
        let content_rect = layout::content_rect(area, 16.0, style::S2);

        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut page_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                page_ui.set_clip_rect(content_rect);
                app.draw_page_system(&mut page_ui, content_rect);
            });
        });

        let mut text_positions: Vec<(String, Rect)> = Vec::new();
        let mut rect_shapes: Vec<Rect> = Vec::new();

        fn collect_shapes(
            shape: &egui::epaint::Shape,
            text_positions: &mut Vec<(String, Rect)>,
            rect_shapes: &mut Vec<Rect>,
        ) {
            match shape {
                egui::epaint::Shape::Text(t) => {
                    text_positions.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
                }
                egui::epaint::Shape::Rect(r) => {
                    rect_shapes.push(r.rect);
                }
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        collect_shapes(s, text_positions, rect_shapes);
                    }
                }
                _ => {}
            }
        }

        for cs in &output.shapes {
            collect_shapes(&cs.shape, &mut text_positions, &mut rect_shapes);
        }

        let button_rect_for = |label: &str| -> Rect {
            let text_rect = text_positions
                .iter()
                .find(|(t, _)| t == label)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("missing button label '{label}' in {text_positions:?}"));
            rect_shapes
                .iter()
                .copied()
                .filter(|r| r.contains(text_rect.center()) && r.width() < 200.0 && r.height() < 40.0)
                .min_by(|a, b| a.width().total_cmp(&b.width()))
                .unwrap_or(text_rect)
        };

        let system_btn = button_rect_for("System");
        let tiles_btn = button_rect_for("Tiles (1)");
        let clear_btn = button_rect_for("Clear");

        assert!(
            system_btn.min.x < tiles_btn.min.x && tiles_btn.min.x < clear_btn.min.x,
            "expected System < Tiles (1) < Clear, got system={:?}, tiles={:?}, clear={:?}",
            system_btn.min.x,
            tiles_btn.min.x,
            clear_btn.min.x
        );
        assert!(
            clear_btn.max.x <= content_rect.right() + 0.5,
            "Clear button overflows right edge: {} > {}",
            clear_btn.max.x,
            content_rect.right()
        );
    }
}
