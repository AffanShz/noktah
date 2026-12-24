//! Halaman Fokus — tata letak `.focus` dari prototipe `noktah-redesign.html`:
//! cincin 120 px di kiri, status + kontrol di kanan.
//!
//! Prototipe menaruh pilihan mode sebagai **segmented control** di baris yang
//! sama dengan tombol Mulai/Reset, bukan deretan chip terpisah. Satu baris
//! aksi berarti mata membaca "mode apa" dan "mulai" sebagai satu kalimat.

use crate::app::Noktah;
use crate::presentation::{icons::Icon, style, widgets};
use eframe::egui::{self, Color32, Rect, Rounding, Sense};
use noktah_core::model::{PomodoroMode, PomodoroPrompt};

fn format_focus_duration(secs: u64) -> String {
    let mins = secs / 60;
    let rem_s = secs % 60;
    if mins >= 60 {
        format!("{}h {}m", mins / 60, mins % 60)
    } else if mins > 0 && rem_s > 0 {
        format!("{}m {}s", mins, rem_s)
    } else if mins > 0 {
        format!("{}m", mins)
    } else {
        format!("{}s", rem_s)
    }
}

fn compact_header_chip(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    theme: &crate::presentation::theme::Theme,
) -> bool {
    let text = egui::RichText::new(label)
        .size(style::T_MICRO)
        .color(if active { theme.ink } else { theme.dim });
    let fill = if active {
        Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 85)
    } else {
        Color32::from_white_alpha(18)
    };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(egui::Stroke::NONE)
            .rounding(Rounding::same(style::R_SMALL))
            .min_size(egui::vec2(34.0, 16.0)),
    )
    .clicked()
}

fn compact_link_chip(
    ui: &mut egui::Ui,
    label: &str,
    linked: bool,
    max_w: f32,
    theme: &crate::presentation::theme::Theme,
) -> egui::Response {
    let shown = if label.chars().count() > 22 {
        let mut s: String = label.chars().take(21).collect();
        s.push('…');
        s
    } else {
        label.to_string()
    };
    let text = egui::RichText::new(shown)
        .size(style::T_MICRO)
        .color(if linked { theme.ink } else { theme.dim });
    let fill = if linked {
        Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 55)
    } else {
        Color32::from_white_alpha(18)
    };
    ui.add_sized(
        [max_w.min(168.0).max(48.0), 17.0],
        egui::Button::new(text)
            .fill(fill)
            .stroke(egui::Stroke::NONE)
            .rounding(Rounding::same(style::R_SMALL))
            .truncate(),
    )
}

impl Noktah {
    /// Menjalankan atau menjeda timer Pomodoro dengan jalur logika bersama
    /// untuk halaman Fokus dan widget Fokus di Beranda.
    /// Mengembalikan `false` tanpa mengubah state bila ada prompt aktif.
    pub(crate) fn toggle_pomodoro_run(&mut self) -> bool {
        if self.pomodoro.prompt != PomodoroPrompt::None {
            return false;
        }
        if !self.pomodoro.running && self.pomodoro.remaining_secs == 0 {
            self.pomodoro.reset_with(
                self.settings.focus_minutes,
                self.settings.break_minutes,
            );
        }
        self.pomodoro.toggle_run();
        self.save_pomodoro();
        true
    }

    /// Halaman 4: Pomodoro Focus Timer Page.
    ///
    /// Strictly fits inside `CONTENT_BOTTOM = 132.0` (`89px` body budget).
    pub(crate) fn draw_page_pomodoro(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;
        let rem = self.pomodoro.remaining_secs;
        let total = self
            .pomodoro
            .mode
            .duration_secs_custom(self.settings.focus_minutes, self.settings.break_minutes)
            .max(1);
        let frac = 1.0 - (rem as f32 / total as f32).clamp(0.0, 1.0);
        let target = self.settings.daily_focus_target.max(1);
        let focus_mins = self.pomodoro.focus_secs_today / 60;

        let header_h = widgets::page_header(ui, self.tr("focus.header"), &theme, |ui| {
            ui.spacing_mut().item_spacing.x = style::S1;
            if compact_header_chip(ui, self.tr("focus.tab_recap"), self.focus_recap_mode, &theme) {
                self.focus_recap_mode = true;
            }
            if compact_header_chip(ui, self.tr("focus.tab_timer"), !self.focus_recap_mode, &theme) {
                self.focus_recap_mode = false;
            }
            ui.add_space(style::S1);
            let dnd_prefix = if self.is_focus_dnd_active() {
                "DND • "
            } else {
                ""
            };
            ui.label(style::cap(
                format!(
                    "{}{}/{} • {}m",
                    dnd_prefix, self.pomodoro.sessions_today, target, focus_mins
                ),
                theme.dim,
            ));
        });

        let body_h = (area.height() - header_h).max(60.0);

        if self.focus_recap_mode {
            self.draw_pomodoro_recap(ui, area.width(), body_h, &theme);
            return;
        }

        // `.ring` menyusut supaya pas di dalam panel kompak baru.
        let ring = body_h.min(76.0).max(64.0);
        let picker_id = egui::Id::new("focus_task_picker_open");
        let mut picker_open = ui.ctx().data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false);
        let mut chip_rect: Option<Rect> = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = style::S3;

            // Warna cincin menandai paruh siklus: fokus = aksen, istirahat = hijau tenang.
            let ring_color = match self.pomodoro.mode {
                PomodoroMode::Focus => theme.accent,
                _ => Color32::from_rgb(0x4C, 0xD9, 0x64),
            };

            widgets::progress_ring(ui, ring, frac, ring_color, &theme, |ui| {
                let sisa = format!("{:02}:{:02}", rem / 60, rem % 60);
                ui.label(
                    egui::RichText::new(sisa)
                        .size((ring * 0.235).max(17.0))
                        .strong()
                        .monospace()
                        .color(theme.ink),
                );
            });

            // Kolom kanan: status/prompt di atas, baris aksi di dasar (ketat <= 76px).
            let info_w = (area.width() - ring - style::S3).max(120.0);
            ui.allocate_ui_with_layout(
                egui::vec2(info_w, ring),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;

                    match self.pomodoro.prompt {
                        PomodoroPrompt::OfferBreak { suggested } => {
                            ui.label(
                                egui::RichText::new(self.tr("focus.break_prompt_title"))
                                    .size(15.0)
                                    .strong()
                                    .color(theme.ink),
                            );
                            let desc_key = if suggested == PomodoroMode::LongBreak {
                                "focus.break_prompt_long"
                            } else {
                                "focus.break_prompt_short"
                            };
                            ui.add(
                                egui::Label::new(style::cap(self.tr(desc_key), theme.dim))
                                    .truncate(),
                            );
                            ui.add_space((ring - 68.0).max(0.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = style::S2;
                                if widgets::pill_button(
                                    ui,
                                    self.tr("focus.break_accept"),
                                    true,
                                    &theme,
                                ) {
                                    self.pomodoro.accept_break(
                                        self.settings.focus_minutes,
                                        self.settings.break_minutes,
                                    );
                                    self.save_pomodoro();
                                }
                                if widgets::pill_button(
                                    ui,
                                    self.tr("focus.break_dismiss"),
                                    false,
                                    &theme,
                                ) {
                                    self.pomodoro.dismiss_prompt();
                                    self.save_pomodoro();
                                }
                            });
                        }
                        PomodoroPrompt::ConfirmResume { elapsed_secs, .. } => {
                            ui.label(
                                egui::RichText::new(self.tr("focus.sleep_confirm_title"))
                                    .size(15.0)
                                    .strong()
                                    .color(theme.ink),
                            );
                            let gap_str = format_focus_duration(elapsed_secs);
                            ui.add(
                                egui::Label::new(style::cap(
                                    format!("{} ({})", self.tr("focus.sleep_confirm_desc"), gap_str),
                                    theme.dim,
                                ))
                                .truncate(),
                            );
                            ui.add_space((ring - 68.0).max(0.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = style::S1;
                                if widgets::pill_button(
                                    ui,
                                    self.tr("focus.sleep_resume"),
                                    true,
                                    &theme,
                                ) {
                                    self.pomodoro.confirm_sleep_resume();
                                    self.last_pomodoro_wall_sec = chrono::Local::now().timestamp();
                                    self.last_pomodoro_tick = std::time::Instant::now();
                                    self.save_pomodoro();
                                }
                                if widgets::pill_button(
                                    ui,
                                    self.tr("focus.sleep_apply"),
                                    false,
                                    &theme,
                                ) {
                                    let done = self.pomodoro.confirm_sleep_apply_elapsed();
                                    self.last_pomodoro_wall_sec = chrono::Local::now().timestamp();
                                    self.last_pomodoro_tick = std::time::Instant::now();
                                    if done {
                                        let msg = match self.pomodoro.mode {
                                            PomodoroMode::Focus => self.tr("focus.done_work"),
                                            _ => self.tr("focus.done_break"),
                                        };
                                        self.banner =
                                            Some((msg.to_string(), std::time::Instant::now()));
                                    }
                                    self.save_pomodoro();
                                }
                                if widgets::pill_button(
                                    ui,
                                    self.tr("focus.reset"),
                                    false,
                                    &theme,
                                ) {
                                    self.pomodoro.reset_with(
                                        self.settings.focus_minutes,
                                        self.settings.break_minutes,
                                    );
                                    self.save_pomodoro();
                                }
                            });
                        }
                        PomodoroPrompt::None => {
                            let status = if rem == 0 {
                                self.tr("focus.session_complete")
                            } else if self.pomodoro.running {
                                match self.pomodoro.mode {
                                    PomodoroMode::Focus => self.tr("focus.focusing"),
                                    _ => self.tr("focus.on_break"),
                                }
                            } else if rem < total {
                                self.tr("focus.paused")
                            } else {
                                self.tr("focus.ready_when")
                            };
                            ui.label(
                                egui::RichText::new(status)
                                    .size(15.0)
                                    .strong()
                                    .color(theme.ink),
                            );

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = style::S2;
                                let mode_label = match self.pomodoro.mode {
                                    PomodoroMode::Focus => self.tr("focus.session_work"),
                                    PomodoroMode::ShortBreak => self.tr("focus.break_short"),
                                    PomodoroMode::LongBreak => self.tr("focus.break_long"),
                                };
                                ui.label(style::cap(mode_label, theme.dim));

                                // Resolusi aman: jika tugas telah dihapus dari `todos`,
                                // tetap tampilkan snapshot `linked_task_title`.
                                let live_title = self.pomodoro.linked_task_id.as_deref().and_then(|id| {
                                    self.todos.iter().find(|t| t.id == id).map(|t| t.text.as_str())
                                });
                                let (chip_label, is_linked) = match live_title
                                    .or(self.pomodoro.linked_task_title.as_deref())
                                {
                                    Some(title) if !title.trim().is_empty() => (title, true),
                                    _ => (self.tr("focus.task_link"), false),
                                };
                                let resp = compact_link_chip(
                                    ui,
                                    chip_label,
                                    is_linked,
                                    ui.available_width(),
                                    &theme,
                                );
                                chip_rect = Some(resp.rect);
                                if resp.clicked() {
                                    picker_open = !picker_open;
                                }
                            });

                            ui.add_space((ring - 70.0).max(0.0));

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = style::S2;

                                let seg_w = widgets::segmented(
                                    ui,
                                    &[
                                        (
                                            self.tr("focus.seg_focus"),
                                            self.pomodoro.mode == PomodoroMode::Focus,
                                        ),
                                        (
                                            self.tr("focus.seg_short"),
                                            self.pomodoro.mode == PomodoroMode::ShortBreak,
                                        ),
                                        (
                                            self.tr("focus.seg_long"),
                                            self.pomodoro.mode == PomodoroMode::LongBreak,
                                        ),
                                    ],
                                    &theme,
                                );
                                if let Some(i) = seg_w {
                                    let mode = match i {
                                        0 => PomodoroMode::Focus,
                                        1 => PomodoroMode::ShortBreak,
                                        _ => PomodoroMode::LongBreak,
                                    };
                                    self.pomodoro.set_mode_with(
                                        mode,
                                        self.settings.focus_minutes,
                                        self.settings.break_minutes,
                                    );
                                    self.save_pomodoro();
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let label = if self.pomodoro.running {
                                            self.tr("focus.pause")
                                        } else {
                                            self.tr("focus.start")
                                        };
                                        if widgets::pill_button(ui, label, true, &theme) {
                                            self.toggle_pomodoro_run();
                                        }
                                        ui.add_space(style::S2);
                                        if widgets::pill_button(
                                            ui,
                                            self.tr("focus.reset"),
                                            false,
                                            &theme,
                                        ) {
                                            self.pomodoro.reset_with(
                                                self.settings.focus_minutes,
                                                self.settings.break_minutes,
                                            );
                                            self.save_pomodoro();
                                        }
                                    },
                                );
                            });
                        }
                    }
                },
            );
        });

        // Popup pemilih tugas fokus (Order::Foreground agar tidak terpotong clip panel).
        // Diletakkan di samping chip (menghindari chip) agar punya tinggi penuh di dalam area.
        if picker_open && self.pomodoro.prompt == PomodoroPrompt::None {
            if let Some(anchor) = chip_rect {
                const POPUP_MARGIN: f32 = 6.0;
                const POPUP_STROKE: f32 = 1.0;
                const OUTER_PAD: f32 = (POPUP_MARGIN + POPUP_STROKE) * 2.0;
                const GAP: f32 = 4.0;
                const DESIRED_OUTER_W: f32 = 194.0;

                let left_space = (anchor.left() - GAP - (area.left() + POPUP_STROKE)).max(0.0);
                let right_space = ((area.right() - POPUP_STROKE) - (anchor.right() + GAP)).max(0.0);
                let (popup_x, popup_y, outer_w, max_bottom) = if right_space >= DESIRED_OUTER_W {
                    (
                        anchor.right() + GAP,
                        area.top() + POPUP_STROKE,
                        DESIRED_OUTER_W,
                        area.bottom() - POPUP_STROKE,
                    )
                } else if left_space >= DESIRED_OUTER_W {
                    (
                        anchor.left() - GAP - DESIRED_OUTER_W,
                        area.top() + POPUP_STROKE,
                        DESIRED_OUTER_W,
                        area.bottom() - POPUP_STROKE,
                    )
                } else if left_space.max(right_space) >= 140.0 {
                    if left_space >= right_space {
                        let w = left_space.min(DESIRED_OUTER_W);
                        (
                            anchor.left() - GAP - w,
                            area.top() + POPUP_STROKE,
                            w,
                            area.bottom() - POPUP_STROKE,
                        )
                    } else {
                        let w = right_space.min(DESIRED_OUTER_W);
                        (
                            anchor.right() + GAP,
                            area.top() + POPUP_STROKE,
                            w,
                            area.bottom() - POPUP_STROKE,
                        )
                    }
                } else {
                    let w = DESIRED_OUTER_W.min((area.width() - POPUP_STROKE * 2.0).max(80.0));
                    let x = (anchor.right() - w).clamp(
                        area.left() + POPUP_STROKE,
                        (area.right() - w - POPUP_STROKE).max(area.left() + POPUP_STROKE),
                    );
                    let above_space = (anchor.top() - GAP - (area.top() + POPUP_STROKE)).max(0.0);
                    let below_space =
                        ((area.bottom() - POPUP_STROKE) - (anchor.bottom() + GAP)).max(0.0);
                    if above_space >= below_space {
                        (x, area.top() + POPUP_STROKE, w, anchor.top() - GAP)
                    } else {
                        (x, anchor.bottom() + GAP, w, area.bottom() - POPUP_STROKE)
                    }
                };
                let inner_w = (outer_w - OUTER_PAD).max(60.0);
                let popup_pos = egui::pos2(popup_x, popup_y);

                let area_resp = egui::Area::new(egui::Id::new("focus_task_picker_area"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(popup_pos)
                    .constrain(false)
                    .interactable(true)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(28, 29, 34))
                            .rounding(Rounding::same(style::R_SMALL))
                            .stroke(egui::Stroke::new(
                                POPUP_STROKE,
                                Color32::from_white_alpha(28),
                            ))
                            .inner_margin(egui::Margin::same(POPUP_MARGIN))
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.set_max_width(inner_w);
                                ui.add(
                                    egui::Label::new(style::cap(
                                        self.tr("focus.task_picker"),
                                        theme.faint,
                                    ))
                                    .truncate(),
                                );
                                ui.add_space(2.0);
                                if self.pomodoro.linked_task_id.is_some()
                                    && ui
                                        .add(
                                            egui::Button::new(style::cap(
                                                self.tr("focus.task_unlink"),
                                                theme.accent,
                                            ))
                                            .fill(Color32::TRANSPARENT)
                                            .min_size(egui::vec2(inner_w, 20.0)),
                                        )
                                        .clicked()
                                {
                                    self.pomodoro.unlink_task();
                                    self.save_pomodoro();
                                    picker_open = false;
                                }
                                let open_todos: Vec<(String, String)> = self
                                    .todos
                                    .iter()
                                    .filter(|t| !t.done)
                                    .map(|t| (t.id.clone(), t.text.clone()))
                                    .collect();
                                if open_todos.is_empty() {
                                    ui.add(
                                        egui::Label::new(style::cap(
                                            self.tr("focus.task_empty"),
                                            theme.dim,
                                        ))
                                        .truncate(),
                                    );
                                } else {
                                    let list_max_h =
                                        (max_bottom - POPUP_MARGIN - ui.cursor().top()).max(0.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("focus_task_picker_scroll")
                                        .min_scrolled_height(0.0)
                                        .max_height(list_max_h)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            let pad_x = ui.spacing().button_padding.x * 2.0 + 2.0;
                                            for (id, text) in open_todos {
                                                let row_w = ui.available_width().min(inner_w);
                                                let selected = self
                                                    .pomodoro
                                                    .linked_task_id
                                                    .as_deref()
                                                    == Some(id.as_str());
                                                let disp = widgets::ellipsis_sized(
                                                    ui,
                                                    &text,
                                                    (row_w - pad_x).max(16.0),
                                                    style::T_CAPTION,
                                                );
                                                let resp = ui.add_sized(
                                                    [row_w, 18.0],
                                                    egui::SelectableLabel::new(
                                                        selected,
                                                        style::cap(
                                                            disp,
                                                            if selected {
                                                                theme.ink
                                                            } else {
                                                                theme.dim
                                                            },
                                                        ),
                                                    ),
                                                );
                                                if resp.on_hover_text(&text).clicked() {
                                                    self.pomodoro.link_task(id, text);
                                                    self.save_pomodoro();
                                                    picker_open = false;
                                                }
                                            }
                                        });
                                }
                            });
                    });
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let popup_hit_rect = area_resp.response.rect.expand(POPUP_STROKE);
                let outside_click = ui.input(|i| i.pointer.any_click())
                    && ui.input(|i| {
                        i.pointer
                            .interact_pos()
                            .map(|p| !popup_hit_rect.contains(p) && !anchor.contains(p))
                            .unwrap_or(false)
                    });
                if esc || outside_click {
                    picker_open = false;
                }
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(picker_id, picker_open));

        let _ = Sense::hover();
        let _ = Icon::Timer;
    }

    fn draw_pomodoro_recap(
        &self,
        ui: &mut egui::Ui,
        width: f32,
        body_h: f32,
        theme: &crate::presentation::theme::Theme,
    ) {
        let target = self.settings.daily_focus_target.max(1);
        ui.allocate_ui_with_layout(
            egui::vec2(width, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing.y = style::S1;
                ui.horizontal(|ui| {
                    ui.label(style::cap(
                        format!(
                            "{}: {}/{}",
                            self.tr("focus.target_label"),
                            self.pomodoro.sessions_today,
                            target
                        ),
                        theme.ink,
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(style::cap(
                            format!(
                                "{}: {}",
                                self.tr("focus.recap_time"),
                                format_focus_duration(self.pomodoro.focus_secs_today)
                            ),
                            theme.dim,
                        ));
                    });
                });

                if self.pomodoro.task_summaries_today.is_empty() {
                    ui.add_space(style::S2);
                    ui.label(style::cap(self.tr("focus.recap_empty"), theme.faint));
                } else {
                    let list_h = (body_h - 20.0).max(36.0);
                    egui::ScrollArea::vertical()
                        .id_salt("focus_recap_scroll")
                        .max_height(list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for entry in &self.pomodoro.task_summaries_today {
                                let title = if entry.task_title.trim().is_empty() {
                                    self.tr("focus.task_none")
                                } else {
                                    entry.task_title.as_str()
                                };
                                let row_w = ui.available_width();
                                let metric = format!(
                                    "{}x • {}",
                                    entry.sessions,
                                    format_focus_duration(entry.focus_secs)
                                );
                                // Gambar kanan-ke-kiri agar metrik selalu terlihat dan judul terpotong di sisa lebar.
                                ui.horizontal(|ui| {
                                    ui.set_width(row_w);
                                    ui.spacing_mut().item_spacing.x = style::S2;
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(style::cap(metric, theme.dim));
                                            let title_w = ui.available_width().max(0.0);
                                            if title_w > 0.0 {
                                                let disp = widgets::ellipsis_sized(
                                                    ui,
                                                    title,
                                                    title_w,
                                                    style::T_CAPTION,
                                                );
                                                ui.with_layout(
                                                    egui::Layout::left_to_right(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.set_max_width(title_w);
                                                        ui.add(
                                                            egui::Label::new(style::cap(
                                                                disp, theme.ink,
                                                            ))
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(title);
                                                    },
                                                );
                                            }
                                        },
                                    );
                                });
                            }
                        });
                }
            },
        );
    }
}
