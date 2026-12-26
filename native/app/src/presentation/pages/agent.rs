//! Halaman Claude Code Agent & Interactive Permission Approval dengan Blob Mascot Noki.

use crate::app::Noktah;
use crate::presentation::{
    markdown::render_markdown, mascot::MascotRenderer, mini, style, widgets,
};
use eframe::egui::{self, Color32, FontId, Frame, Margin, Rect, Rounding, Stroke, Vec2};
use noktah_core::model::{AgentStatus, PermissionDecision};

impl Noktah {
    /// Menggambar halaman aktivitas Claude Code, maskot blob interaktif, dan dialog persetujuan.
    pub fn draw_page_agent(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let anim_t = self.anim.elapsed().as_secs_f32();

        // 1. Tangani hotkey keyboard (Alt+Y untuk Allow, Alt+D untuk Deny — hindari bentrok Alt+N global)
        // Hanya saat Agent halaman aktif: selama bergeser keluar halaman ini masih
        // digambar, dan izin tidak boleh terjawab dari halaman yang ditinggalkan.
        let is_alt = self.current_page == crate::app::NotchPage::Agent
            && ui.input(|i| i.modifiers.alt);
        let key_y = ui.input(|i| i.key_pressed(egui::Key::Y));
        let key_d = ui.input(|i| i.key_pressed(egui::Key::D));

        if is_alt && key_y {
            self.resolve_front_permission(
                PermissionDecision {
                    behavior: "allow".into(),
                    message: None,
                    updated_input: None,
                },
                Some("Approved by user via Alt+Y"),
                now_ms,
            );
        } else if is_alt && key_d {
            self.resolve_front_permission(
                PermissionDecision {
                    behavior: "deny".into(),
                    message: Some("Rejected via Noktah Alt+D".into()),
                    updated_input: None,
                },
                None,
                now_ms,
            );
        }

        // Header sejajar dengan halaman lain (`x = area.left() = 16`).
        let _header_h = widgets::page_header(ui, "AGENT", &theme, |ui| {
            ui.spacing_mut().item_spacing.x = style::S1;
            if let AgentStatus::ToolRunning { start_time, .. } = &self.agent.status {
                let elapsed_sec = (now_ms - start_time).max(0) / 1000;
                ui.label(style::micro_mono(
                    format!("{:02}:{:02}s", elapsed_sec / 60, elapsed_sec % 60),
                    Color32::from_rgb(16, 185, 129),
                ));
            }
            if !self.agent.session_title.is_empty() {
                let max_ses_w = (ui.available_width() - style::S1).max(0.0);
                let title = widgets::ellipsis_sized(
                    ui,
                    &self.agent.session_title,
                    max_ses_w,
                    style::T_MICRO,
                );
                if !title.is_empty() {
                    ui.label(style::micro_text(title, theme.dim));
                }
            }
        });

        // Row Status Atas: Maskot Noki (kiri) + Status Card / Tombol Aksi (kanan)
        let mut allow_clicked = false;
        let mut deny_clicked = false;
        let mascot_dim = 38.0;
        let right_w = (area.width() - mascot_dim - style::S2).max(80.0);

        ui.horizontal(|ui| {
            // 1. Maskot Interaktif Noki (38x38 px)
            let (mascot_rect, mascot_resp) =
                ui.allocate_exact_size(Vec2::new(mascot_dim, mascot_dim), egui::Sense::click());

            if mascot_resp.clicked() && !self.reduce_motion {
                self.mascot.trigger_squish(anim_t);
            }

            MascotRenderer::draw_card(
                ui.painter(),
                mascot_rect,
                &self.mascot,
                &self.agent.status,
                self.agent.active,
                if self.reduce_motion { 0.0 } else { anim_t },
            );

            if mascot_resp.hovered() {
                mascot_resp.on_hover_text("Noki • Maskot Noktah (Klik untuk memencet!)");
            }

            ui.add_space(style::S2);

            // 2. Bar Status / Action Card di samping Maskot
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.spacing_mut().item_spacing.y = style::S1;

                match &self.agent.status {
                    AgentStatus::AwaitingApproval(req) => {
                        let queue_len = self.pending_permissions.len();
                        let header_lbl = if queue_len > 1 {
                            format!("PERMISSION REQUIRED (1/{queue_len})")
                        } else {
                            "PERMISSION REQUIRED".to_string()
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::S1;
                            let hdr_resp = ui.label(
                                egui::RichText::new(header_lbl)
                                    .font(FontId::proportional(style::T_MICRO))
                                    .strong()
                                    .color(Color32::from_rgb(245, 158, 11)),
                            );
                            let clean_tool = mini::clean_tool_name(&req.tool_name);
                            let ses_info = req
                                .session_title
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .map(|s| format!(" • {s}"))
                                .unwrap_or_default();
                            let meta_full = format!("• {clean_tool}{ses_info}");
                            let rem_w = (right_w - hdr_resp.rect.width() - style::S1).max(0.0);
                            let meta_trunc =
                                widgets::ellipsis_sized(ui, &meta_full, rem_w, style::T_MICRO);
                            if !meta_trunc.is_empty() {
                                ui.label(
                                    egui::RichText::new(meta_trunc)
                                        .font(FontId::proportional(style::T_MICRO))
                                        .color(Color32::from_rgb(226, 232, 240)),
                                );
                            }
                        });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::S2;
                            let btn_allow = egui::Button::new(
                                egui::RichText::new("Allow (Alt+Y)")
                                    .font(FontId::proportional(style::T_MICRO))
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(16, 185, 129))
                            .rounding(Rounding::same(5.0));

                            if ui.add(btn_allow).clicked() {
                                allow_clicked = true;
                            }

                            let btn_deny = egui::Button::new(
                                egui::RichText::new("Deny (Alt+D)")
                                    .font(FontId::proportional(style::T_MICRO))
                                    .color(Color32::from_rgb(248, 113, 113)),
                            )
                            .fill(Color32::from_rgba_unmultiplied(239, 68, 68, 40))
                            .rounding(Rounding::same(5.0));

                            if ui.add(btn_deny).clicked() {
                                deny_clicked = true;
                            }
                        });
                    }
                    AgentStatus::ToolRunning { tool, .. } => {
                        let clean_tool = mini::clean_tool_name(tool);
                        let lbl = widgets::ellipsis_sized(
                            ui,
                            &format!("Running Tool: [{clean_tool}]"),
                            right_w,
                            style::T_CAPTION,
                        );
                        ui.label(
                            egui::RichText::new(lbl)
                                .font(FontId::proportional(style::T_CAPTION))
                                .strong()
                                .color(Color32::from_rgb(16, 185, 129)),
                        );
                        ui.label(style::micro_text(
                            "Sedang mengeksekusi di background...",
                            theme.dim,
                        ));
                    }
                    AgentStatus::PromptSubmitted { prompt, .. } => {
                        let preview = widgets::ellipsis_sized(
                            ui,
                            &format!("> {prompt}"),
                            right_w,
                            style::T_CAPTION,
                        );
                        ui.label(style::cap(preview, theme.ink));
                        ui.label(style::micro_text("Agent sedang memproses...", theme.dim));
                    }
                    AgentStatus::Completed { summary, .. } => {
                        let summary_trunc = widgets::ellipsis_sized(
                            ui,
                            &format!("✔ {summary}"),
                            right_w,
                            style::T_CAPTION,
                        );
                        ui.label(
                            egui::RichText::new(summary_trunc)
                                .font(FontId::proportional(style::T_CAPTION))
                                .strong()
                                .color(Color32::from_rgb(16, 185, 129)),
                        );
                        ui.label(style::micro_text(
                            "Jawaban lengkap tersedia di bawah (dapat di-scroll)",
                            theme.dim,
                        ));
                    }
                    AgentStatus::Error { message, .. } => {
                        ui.label(
                            egui::RichText::new("Error / Gagal")
                                .font(FontId::proportional(style::T_CAPTION))
                                .strong()
                                .color(Color32::from_rgb(239, 68, 68)),
                        );
                        let err_trunc =
                            widgets::ellipsis_sized(ui, message, right_w, style::T_MICRO);
                        ui.label(
                            egui::RichText::new(err_trunc)
                                .font(FontId::proportional(style::T_MICRO))
                                .color(Color32::from_rgb(248, 113, 113)),
                        );
                    }
                    AgentStatus::Subagents(subs) => {
                        ui.label(style::cap(
                            format!("Subagents ({} aktif)", subs.len()),
                            theme.accent,
                        ));
                    }
                    AgentStatus::Idle => {
                        ui.label(style::cap("Agent Idle • Ready for prompts", theme.dim));
                        ui.label(style::micro_text(
                            "Klik Noki untuk memencet karakternya!",
                            theme.faint,
                        ));
                    }
                }
            });
        });

        // Eksekusi aksi approval di luar borrow
        if allow_clicked {
            self.resolve_front_permission(
                PermissionDecision {
                    behavior: "allow".into(),
                    message: None,
                    updated_input: None,
                },
                Some("Allowed by user"),
                now_ms,
            );
        } else if deny_clicked {
            self.resolve_front_permission(
                PermissionDecision {
                    behavior: "deny".into(),
                    message: Some("Rejected via Noktah UI".into()),
                    updated_input: None,
                },
                None,
                now_ms,
            );
        }

        ui.add_space(1.0);

        // Bingkai detail berada di LUAR ScrollArea sehingga seluruh bingkai tetap
        // utuh di dalam y <= 132 dan hanya isinya yang menggulir di dalam bingkai.
        let margin = Margin::symmetric(style::S2, style::S1);
        let stroke_w = 1.0;
        let box_max_h = (area.bottom() - ui.cursor().top() - stroke_w).max(0.0);
        let inner_scroll_h = (box_max_h - margin.sum().y).max(0.0);
        let inner_w = (area.width() - margin.sum().x).max(0.0);

        match &self.agent.status.clone() {
            AgentStatus::Completed { last_message, .. } => {
                if !last_message.is_empty() {
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(20, 22, 28, 160))
                        .rounding(Rounding::same(style::R_SMALL))
                        .stroke(Stroke::new(stroke_w, Color32::from_white_alpha(18)))
                        .inner_margin(margin)
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            egui::ScrollArea::vertical()
                                .id_salt("agent_markdown_scroll")
                                .max_height(inner_scroll_h)
                                .min_scrolled_height(0.0)
                                .auto_shrink([false, true])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    render_markdown(ui, last_message, &theme);
                                });
                        });
                } else {
                    ui.label(style::micro_text("Tidak ada pesan balasan.", theme.dim));
                }
            }
            AgentStatus::AwaitingApproval(req) => {
                let preview =
                    if let Some(cmd) = req.tool_input.get("command").and_then(|v| v.as_str()) {
                        cmd.to_string()
                    } else if let Some(path) =
                        req.tool_input.get("file_path").and_then(|v| v.as_str())
                    {
                        format!("File Path: {}", path)
                    } else {
                        serde_json::to_string_pretty(&req.tool_input).unwrap_or_default()
                    };

                Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(28, 22, 14, 200))
                    .rounding(Rounding::same(style::R_SMALL))
                    .stroke(Stroke::new(stroke_w, Color32::from_rgb(245, 158, 11)))
                    .inner_margin(margin)
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt("agent_markdown_scroll")
                            .max_height(inner_scroll_h)
                            .min_scrolled_height(0.0)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(preview)
                                            .font(FontId::monospace(style::T_MICRO))
                                            .color(Color32::from_rgb(241, 245, 249)),
                                    )
                                    .wrap(),
                                );
                            });
                    });
            }
            AgentStatus::ToolRunning { input, .. } => {
                let detail = if let Some(cmd) = input.get("command").and_then(|v| v.as_str()) {
                    cmd
                } else if let Some(p) = input.get("file_path").and_then(|v| v.as_str()) {
                    p
                } else {
                    "sedang berjalan..."
                };

                Frame::none()
                    .fill(Color32::from_black_alpha(150))
                    .rounding(Rounding::same(style::R_SMALL))
                    .stroke(Stroke::new(stroke_w, Color32::from_white_alpha(20)))
                    .inner_margin(margin)
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt("agent_markdown_scroll")
                            .max_height(inner_scroll_h)
                            .min_scrolled_height(0.0)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(detail)
                                            .font(FontId::monospace(style::T_MICRO))
                                            .color(theme.ink),
                                    )
                                    .wrap(),
                                );
                            });
                    });
            }
            AgentStatus::PromptSubmitted { prompt, .. } => {
                if prompt.len() > 36 {
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(24, 20, 36, 180))
                        .rounding(Rounding::same(style::R_SMALL))
                        .stroke(Stroke::new(
                            stroke_w,
                            Color32::from_rgba_unmultiplied(139, 92, 246, 60),
                        ))
                        .inner_margin(margin)
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            egui::ScrollArea::vertical()
                                .id_salt("agent_markdown_scroll")
                                .max_height(inner_scroll_h)
                                .min_scrolled_height(0.0)
                                .auto_shrink([false, true])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    render_markdown(ui, prompt, &theme);
                                });
                        });
                }
            }
            AgentStatus::Error { message, .. } => {
                Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(36, 16, 16, 180))
                    .rounding(Rounding::same(style::R_SMALL))
                    .stroke(Stroke::new(stroke_w, Color32::from_rgb(239, 68, 68)))
                    .inner_margin(margin)
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt("agent_markdown_scroll")
                            .max_height(inner_scroll_h)
                            .min_scrolled_height(0.0)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(message)
                                            .font(FontId::monospace(style::T_MICRO))
                                            .color(Color32::from_rgb(254, 202, 202)),
                                    )
                                    .wrap(),
                                );
                            });
                    });
            }
            AgentStatus::Subagents(subs) => {
                egui::ScrollArea::vertical()
                    .id_salt("agent_markdown_scroll")
                    .max_height(box_max_h)
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(area.width());
                        for s in subs {
                            ui.label(style::micro_mono(
                                format!("• {} [{}]", s.agent_type, s.status),
                                theme.accent,
                            ));
                        }
                    });
            }
            AgentStatus::Idle => {
                ui.label(style::micro_text(
                    "Menunggu perintah agent atau CLI hook...",
                    theme.faint,
                ));
            }
        }
    }
}
