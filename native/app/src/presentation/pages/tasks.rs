//! Halaman Tugas — tata letak `.field` + `.tlist` dari prototipe
//! `noktah-redesign.html`.
//!
//! Kolom input berupa kapsul 42 px dengan latar `fill`; setiap baris tugas
//! 38 px dipisah garis rambut 0.5 px, bukan kartu terpisah. Pemisah tipis
//! itu yang membuat daftar panjang terbaca sebagai satu blok, bukan tumpukan
//! kotak.

use crate::app::{Noktah, TasksView};
use crate::presentation::{icons::Icon, style, widgets};
use eframe::egui::{self, Color32, Id, Rect, Rounding, Sense, Stroke};
use noktah_core::{format, model::Todo, reminders::ReminderOutcome};

enum RowAction {
    Select(String),
    Toggle(String),
    Delete(String),
    Snooze(String, i64),
    Complete(String),
    OpenTask(String),
}

fn compact_chip(
    ui: &mut egui::Ui,
    id: Id,
    rect: Rect,
    label: &str,
    text_col: Color32,
    fill: Color32,
    hover_fill: Color32,
) -> bool {
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if resp.hovered() { hover_fill } else { fill };
    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.0),
        text_col,
    );
    resp.clicked()
}

fn chip_width(ui: &egui::Ui, label: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(10.0),
        Color32::WHITE,
    );
    (galley.size().x + 9.0).max(24.0)
}

impl Noktah {
    fn outcome_label(&self, outcome: ReminderOutcome) -> &'static str {
        match outcome {
            ReminderOutcome::Triggered => self.tr("tasks.outcome_triggered"),
            ReminderOutcome::Snoozed => self.tr("tasks.outcome_snoozed"),
            ReminderOutcome::Done => self.tr("tasks.outcome_done"),
            ReminderOutcome::MissedDnd => self.tr("tasks.outcome_missed_dnd"),
        }
    }

    fn apply_task_action(&mut self, action: RowAction, now_ms: i64) {
        match action {
            RowAction::Select(id) => {
                self.selected_task_id = Some(id);
            }
            RowAction::OpenTask(id) => {
                self.selected_task_id = Some(id);
                self.tasks_view = TasksView::Tasks;
            }
            RowAction::Toggle(id) => {
                let mut became_done = false;
                if let Some(t) = self.todos.iter_mut().find(|t| t.id == id) {
                    t.done = !t.done;
                    became_done = t.done;
                }
                if became_done {
                    self.prune_task_from_reminders(&id);
                }
                self.save_todos();
            }
            RowAction::Delete(id) => {
                self.todos.retain(|t| t.id != id);
                self.prune_task_from_reminders(&id);
                if self.selected_task_id.as_deref() == Some(id.as_str()) {
                    self.selected_task_id = None;
                }
                self.save_todos();
            }
            RowAction::Snooze(id, mins) => {
                self.snooze_reminder(&id, mins, now_ms);
            }
            RowAction::Complete(id) => {
                self.complete_reminder(&id);
            }
        }
    }

    /// Draw compact right-aligned `5m`, `10m`, `30m`, `Done` chips inside `row_rect` ending at `right_edge`.
    /// Returns the new left edge of the chip strip (so caller can clip text before it).
    #[allow(clippy::too_many_arguments)]
    fn draw_reminder_action_chips(
        &self,
        ui: &mut egui::Ui,
        id_prefix: &'static str,
        row_idx: usize,
        task_id: &str,
        row_rect: Rect,
        right_edge: f32,
        action_out: &mut Option<RowAction>,
    ) -> f32 {
        let theme = self.theme;
        let lbl_5 = self.tr("tasks.snooze_5m");
        let lbl_10 = self.tr("tasks.snooze_10m");
        let lbl_30 = self.tr("tasks.snooze_30m");
        let lbl_done = self.tr("tasks.action_done");
        let chip_h = 18.0;
        let gap = 3.0;
        let base_fill = Color32::from_white_alpha(20);
        let base_hover = Color32::from_white_alpha(38);
        let done_fill = Color32::from_rgba_unmultiplied(
            theme.accent.r(),
            theme.accent.g(),
            theme.accent.b(),
            65,
        );
        let done_hover = Color32::from_rgba_unmultiplied(
            theme.accent.r(),
            theme.accent.g(),
            theme.accent.b(),
            105,
        );

        let chips: [(&str, Option<i64>, Color32, Color32, Color32); 4] = [
            (lbl_done, None, theme.ink, done_fill, done_hover),
            (lbl_30, Some(30), theme.dim, base_fill, base_hover),
            (lbl_10, Some(10), theme.dim, base_fill, base_hover),
            (lbl_5, Some(5), theme.dim, base_fill, base_hover),
        ];

        let mut cursor_x = right_edge;
        let mut leftmost_chip = right_edge;
        for (c_idx, (label, snooze_min, fg, bg, bg_hov)) in chips.into_iter().enumerate() {
            let w = chip_width(ui, label);
            let rect = Rect::from_min_size(
                egui::pos2(cursor_x - w, row_rect.center().y - chip_h / 2.0),
                egui::vec2(w, chip_h),
            );
            leftmost_chip = rect.left();
            let clicked = compact_chip(
                ui,
                Id::new(id_prefix).with((row_idx, c_idx)),
                rect,
                label,
                fg,
                bg,
                bg_hov,
            );
            if clicked {
                *action_out = Some(match snooze_min {
                    Some(mins) => RowAction::Snooze(task_id.to_string(), mins),
                    None => RowAction::Complete(task_id.to_string()),
                });
            }
            cursor_x -= w + gap;
        }
        leftmost_chip - style::S2
    }

    /// Halaman 2: Todo / Tasks Page.
    ///
    /// The list previously painted raw task text with no clip, so a long task
    /// ran under the delete glyph and off the card. Rows now reserve the
    /// trailing affordance first and let the label take exactly what is left.
    pub(crate) fn draw_page_todo(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;
        let now_ms = chrono::Local::now().timestamp_millis();
        let open_count = self.todo_open_count();
        let done_count = self.todos.iter().filter(|t| t.done).count();

        let header_base = self.tr("tasks.header");
        let header_title = {
            let name = self.settings.user_name.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case("you")
                || name.eq_ignore_ascii_case("kamu")
            {
                header_base.to_string()
            } else {
                format!("{header_base} • {}", name.to_uppercase())
            }
        };

        let pending_count = self.pending_dnd_summary.len();
        let lbl_tasks = self.tr("tasks.mode_tasks").to_string();
        let lbl_history_base = self.tr("tasks.mode_history");
        let lbl_history = if pending_count > 0 {
            format!("{lbl_history_base} ({pending_count})")
        } else {
            lbl_history_base.to_string()
        };
        let lbl_notes = self.tr("tasks.mode_notes").to_string();
        let lbl_left = self.tr("tasks.left").to_string();
        let lbl_all_done = self.tr("tasks.all_done").to_string();
        let lbl_copy = self.tr("tasks.copy").to_string();
        let mut next_view = self.tasks_view;
        let mut copy_notes = false;
        let has_notes = !self.scratchpad.content.trim().is_empty();

        let header_title_max_w = (area.width() * 0.45 - style::S2).max(20.0);
        let header_title =
            widgets::ellipsis_sized(ui, &header_title, header_title_max_w, style::T_MICRO);
        let current_view = self.tasks_view;

        let _header_h = widgets::page_header(ui, &header_title, &theme, |ui| {
            // `page_header` memakai layout `right_to_left`, jadi tambahkan dari
            // kanan ke kiri agar urutan visual: jumlah tersisa/Salin, Tugas, Riwayat, Catatan.
            ui.spacing_mut().item_spacing.x = style::S1;
            if widgets::header_chip(ui, &lbl_notes, current_view == TasksView::Notes, &theme) {
                next_view = TasksView::Notes;
            }
            if widgets::header_chip(ui, &lbl_history, current_view == TasksView::History, &theme) {
                next_view = TasksView::History;
            }
            if widgets::header_chip(ui, &lbl_tasks, current_view == TasksView::Tasks, &theme) {
                next_view = TasksView::Tasks;
            }
            match current_view {
                TasksView::Tasks => {
                    let teks = if self.todos.is_empty() {
                        String::new()
                    } else if open_count > 0 {
                        format!("{open_count} {lbl_left}")
                    } else {
                        lbl_all_done.clone()
                    };
                    if !teks.is_empty() {
                        ui.add_space(style::S1);
                        let max_w = ui.available_width().max(0.0);
                        let disp = widgets::ellipsis_sized(ui, &teks, max_w, style::T_CAPTION);
                        if !disp.is_empty() {
                            ui.label(style::cap(disp, theme.dim));
                        }
                    }
                }
                TasksView::History => {}
                TasksView::Notes => {
                    if has_notes {
                        ui.add_space(style::S1);
                        if widgets::header_chip(ui, &lbl_copy, false, &theme) {
                            copy_notes = true;
                        }
                    }
                }
            }
        });

        self.tasks_view = next_view;
        if copy_notes {
            ui.output_mut(|o| o.copied_text = self.scratchpad.content.clone());
            self.banner = Some((
                self.tr("tasks.notes_copied").to_string(),
                std::time::Instant::now(),
            ));
        }

        match self.tasks_view {
            TasksView::Notes => {
                let notes_h = (area.bottom() - ui.cursor().top()).max(32.0);
                let box_rect =
                    Rect::from_min_size(ui.cursor().min, egui::vec2(area.width(), notes_h));
                ui.painter()
                    .rect_filled(box_rect, Rounding::same(style::R_CONTROL), theme.surface);

                let hint = self.tr("tasks.notes_hint").to_string();
                let mut changed = false;

                ui.add_space(6.0);
                let scroll_h = (notes_h - 12.0).max(20.0);
                egui::ScrollArea::vertical()
                    .id_salt("page_notes_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            let resp = ui.add(
                                egui::TextEdit::multiline(&mut self.scratchpad.content)
                                    .id_salt("tasks_scratchpad_input")
                                    .hint_text(widgets::hint(hint, &theme))
                                    .desired_width((area.width() - 20.0).max(60.0))
                                    .desired_rows(4)
                                    .font(egui::FontId::proportional(style::T_BODY))
                                    .text_color(theme.ink)
                                    .frame(false),
                            );
                            changed = resp.changed();
                        });
                    });

                if changed {
                    self.touch_notes();
                }
                return;
            }
            TasksView::History => {
                self.draw_tasks_history(ui, area, now_ms);
                return;
            }
            TasksView::Tasks => {}
        }

        // ---- Kolom input (`.field` 32 px, radius 14) ----
        const FIELD_H: f32 = 32.0;
        let show_shelf = self.settings.file_shelf_enabled && !self.file_shelf.is_empty();
        let prev_gap_y = ui.spacing().item_spacing.y;
        if show_shelf {
            // Jaga total tinggi rak + jarak atas/bawah <= 24 px (2 + 20 + 2)
            // supaya minimal satu baris tugas penuh (30 px) muat di atas y=132.
            ui.spacing_mut().item_spacing.y = 2.0;
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(area.width(), FIELD_H), Sense::hover());
        if show_shelf {
            ui.spacing_mut().item_spacing.y = prev_gap_y;
        }
        ui.painter()
            .rect_filled(rect, Rounding::same(style::R_CONTROL), theme.surface);

        widgets::glyph(
            ui.painter(),
            Icon::Plus,
            Rect::from_center_size(
                egui::pos2(rect.left() + 16.0, rect.center().y),
                egui::vec2(14.0, 14.0),
            ),
            theme.accent,
            1.5,
        );

        let inner = Rect::from_min_max(
            egui::pos2(rect.left() + 34.0, rect.top() + 4.0),
            egui::pos2(rect.right() - 12.0, rect.bottom() - 4.0),
        );
        let hint = self.tr("tasks.input_hint").to_string();
        let text_resp = ui.put(
            inner,
            egui::TextEdit::singleline(&mut self.todo_input)
                .hint_text(widgets::hint(hint, &theme))
                .desired_width(inner.width())
                .frame(false)
                .vertical_align(egui::Align::Center),
        );
        if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let (cleaned_text, due) =
                noktah_core::reminders::extract_inline_due(&self.todo_input, now_ms);
            let trimmed = cleaned_text.trim();
            if !trimmed.is_empty() {
                let mut todo = Todo::new(format!("t_{now_ms}"), trimmed.to_string(), now_ms);
                todo.due_at = due;
                self.todos.insert(0, todo);
                self.todo_input.clear();
                self.save_todos();
            }
        }

        if show_shelf {
            let prev_gap_y = ui.spacing().item_spacing.y;
            ui.spacing_mut().item_spacing.y = 2.0;
            widgets::render_drop_shelf(
                ui,
                &mut self.file_shelf,
                &theme,
                theme.accent,
                self.lang,
            );
            ui.spacing_mut().item_spacing.y = prev_gap_y;
        } else {
            ui.add_space(style::S1);
        }

        // ---- Daftar (`.tlist li` 26 px, garis bawah 0.5) ----
        let list_h = (area.bottom() - ui.cursor().top()).max(0.0);
        // 26 px: dua baris muat utuh di sisa tinggi 54 px, sama dengan Riwayat.
        let row_h = 26.0;
        let check_d = 18.0;
        let delete_d = 24.0;
        let lbl_empty_title = self.tr("tasks.empty_title").to_string();
        let lbl_empty_user = self.tr("tasks.empty_user").to_string();
        let lbl_empty_hint = self.tr("tasks.empty_hint").to_string();
        let lbl_all_done_today = self.tr("tasks.all_done_today").to_string();

        let mut action: Option<RowAction> = None;

        egui::ScrollArea::vertical()
            .id_salt("page_todo_scroll")
            .max_height(list_h)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(area.width());
                ui.spacing_mut().item_spacing.y = 0.0;

                if self.todos.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(style::S1);
                        let greeting = {
                            let name = self.settings.user_name.trim();
                            if name.is_empty()
                                || name.eq_ignore_ascii_case("you")
                                || name.eq_ignore_ascii_case("kamu")
                            {
                                lbl_empty_title.clone()
                            } else {
                                format!("{lbl_empty_user} {name}!")
                            }
                        };
                        ui.label(style::subtitle(greeting, theme.dim));
                        ui.label(style::cap(lbl_empty_hint.clone(), theme.faint));
                    });
                    return;
                }

                for (idx, todo) in self.todos.iter().enumerate() {
                    let is_selected = self.selected_task_id.as_deref() == Some(todo.id.as_str());
                    let (row_rect, _) =
                        ui.allocate_exact_size(egui::vec2(area.width(), row_h), Sense::hover());
                    let hover = ui.rect_contains_pointer(row_rect);

                    if is_selected {
                        ui.painter().rect_filled(
                            row_rect,
                            Rounding::same(6.0),
                            Color32::from_rgba_unmultiplied(
                                theme.accent.r(),
                                theme.accent.g(),
                                theme.accent.b(),
                                24,
                            ),
                        );
                    }

                    // `.tlist li{border-bottom:.5px solid var(--sep)}`
                    ui.painter().line_segment(
                        [
                            egui::pos2(row_rect.left(), row_rect.bottom() - 0.5),
                            egui::pos2(row_rect.right(), row_rect.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, theme.stroke),
                    );

                    // `.chk`: lingkaran 18 px, kosong saat aktif, terisi aksen
                    // dengan centang saat selesai.
                    let box_rect = Rect::from_center_size(
                        egui::pos2(row_rect.left() + 6.0 + check_d / 2.0, row_rect.center().y),
                        egui::vec2(check_d, check_d),
                    );
                    let check_resp =
                        ui.interact(box_rect, Id::new("todo_chk").with(idx), Sense::click());
                    if check_resp.clicked() {
                        action = Some(RowAction::Toggle(todo.id.clone()));
                    }

                    if todo.done {
                        ui.painter()
                            .circle_filled(box_rect.center(), check_d / 2.0, theme.accent);
                        widgets::glyph(
                            ui.painter(),
                            Icon::Check,
                            Rect::from_center_size(box_rect.center(), egui::vec2(12.0, 12.0)),
                            theme.on_accent,
                            2.4,
                        );
                    } else {
                        ui.painter().circle_stroke(
                            box_rect.center(),
                            check_d / 2.0 - 0.75,
                            Stroke::new(
                                1.5,
                                if check_resp.hovered() {
                                    theme.ink
                                } else {
                                    theme.faint
                                },
                            ),
                        );
                    }

                    let trailing_right = row_rect.right() - delete_d - style::S1;
                    let text_left = box_rect.right() + style::S3;
                    let show_actions = is_selected && !todo.done;

                    let right_limit = if show_actions {
                        self.draw_reminder_action_chips(
                            ui,
                            "todo_act",
                            idx,
                            &todo.id,
                            row_rect,
                            trailing_right,
                            &mut action,
                        )
                    } else {
                        trailing_right
                    };

                    // Area klik baris (di antara checkbox dan tombol aksi/hapus) untuk memilih tugas.
                    let select_rect = Rect::from_min_max(
                        egui::pos2(text_left, row_rect.top()),
                        egui::pos2(right_limit.max(text_left + 1.0), row_rect.bottom()),
                    );
                    let row_resp =
                        ui.interact(select_rect, Id::new("todo_row").with(idx), Sense::click());
                    if row_resp.clicked() && action.is_none() {
                        action = Some(RowAction::Select(todo.id.clone()));
                    }

                    // Sisa lebar setelah checkbox, jam tenggat (bila ada dan tidak tertutup aksi), dan tombol hapus.
                    let due_text = if show_actions {
                        None
                    } else {
                        todo.due_at.map(|due| format::due_label(due, now_ms))
                    };
                    let due_w = due_text
                        .as_deref()
                        .map(|s| {
                            ui.painter()
                                .layout_no_wrap(s.to_string(), style::caption(), theme.accent)
                                .size()
                                .x
                                + style::S2
                        })
                        .unwrap_or(0.0);
                    let text_w = (right_limit - due_w - text_left).max(20.0);

                    let text_col = if todo.done { theme.faint } else { theme.ink };
                    let label = widgets::ellipsis(ui, &todo.text, text_w);

                    let job = egui::text::LayoutJob::simple_singleline(
                        label,
                        egui::FontId::proportional(style::T_BODY),
                        text_col,
                    );
                    let galley = ui.painter().layout_job(job);
                    ui.painter().galley(
                        egui::pos2(text_left, row_rect.center().y - galley.size().y / 2.0),
                        galley.clone(),
                        text_col,
                    );

                    if todo.done {
                        let y = row_rect.center().y;
                        let w = galley.size().x.min(text_w);
                        ui.painter().line_segment(
                            [egui::pos2(text_left, y), egui::pos2(text_left + w, y)],
                            Stroke::new(1.0, theme.faint),
                        );
                    }

                    // Jam tenggat, rata kanan di kolomnya sendiri.
                    if let Some(due_str) = due_text {
                        ui.painter().text(
                            egui::pos2(right_limit, row_rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            due_str,
                            style::caption(),
                            theme.accent,
                        );
                    }

                    // `.del{opacity:0}` — hanya muncul saat baris di-hover atau dipilih.
                    if hover || is_selected {
                        let del_rect = Rect::from_center_size(
                            egui::pos2(
                                row_rect.right() - delete_d / 2.0 - 4.0,
                                row_rect.center().y,
                            ),
                            egui::vec2(delete_d, delete_d),
                        );
                        let del_resp =
                            ui.interact(del_rect, Id::new("todo_del").with(idx), Sense::click());
                        if del_resp.clicked() {
                            action = Some(RowAction::Delete(todo.id.clone()));
                        }
                        widgets::glyph(
                            ui.painter(),
                            Icon::Trash,
                            Rect::from_center_size(del_rect.center(), egui::vec2(15.0, 15.0)),
                            if del_resp.hovered() {
                                Color32::from_rgb(229, 72, 77)
                            } else {
                                theme.dim
                            },
                            1.5,
                        );
                    }
                }

                if done_count > 0 && open_count == 0 {
                    ui.add_space(style::S2);
                    ui.label(style::cap(lbl_all_done_today.clone(), theme.accent));
                }
            });

        if let Some(act) = action {
            self.apply_task_action(act, now_ms);
        }
    }

    fn draw_tasks_history(&mut self, ui: &mut egui::Ui, area: Rect, now_ms: i64) {
        let theme = self.theme;
        let list_h = (area.bottom() - ui.cursor().top()).max(0.0);
        let row_h = 26.0;
        let pending_count = self.pending_dnd_summary.len();
        let lbl_dnd_summary = self.tr("tasks.dnd_summary").to_string();
        let lbl_clear = self.tr("tasks.clear_history").to_string();
        let lbl_empty = self.tr("tasks.history_empty").to_string();

        let mut clear_clicked = false;
        let mut action: Option<RowAction> = None;

        egui::ScrollArea::vertical()
            .id_salt("page_history_scroll")
            .max_height(list_h)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(area.width());
                ui.spacing_mut().item_spacing.y = 0.0;

                if pending_count == 0 && self.reminder_history.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(style::S2);
                        ui.label(style::cap(lbl_empty.clone(), theme.faint));
                    });
                    return;
                }

                // Baris ringkasan & tombol hapus riwayat (tidak pernah menghapus tugas).
                let (top_rect, _) =
                    ui.allocate_exact_size(egui::vec2(area.width(), 24.0), Sense::hover());
                let clear_w = chip_width(ui, &lbl_clear) + 6.0;
                let clear_rect = Rect::from_min_size(
                    egui::pos2(top_rect.right() - clear_w, top_rect.center().y - 9.0),
                    egui::vec2(clear_w, 18.0),
                );
                if pending_count > 0 {
                    let summary_left = top_rect.left() + 2.0;
                    let summary_max_w = (clear_rect.left() - style::S2 - summary_left).max(0.0);
                    let summary_raw = format!("{pending_count} {lbl_dnd_summary}");
                    let summary =
                        widgets::ellipsis_sized(ui, &summary_raw, summary_max_w, style::T_CAPTION);
                    ui.painter().text(
                        egui::pos2(summary_left, top_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        summary,
                        style::caption(),
                        theme.accent,
                    );
                }
                if compact_chip(
                    ui,
                    Id::new("history_clear_btn"),
                    clear_rect,
                    &lbl_clear,
                    theme.dim,
                    Color32::from_white_alpha(18),
                    Color32::from_white_alpha(36),
                ) {
                    clear_clicked = true;
                }

                ui.painter().line_segment(
                    [
                        egui::pos2(top_rect.left(), top_rect.bottom() - 0.5),
                        egui::pos2(top_rect.right(), top_rect.bottom() - 0.5),
                    ],
                    Stroke::new(1.0, theme.stroke),
                );

                // Daftar tugas yang tertahan DND (actionable).
                for (idx, task_id) in self.pending_dnd_summary.iter().enumerate() {
                    let Some(todo) = self.todos.iter().find(|t| t.id == *task_id) else {
                        continue;
                    };
                    let (row_rect, _) =
                        ui.allocate_exact_size(egui::vec2(area.width(), row_h), Sense::hover());
                    ui.painter().rect_filled(
                        row_rect,
                        Rounding::same(5.0),
                        Color32::from_rgba_unmultiplied(
                            theme.accent.r(),
                            theme.accent.g(),
                            theme.accent.b(),
                            18,
                        ),
                    );
                    ui.painter().line_segment(
                        [
                            egui::pos2(row_rect.left(), row_rect.bottom() - 0.5),
                            egui::pos2(row_rect.right(), row_rect.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, theme.stroke),
                    );

                    let right_limit = if !todo.done {
                        self.draw_reminder_action_chips(
                            ui,
                            "dnd_act",
                            idx,
                            task_id,
                            row_rect,
                            row_rect.right() - 2.0,
                            &mut action,
                        )
                    } else {
                        row_rect.right() - 4.0
                    };

                    let text_left = row_rect.left() + 6.0;
                    let text_w = (right_limit - text_left).max(20.0);
                    let click_rect = Rect::from_min_max(
                        egui::pos2(text_left, row_rect.top()),
                        egui::pos2(right_limit.max(text_left + 1.0), row_rect.bottom()),
                    );
                    if ui
                        .interact(click_rect, Id::new("dnd_row").with(idx), Sense::click())
                        .clicked()
                        && action.is_none()
                    {
                        action = Some(RowAction::OpenTask(task_id.clone()));
                    }
                    let label = widgets::ellipsis(ui, &todo.text, text_w);
                    ui.painter().text(
                        egui::pos2(text_left, row_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(style::T_BODY),
                        theme.ink,
                    );
                }

                // Riwayat pengingat terbatas (`reminder_history`).
                for (idx, entry) in self.reminder_history.iter().enumerate() {
                    let (row_rect, _) =
                        ui.allocate_exact_size(egui::vec2(area.width(), row_h), Sense::hover());
                    ui.painter().line_segment(
                        [
                            egui::pos2(row_rect.left(), row_rect.bottom() - 0.5),
                            egui::pos2(row_rect.right(), row_rect.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, theme.stroke),
                    );

                    let matching_todo = self.todos.iter().find(|t| t.id == entry.task_id);
                    let is_open = matching_todo.is_some_and(|t| !t.done);

                    let right_limit = if is_open {
                        self.draw_reminder_action_chips(
                            ui,
                            "hist_act",
                            idx,
                            &entry.task_id,
                            row_rect,
                            row_rect.right() - 2.0,
                            &mut action,
                        )
                    } else {
                        row_rect.right() - 4.0
                    };

                    let outcome_text = self.outcome_label(entry.outcome);
                    let outcome_w = ui
                        .painter()
                        .layout_no_wrap(outcome_text.to_string(), style::caption(), theme.faint)
                        .size()
                        .x
                        + 6.0;
                    let text_left = row_rect.left() + 6.0;
                    let text_w = (right_limit - outcome_w - text_left).max(20.0);

                    if matching_todo.is_some() {
                        let click_rect = Rect::from_min_max(
                            egui::pos2(text_left, row_rect.top()),
                            egui::pos2(right_limit.max(text_left + 1.0), row_rect.bottom()),
                        );
                        if ui
                            .interact(click_rect, Id::new("hist_row").with(idx), Sense::click())
                            .clicked()
                            && action.is_none()
                        {
                            action = Some(RowAction::OpenTask(entry.task_id.clone()));
                        }
                    }

                    let label = widgets::ellipsis(ui, &entry.text, text_w);
                    ui.painter().text(
                        egui::pos2(text_left, row_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(style::T_BODY),
                        if is_open { theme.ink } else { theme.dim },
                    );
                    ui.painter().text(
                        egui::pos2(right_limit - 2.0, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        outcome_text,
                        style::caption(),
                        match entry.outcome {
                            ReminderOutcome::MissedDnd => theme.accent,
                            _ => theme.faint,
                        },
                    );
                }
            });

        if clear_clicked {
            self.clear_reminder_history();
        } else if let Some(act) = action {
            self.apply_task_action(act, now_ms);
        }
    }
}
