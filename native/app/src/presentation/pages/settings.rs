//! Isi jendela Setelan dengan tabbed UI .
//!
//! Setiap tab punya fokus: General (start behavior, language), Display (window chrome),
//! Appearance (colors, glass effect), Music (lyrics, pill), Tasks (todo reminders),
//! Pomodoro (focus settings), AI (provider, model), About (version).

use crate::app::{Noktah, SettingsTab};
use crate::presentation::{style, theme::Theme, widgets};
use eframe::egui::{self, Color32};
use noktah_core::{i18n, model::PomodoroMode};

/// Baris setelan bertumpuk: judul + keterangan lebar penuh di atas, kontrol di bawah.
///
/// Dipakai untuk kontrol lebar agar kolom teks tidak menyempit pada jendela 640 px
/// dan kontrol tidak menimpa teks pada frame pertama.
fn row_stacked(
    ui: &mut egui::Ui,
    label: &str,
    ket: &str,
    theme: &Theme,
    isi: impl FnOnce(&mut egui::Ui),
) {
    ui.label(style::text(label, theme.ink));
    if !ket.is_empty() {
        ui.label(style::cap(ket, theme.faint));
    }
    ui.add_space(style::S2);
    ui.horizontal_wrapped(|ui| {
        isi(ui);
    });
}

impl Noktah {
    pub(crate) fn draw_settings_tab_content(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme;
        let lang = self.lang;

        match self.settings_tab {
            SettingsTab::General => self.draw_general_tab(ui, lang, theme),
            SettingsTab::Display => self.draw_display_tab(ui, lang, theme),
            SettingsTab::Appearance => self.draw_appearance_tab(ui, lang, theme),
            SettingsTab::Music => self.draw_music_tab(ui, lang, theme),
            SettingsTab::Todo => self.draw_todo_tab(ui, lang, theme),
            SettingsTab::Pomodoro => self.draw_pomodoro_tab(ui, lang, theme),
            SettingsTab::Ai => self.draw_ai_tab(ui, lang, theme),
            SettingsTab::About => self.draw_about_tab(ui, lang, theme),
        }
    }

    /// Tab 0: General — start behavior, language
    fn draw_general_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.section_startup"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.start_with_windows"),
                i18n::t(lang, "settings.start_with_windows_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.start_with_windows, &theme) {
                        let _ = crate::infrastructure::os::set_autostart(self.settings.start_with_windows);
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.default_page"),
                i18n::t(lang, "settings.default_page_desc"),
                &theme,
                |ui| {
                    egui::ComboBox::from_id_salt("default_page")
                        .selected_text(self.settings.default_page.label(lang))
                        .show_ui(ui, |ui| {
                            for page in noktah_core::DefaultPage::ALL {
                                if ui
                                    .selectable_label(self.settings.default_page == page, page.label(lang))
                                    .clicked()
                                {
                                    self.settings.default_page = page;
                                    self.touch_settings();
                                }
                            }
                        });
                },
            );
        });

        widgets::section(ui, i18n::t(lang, "settings.language"), &theme);
        widgets::card_group(ui, |ui| {
            ui.horizontal(|ui| {
                for (label, target_lang) in [
                    ("Indonesia", noktah_core::Lang::Id),
                    ("English", noktah_core::Lang::En),
                ] {
                    if widgets::chip_button(
                        ui,
                        label,
                        self.settings.language == target_lang,
                        &theme,
                    ) && self.settings.language != target_lang
                    {
                        self.settings.language = target_lang;
                        self.lang = target_lang;
                        self.touch_settings();
                        if self.settings.lyrics_translate_lang == noktah_core::LyricTranslateTarget::App
                        {
                            self.clear_lyrics_translations_and_refresh();
                        }
                    }
                }
            });
        });
    }

    /// Tab 1: Display — window chrome, notch shape, animations
    fn draw_display_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.section_window"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.always_on_top"),
                i18n::t(lang, "settings.always_on_top_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.always_on_top, &theme) {
                        crate::infrastructure::os::set_always_on_top(self.settings.always_on_top);
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.start_expanded"),
                i18n::t(lang, "settings.start_expanded_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.start_expanded, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.fullscreen_autohide"),
                i18n::t(lang, "settings.fullscreen_autohide_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.fullscreen_autohide, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.custom_tiles"),
                i18n::t(lang, "settings.custom_tiles_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.custom_tiles_enabled, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.monitor_mode"),
                i18n::t(lang, "settings.monitor_mode_desc"),
                &theme,
                |ui| {
                    let cur_label = self.settings.monitor_mode.label(lang);
                    egui::ComboBox::from_id_salt("settings_monitor_mode")
                        .selected_text(cur_label)
                        .show_ui(ui, |ui| {
                            for m in noktah_core::MonitorMode::ALL {
                                if ui
                                    .selectable_label(self.settings.monitor_mode == m, m.label(lang))
                                    .clicked()
                                {
                                    self.settings.monitor_mode = m;
                                    self.touch_settings();
                                }
                            }
                        });
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.notch_move"),
                i18n::t(lang, "settings.notch_move_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.notch_move_enabled, &theme) {
                        self.hover.notch_offset.store(
                            self.settings.effective_notch_offset().to_bits(),
                            std::sync::atomic::Ordering::Relaxed,
                        );
                        self.touch_settings();
                    }
                },
            );
            if self.settings.notch_move_enabled {
                widgets::card_divider(ui);
                row_stacked(
                    ui,
                    i18n::t(lang, "settings.notch_position"),
                    i18n::t(lang, "settings.notch_position_desc"),
                    &theme,
                    |ui| {
                        ui.spacing_mut().slider_width = 180.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut self.settings.notch_offset, -1.0..=1.0)
                                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                    .custom_parser(|s| {
                                        s.trim()
                                            .trim_end_matches('%')
                                            .trim()
                                            .parse::<f64>()
                                            .ok()
                                            .map(|v| v / 100.0)
                                    })
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.settings.notch_offset = self.settings.notch_offset.clamp(-1.0, 1.0);
                            self.hover.notch_offset.store(
                                self.settings.effective_notch_offset().to_bits(),
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            self.touch_settings();
                        }
                        if widgets::chip_button(
                            ui,
                            i18n::t(lang, "settings.notch_center"),
                            false,
                            &theme,
                        ) {
                            self.settings.notch_offset = 0.0;
                            self.hover
                                .notch_offset
                                .store(0.0f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
                            self.touch_settings();
                        }
                    },
                );
            }
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.home_widget"),
                i18n::t(lang, "settings.home_widget_desc"),
                &theme,
                |ui| {
                    let cur_label = i18n::t(lang, self.settings.home_widget.label_key());
                    egui::ComboBox::from_id_salt("settings_home_widget")
                        .selected_text(cur_label)
                        .show_ui(ui, |ui| {
                            for w in noktah_core::settings::HomeWidget::ALL {
                                if ui
                                    .selectable_label(
                                        self.settings.home_widget == w,
                                        i18n::t(lang, w.label_key()),
                                    )
                                    .clicked()
                                {
                                    self.settings.home_widget = w;
                                    self.touch_settings();
                                }
                            }
                        });
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.audio_hud"),
                i18n::t(lang, "settings.audio_hud_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.audio_hud_enabled, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.file_shelf"),
                i18n::t(lang, "settings.file_shelf_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.file_shelf_enabled, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.calendar_enabled"),
                i18n::t(lang, "settings.calendar_enabled_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.calendar_enabled, &theme) {
                        self.touch_settings();
                    }
                },
            );
            if self.settings.calendar_enabled {
                widgets::card_divider(ui);
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "settings.calendar_ics_path"),
                    i18n::t(lang, "settings.calendar_ics_path_desc"),
                    &theme,
                    |ui| {
                        let mut path_buf = self.settings.calendar_ics_path.clone();
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut path_buf)
                                .hint_text(widgets::hint(r"%APPDATA%\Noktah\calendar.ics", &theme))
                                .desired_width(170.0),
                        );
                        if resp.changed() {
                            self.settings.calendar_ics_path = path_buf;
                            self.calendar_events.clear();
                            if self.settings.calendar_ics_path.trim().is_empty() {
                                self.calendar_error = None;
                            }
                            self.calendar_debounce_at = Some(std::time::Instant::now());
                            self.touch_settings();
                        }
                    },
                );
                if let Some(err) = &self.calendar_error {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {}",
                            i18n::t(lang, "settings.calendar_ics_error"),
                            err
                        ))
                        .size(style::T_CAPTION)
                        .color(Color32::from_rgb(239, 68, 68)),
                    );
                }
                widgets::card_divider(ui);
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "settings.calendar_reminder"),
                    i18n::t(lang, "settings.calendar_reminder_desc"),
                    &theme,
                    |ui| {
                        // Urutan dibalik karena row_desc memakai right_to_left,
                        // sehingga tampilan kiri ke kanan tetap: Mati, 5m, 10m, 15m.
                        let off_label = i18n::t(lang, "settings.calendar_reminder_off");
                        for (label, minutes) in [
                            ("15m", 15),
                            ("10m", 10),
                            ("5m", 5),
                            (off_label, 0u32),
                        ] {
                            if widgets::chip_button(
                                ui,
                                label,
                                self.settings.calendar_reminder_minutes == minutes,
                                &theme,
                            ) && self.settings.calendar_reminder_minutes != minutes
                            {
                                self.settings.calendar_reminder_minutes = minutes;
                                self.touch_settings();
                            }
                        }
                    },
                );
            }
        });

        widgets::section(ui, i18n::t(lang, "settings.section_notch_motion"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.minimal_notch"),
                i18n::t(lang, "settings.minimal_notch_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.minimal_notch, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.squircle"), &theme, |ui| {
                if widgets::toggle(ui, &mut self.settings.squircle, &theme) {
                    self.touch_settings();
                }
            });
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.animation"), &theme, |ui| {
                if widgets::toggle(ui, &mut self.settings.force_animation, &theme) {
                    self.reduce_motion =
                        !crate::infrastructure::os::animations_enabled() && !self.settings.force_animation;
                    self.touch_settings();
                }
            });
        });

        widgets::section(ui, i18n::t(lang, "settings.section_nav_menu"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "tab.home"),
                i18n::t(lang, "settings.nav_home_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_home, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "tab.music"),
                i18n::t(lang, "settings.nav_music_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_music, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.nav_focus"),
                i18n::t(lang, "settings.nav_focus_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_pomodoro, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "tab.tasks"),
                i18n::t(lang, "settings.nav_tasks_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_tasks, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "tab.system"),
                i18n::t(lang, "settings.nav_system_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_system, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.nav_ask"),
                i18n::t(lang, "settings.nav_ask_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_ask, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "tab.agent"),
                i18n::t(lang, "settings.nav_agent_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.nav_agent, &theme) {
                        self.touch_settings();
                    }
                },
            );
        });
    }

    /// Tab 2: Appearance — presets, accent color, glass effect, opacity
    pub(crate) fn draw_appearance_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.presets"), &theme);
        widgets::card_group(ui, |ui| {
            ui.label(style::cap(i18n::t(lang, "settings.presets_desc"), theme.dim));
            ui.add_space(style::S1);
            ui.horizontal_wrapped(|ui| {
                for preset in noktah_core::ThemePreset::built_in_presets() {
                    let dipilih = self.settings.theme_preset == preset.id_slug();
                    if widgets::chip_button(ui, &preset.name, dipilih, &theme) {
                        preset.apply_to(&mut self.settings);
                        self.custom_accent_input =
                            self.settings.custom_accent_hex.clone().unwrap_or_default();
                        self.touch_settings();
                    }
                }
            });
            widgets::card_divider(ui);
            ui.horizontal(|ui| {
                if widgets::chip_button(ui, i18n::t(lang, "settings.preset_export"), false, &theme) {
                    let preset = noktah_core::ThemePreset::from_settings("Custom", &self.settings);
                    if let Ok(json) = preset.to_json_pretty() {
                        let _ = self.bg_io.tx.send(crate::infrastructure::bg_io::BgIoCmd::SaveJson {
                            name: "theme-preset.json",
                            raw: json.clone(),
                        });
                        ui.output_mut(|o| o.copied_text = json);
                        self.banner = Some((
                            i18n::t(lang, "settings.preset_exported").to_string(),
                            std::time::Instant::now(),
                        ));
                    }
                }
                if widgets::chip_button(ui, i18n::t(lang, "settings.preset_import"), false, &theme) {
                    let _ = self
                        .bg_io
                        .tx
                        .send(crate::infrastructure::bg_io::BgIoCmd::ImportThemePreset {
                            epoch: self.settings_epoch,
                        });
                }
            });
        });

        widgets::section(ui, i18n::t(lang, "settings.section_theme_accent"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.accent"),
                i18n::t(lang, "settings.accent_desc"),
                &theme,
                |ui| {
                    // Urutan dibalik karena row_desc memakai right_to_left,
                    // sehingga tampilan kiri ke kanan mengikuti urutan enum.
                    for accent in noktah_core::Accent::ALL.into_iter().rev() {
                        let dipilih = self.settings.accent == accent && self.settings.custom_accent_hex.is_none();
                        let [r, g, b] = accent.rgb();
                        if widgets::swatch(ui, Color32::from_rgb(r, g, b), dipilih, &theme) {
                            self.settings.accent = accent;
                            self.settings.custom_accent_hex = None;
                            self.custom_accent_input.clear();
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        }
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.custom_accent"),
                i18n::t(lang, "settings.custom_accent_desc"),
                &theme,
                |ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.custom_accent_input)
                            .id(egui::Id::new("custom_accent_hex_input"))
                            .hint_text(widgets::hint("#RRGGBB", &theme))
                            .desired_width(85.0),
                    );
                    if resp.changed() {
                        let trimmed = self.custom_accent_input.trim();
                        if trimmed.is_empty() {
                            self.settings.custom_accent_hex = None;
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        } else if let Some(rgb) = noktah_core::theme_preset::parse_hex_rgb(trimmed) {
                            self.settings.custom_accent_hex = Some(noktah_core::theme_preset::format_hex_rgb(rgb));
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        }
                    }
                    let is_invalid = !self.custom_accent_input.trim().is_empty()
                        && noktah_core::theme_preset::parse_hex_rgb(self.custom_accent_input.trim()).is_none();
                    if is_invalid {
                        ui.label(
                            egui::RichText::new(i18n::t(lang, "settings.custom_accent_invalid"))
                                .size(style::T_CAPTION)
                                .color(Color32::from_rgb(239, 68, 68)),
                        );
                    }
                    if self.settings.custom_accent_hex.is_some() || !self.custom_accent_input.is_empty() {
                        if widgets::chip_button(ui, i18n::t(lang, "common.reset"), false, &theme) {
                            self.custom_accent_input.clear();
                            self.settings.custom_accent_hex = None;
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        }
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.dynamic_accent"),
                i18n::t(lang, "settings.dynamic_accent_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.dynamic_accent, &theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.glass"),
                &format!("{:.0}%", self.settings.opacity * 100.0),
                &theme,
                |ui| {
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.opacity, 0.5..=1.0)
                                .show_value(false)
                                .trailing_fill(true),
                        )
                        .changed()
                    {
                        self.settings.theme_preset = "custom".into();
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.glass_specular"),
                &format!("{:.0}%", self.settings.glass_specular * 100.0),
                &theme,
                |ui| {
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.glass_specular, 0.0..=1.0)
                                .show_value(false)
                                .trailing_fill(true),
                        )
                        .changed()
                    {
                        self.settings.theme_preset = "custom".into();
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.ears"), &theme, |ui| {
                if widgets::toggle(ui, &mut self.settings.ears, &theme) {
                    self.touch_settings();
                }
            });
        });

        widgets::section(ui, i18n::t(lang, "settings.glass_effect"), &theme);
        widgets::card_group(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for efek in noktah_core::settings::GlassEffect::ALL {
                    let dipilih = self.settings.glass_effect == efek;
                    if widgets::chip_button(ui, efek.label(lang), dipilih, &theme) {
                        self.settings.glass_effect = efek;
                        self.settings.theme_preset = "custom".into();
                        self.touch_settings();
                    }
                }
            });
            if self.settings.glass_effect.uses_blur() {
                widgets::card_divider(ui);
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "settings.glass_blur"),
                    &format!("{} px", self.settings.glass_blur_radius),
                    &theme,
                    |ui| {
                        ui.spacing_mut().slider_width = 150.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut self.settings.glass_blur_radius, 1..=5)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        }
                    },
                );
                widgets::card_divider(ui);
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "settings.glass_saturation"),
                    &format!("{:.2}x", self.settings.glass_saturation),
                    &theme,
                    |ui| {
                        ui.spacing_mut().slider_width = 150.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut self.settings.glass_saturation, 0.8..=2.0)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.settings.theme_preset = "custom".into();
                            self.touch_settings();
                        }
                    },
                );
            }
        });
    }

    /// Tab 3: Music — lyrics, pill content
    fn draw_music_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.lyrics"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.lyrics_enabled"),
                i18n::t(lang, "settings.lyrics_enabled_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.lyrics_enabled, &theme) {
                        self.touch_settings();
                        if self.settings.lyrics_enabled && self.media.active {
                            let track = format!("{}|{}", self.media.title, self.media.artist);
                            if self.lyrics_for != track || self.lyrics.is_empty() {
                                self.lyrics_for = track.clone();
                                self.lyrics_status = crate::app::LyricsStatus::Searching;
                                self.lyrics_provider.clear();
                                self.lyrics_synced = false;
                                let req = self.build_lyrics_request(track);
                                let _ = self.lyrics_client.tx.send(req);
                            }
                        }
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.lyric_offset"),
                &format!("{} ms", self.settings.lyric_offset_ms),
                &theme,
                |ui| {
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.lyric_offset_ms, -3000..=3000)
                                .show_value(false)
                                .trailing_fill(true),
                        )
                        .changed()
                    {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            let cur_lyric_px = self.settings.clamped_lyric_font_size();
            let lyric_desc = format!(
                "{:.1} px — {}",
                cur_lyric_px,
                i18n::t(lang, "settings.lyric_font_size_desc")
            );
            row_stacked(
                ui,
                i18n::t(lang, "settings.lyric_font_size"),
                &lyric_desc,
                &theme,
                |ui| {
                    if widgets::chip_button(ui, "−", false, &theme) {
                        self.settings.lyric_font_size = (self.settings.clamped_lyric_font_size()
                            - 0.5)
                            .clamp(
                                noktah_core::Settings::LYRIC_FONT_SIZE_MIN,
                                noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
                            );
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                    ui.spacing_mut().slider_width = 150.0;
                    let resp = ui.add(
                        egui::Slider::new(
                            &mut self.settings.lyric_font_size,
                            noktah_core::Settings::LYRIC_FONT_SIZE_MIN
                                ..=noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
                        )
                        .step_by(0.5)
                        .show_value(false)
                        .trailing_fill(true),
                    );
                    if resp.changed() {
                        self.touch_settings();
                    }
                    if resp.drag_stopped() && self.save_at.is_some() {
                        self.queue_pending_saves();
                    }
                    if widgets::chip_button(ui, "+", false, &theme) {
                        self.settings.lyric_font_size = (self.settings.clamped_lyric_font_size()
                            + 0.5)
                            .clamp(
                                noktah_core::Settings::LYRIC_FONT_SIZE_MIN,
                                noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
                            );
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                    if widgets::chip_button(
                        ui,
                        i18n::t(lang, "settings.font_reset"),
                        false,
                        &theme,
                    ) {
                        self.settings.lyric_font_size =
                            noktah_core::Settings::DEFAULT_LYRIC_FONT_SIZE;
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.lyrics_romaji"),
                i18n::t(lang, "settings.lyrics_romaji_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.lyrics_romaji, &theme) {
                        self.touch_settings();
                        self.refresh_lyrics_enrichment();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.lyrics_translate"),
                i18n::t(lang, "settings.lyrics_translate_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.lyrics_translate, &theme) {
                        self.touch_settings();
                        self.refresh_lyrics_enrichment();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.lyrics_translate_lang"),
                i18n::t(lang, "settings.lyrics_translate_lang_desc"),
                &theme,
                |ui| {
                    egui::ComboBox::from_id_salt("lyrics_translate_lang")
                        .selected_text(self.settings.lyrics_translate_lang.label(lang))
                        .show_ui(ui, |ui| {
                            for target in noktah_core::LyricTranslateTarget::ALL {
                                if ui
                                    .selectable_label(
                                        self.settings.lyrics_translate_lang == target,
                                        target.label(lang),
                                    )
                                    .clicked()
                                {
                                    self.settings.lyrics_translate_lang = target;
                                    self.touch_settings();
                                    self.clear_lyrics_translations_and_refresh();
                                }
                            }
                        });
                },
            );
        });

        // Konten baris compact diatur sekali di sini lewat `draw_mini_row_settings`.
        // Sebelumnya ada section "Pill" terpisah yang mengatur item yang sama
        // (jam, cuaca, judul, lirik) tapi saklarnya tidak tersambung ke render —
        // duplikat yang membingungkan, jadi dihapus.
        ui.add_space(style::S2);
        self.draw_mini_row_settings(ui, lang, &theme);

        // Kartu ringkas preferensi lirik khusus lagu yang sedang diputar (#51).
        // Ditempatkan setelah `draw_mini_row_settings` agar posisi kontrol #31
        // tidak bergeser saat lagu mulai/berhenti diputar.
        ui.add_space(style::S2);
        widgets::section(ui, i18n::t(lang, "music.offset_track_override"), &theme);
        widgets::card_group(ui, |ui| {
            let has_track = self.current_track_key().is_some();
            if !has_track {
                ui.label(style::cap(i18n::t(lang, "music.no_active_track"), theme.dim));
            } else {
                let prefs = self.current_track_prefs().cloned().unwrap_or_default();
                let eff_offset = self.effective_lyric_offset_ms();
                let offset_status = if prefs.offset_ms.is_some() {
                    i18n::t(lang, "music.offset_track_override")
                } else {
                    i18n::t(lang, "music.offset_using_global")
                };
                let track_desc = format!(
                    "{} — {} ({})",
                    noktah_core::lyric_prefs::format_offset_ms(eff_offset),
                    self.media.title,
                    offset_status
                );
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "music.offset"),
                    &track_desc,
                    &theme,
                    |ui| {
                        if prefs.offset_ms.is_some()
                            && widgets::chip_button(
                                ui,
                                i18n::t(lang, "music.offset_reset"),
                                false,
                                &theme,
                            )
                        {
                            self.reset_track_offset_ms();
                        }
                        if widgets::chip_button(ui, "+100ms", false, &theme) {
                            self.set_track_offset_ms(eff_offset + 100);
                        }
                        if widgets::chip_button(ui, "−100ms", false, &theme) {
                            self.set_track_offset_ms(eff_offset - 100);
                        }
                    },
                );
                widgets::card_divider(ui);
                row_stacked(
                    ui,
                    i18n::t(lang, "music.source"),
                    prefs.source.label(lang),
                    &theme,
                    |ui| {
                        for src in noktah_core::lyric_prefs::LyricSource::ALL {
                            if widgets::chip_button(
                                ui,
                                src.label(lang),
                                prefs.source == src,
                                &theme,
                            ) {
                                self.set_track_lyric_source(src);
                            }
                        }
                        if prefs.has_override()
                            && widgets::chip_button(
                                ui,
                                i18n::t(lang, "settings.lyric_track_override_reset"),
                                false,
                                &theme,
                            )
                        {
                            self.clear_track_lyric_override();
                        }
                    },
                );
                widgets::card_divider(ui);
                row_stacked(
                    ui,
                    i18n::t(lang, "music.lrc_import"),
                    prefs
                        .local_lrc_path
                        .as_deref()
                        .unwrap_or_else(|| i18n::t(lang, "music.lrc_path_hint")),
                    &theme,
                    |ui| {
                        let input_w = (ui.available_width() - 108.0).clamp(140.0, 260.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.local_lrc_path_input)
                                .id(egui::Id::new("settings_local_lrc_path_input"))
                                .hint_text(widgets::hint(
                                    i18n::t(lang, "music.lrc_path_hint"),
                                    &theme,
                                ))
                                .desired_width(input_w),
                        );
                        if widgets::chip_button(
                            ui,
                            i18n::t(lang, "music.lrc_import"),
                            false,
                            &theme,
                        ) {
                            let trimmed = self.local_lrc_path_input.trim().to_string();
                            if !trimmed.is_empty() {
                                let _ = self.import_local_lrc_from_path(
                                    std::path::Path::new(&trimmed),
                                );
                            }
                        }
                    },
                );
                widgets::card_divider(ui);
                let mut allow_remote = prefs.allow_local_remote_enrich;
                widgets::row_desc(
                    ui,
                    i18n::t(lang, "music.local_remote_enrich"),
                    i18n::t(lang, "music.local_remote_enrich_desc"),
                    &theme,
                    |ui| {
                        if widgets::toggle(ui, &mut allow_remote, &theme) {
                            self.set_local_remote_enrich(allow_remote);
                        }
                    },
                );
            }
        });
    }

    /// Menu Pengaturan Baris Compact / Minimized Notch (pilihan elemen yang tampil saat notch tertutup)
    fn draw_mini_row_settings(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: &Theme) {
        widgets::section(ui, i18n::t(lang, "settings.mini_row"), theme);
        widgets::card_group(ui, |ui| {
            ui.label(
                egui::RichText::new(i18n::t(lang, "settings.mini_row_desc"))
                    .size(style::T_CAPTION)
                    .color(theme.dim),
            );
            ui.add_space(style::S1);

            // Preset Cepat Siap Pakai
            ui.horizontal_wrapped(|ui| {
                for preset in [
                    noktah_core::MiniPreset::ModeLirik,
                    noktah_core::MiniPreset::FokusLirik,
                    noktah_core::MiniPreset::Standar,
                    noktah_core::MiniPreset::Lengkap,
                ] {
                    if widgets::chip_button(ui, preset.label(lang), false, theme) {
                        self.settings.apply_preset(preset);
                        self.touch_settings();
                    }
                }
            });

            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_idle_on_pause"),
                i18n::t(lang, "settings.mini_idle_on_pause_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_idle_on_pause, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            let cur_mini_scale = self.settings.clamped_mini_font_scale();
            let mini_scale_desc = format!(
                "{:.0}% — {}",
                cur_mini_scale * 100.0,
                i18n::t(lang, "settings.mini_font_scale_desc")
            );
            row_stacked(
                ui,
                i18n::t(lang, "settings.mini_font_scale"),
                &mini_scale_desc,
                theme,
                |ui| {
                    if widgets::chip_button(ui, "−", false, theme) {
                        let next = ((self.settings.clamped_mini_font_scale() - 0.05) * 100.0).round()
                            / 100.0;
                        self.settings.mini_font_scale = next.clamp(
                            noktah_core::Settings::MINI_FONT_SCALE_MIN,
                            noktah_core::Settings::MINI_FONT_SCALE_MAX,
                        );
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                    ui.spacing_mut().slider_width = 150.0;
                    let resp = ui.add(
                        egui::Slider::new(
                            &mut self.settings.mini_font_scale,
                            noktah_core::Settings::MINI_FONT_SCALE_MIN
                                ..=noktah_core::Settings::MINI_FONT_SCALE_MAX,
                        )
                        .step_by(0.05)
                        .show_value(false)
                        .trailing_fill(true),
                    );
                    if resp.changed() {
                        self.touch_settings();
                    }
                    if resp.drag_stopped() && self.save_at.is_some() {
                        self.queue_pending_saves();
                    }
                    if widgets::chip_button(ui, "+", false, theme) {
                        let next = ((self.settings.clamped_mini_font_scale() + 0.05) * 100.0).round()
                            / 100.0;
                        self.settings.mini_font_scale = next.clamp(
                            noktah_core::Settings::MINI_FONT_SCALE_MIN,
                            noktah_core::Settings::MINI_FONT_SCALE_MAX,
                        );
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                    if widgets::chip_button(ui, i18n::t(lang, "settings.font_reset"), false, theme) {
                        self.settings.mini_font_scale =
                            noktah_core::Settings::DEFAULT_MINI_FONT_SCALE;
                        self.touch_settings();
                        self.queue_pending_saves();
                    }
                },
            );

            // Toggle Bebas Setiap Elemen
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_lyrics"),
                i18n::t(lang, "settings.mini_lyrics_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_lyrics, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_wave"),
                i18n::t(lang, "settings.mini_wave_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_wave, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_agent"),
                i18n::t(lang, "settings.mini_agent_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_agent, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_art"),
                i18n::t(lang, "settings.mini_art_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_art, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_title"),
                i18n::t(lang, "settings.mini_title_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_title, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_progress"),
                i18n::t(lang, "settings.mini_progress_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_progress, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_controls"),
                i18n::t(lang, "settings.mini_controls_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_controls, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_clock"),
                i18n::t(lang, "settings.mini_clock_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_clock, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_cpu"),
                i18n::t(lang, "settings.mini_monitor_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_cpu, theme) {
                        self.touch_settings();
                    }
                },
            );
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.mini_ram"),
                i18n::t(lang, "settings.mini_monitor_desc"),
                theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.mini_ram, theme) {
                        self.touch_settings();
                    }
                },
            );
        });
    }

    /// Tab 4: Todo / Tasks — todo settings
    pub(crate) fn draw_todo_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.section_tasks_reminders"), &theme);
        widgets::card_group(ui, |ui| {
            let active_count = self.todos.iter().filter(|t| !t.done).count();
            let reminder_count = noktah_core::reminders::pending_reminder_count(&self.todos);
            let stats = format!(
                "{active_count} {}, {reminder_count} {}",
                i18n::t(lang, "settings.todo_stats_active"),
                i18n::t(lang, "settings.todo_stats_reminders"),
            );
            ui.label(style::text(stats, theme.ink));
            ui.add_space(style::S1);
            ui.label(style::cap(i18n::t(lang, "settings.todo_tip"), theme.faint));
            let has_done = self.todos.iter().any(|t| t.done);
            if has_done {
                widgets::card_divider(ui);
                ui.horizontal(|ui| {
                    if widgets::chip_button(ui, i18n::t(lang, "settings.todo_clear_done"), false, &theme) {
                        self.todos.retain(|t| !t.done);
                        self.save_todos();
                    }
                });
            }
        });

        widgets::section(ui, i18n::t(lang, "settings.section_profile_location"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row(ui, i18n::t(lang, "settings.city"), &theme, |ui| {
                let mut teks = self.settings.city.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut teks)
                            .desired_width(170.0)
                            .hint_text(widgets::hint("Jakarta", &theme)),
                    )
                    .changed()
                {
                    self.settings.city = teks;
                    self.touch_settings();
                }
            });
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.name"), &theme, |ui| {
                let mut teks = self.settings.user_name.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut teks)
                            .desired_width(170.0)
                            .hint_text(widgets::hint(i18n::t(lang, "settings.name_hint"), &theme)),
                    )
                    .changed()
                {
                    self.settings.user_name = teks;
                    self.touch_settings();
                }
            });
        });
    }

    /// Tab 5: Pomodoro — focus timer settings
    fn draw_pomodoro_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, i18n::t(lang, "settings.section_focus_session"), &theme);
        widgets::card_group(ui, |ui| {
            widgets::row(
                ui,
                i18n::t(lang, "settings.focus_length"),
                &theme,
                |ui| {
                    let mut menit = self.settings.focus_minutes as f32;
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut menit, 5.0..=90.0)
                                .step_by(5.0)
                                .show_value(false)
                                .trailing_fill(true),
                        )
                        .changed()
                    {
                        self.settings.focus_minutes = menit as u32;
                        if !self.pomodoro.running && self.pomodoro.mode == PomodoroMode::Focus {
                            self.pomodoro.remaining_secs = self.settings.focus_minutes * 60;
                            self.save_pomodoro();
                        }
                        self.touch_settings();
                    }
                    ui.label(style::cap(
                        format!(
                            "{} {}",
                            self.settings.focus_minutes,
                            i18n::t(lang, "common.minutes_short")
                        ),
                        theme.faint,
                    ));
                },
            );
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.break_length"), &theme, |ui| {
                let mut menit = self.settings.break_minutes as f32;
                ui.spacing_mut().slider_width = 150.0;
                if ui
                    .add(
                        egui::Slider::new(&mut menit, 1.0..=30.0)
                            .step_by(1.0)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .changed()
                {
                    self.settings.break_minutes = menit as u32;
                    if !self.pomodoro.running {
                        if self.pomodoro.mode == PomodoroMode::ShortBreak {
                            self.pomodoro.remaining_secs = self.settings.break_minutes * 60;
                            self.save_pomodoro();
                        } else if self.pomodoro.mode == PomodoroMode::LongBreak {
                            self.pomodoro.remaining_secs =
                                (self.settings.break_minutes * 3).max(15) * 60;
                            self.save_pomodoro();
                        }
                    }
                    self.touch_settings();
                }
                ui.label(style::cap(
                    format!(
                        "{} {}",
                        self.settings.break_minutes,
                        i18n::t(lang, "common.minutes_short")
                    ),
                    theme.faint,
                ));
            });
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "focus.target"), &theme, |ui| {
                let mut target = self.settings.daily_focus_target as f32;
                ui.spacing_mut().slider_width = 150.0;
                if ui
                    .add(
                        egui::Slider::new(&mut target, 1.0..=20.0)
                            .step_by(1.0)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .changed()
                {
                    self.settings.daily_focus_target = target.round().clamp(1.0, 20.0) as u32;
                    self.touch_settings();
                }
                ui.label(style::cap(
                    format!("{}", self.settings.daily_focus_target),
                    theme.faint,
                ));
            });
            widgets::card_divider(ui);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.focus_dnd"),
                i18n::t(lang, "settings.focus_dnd_desc"),
                &theme,
                |ui| {
                    if widgets::toggle(ui, &mut self.settings.focus_dnd, &theme) {
                        self.touch_settings();
                    }
                },
            );
        });

        widgets::section(ui, i18n::t(lang, "settings.section_activity"), &theme);
        widgets::card_group(ui, |ui| {
            let focus_mins = self.pomodoro.focus_secs_today / 60;
            let target = self.settings.daily_focus_target.max(1);
            let summary = if lang == noktah_core::Lang::Id {
                format!(
                    "{}/{} sesi hari ini · {} mnt fokus · {} sesi dalam 7 hari terakhir",
                    self.pomodoro.sessions_today,
                    target,
                    focus_mins,
                    self.pomodoro.weekly_total()
                )
            } else {
                format!(
                    "{}/{} sessions today · {}m focus · {} in last 7 days",
                    self.pomodoro.sessions_today,
                    target,
                    focus_mins,
                    self.pomodoro.weekly_total()
                )
            };
            ui.label(style::cap(summary, theme.ink));
            if !self.pomodoro.task_summaries_today.is_empty() {
                widgets::card_divider(ui);
                for entry in &self.pomodoro.task_summaries_today {
                    let title = if entry.task_title.trim().is_empty() {
                        i18n::t(lang, "focus.task_none")
                    } else {
                        entry.task_title.as_str()
                    };
                    let mins = entry.focus_secs / 60;
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(style::cap(title, theme.dim)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(style::cap(
                                format!("{}x · {}m", entry.sessions, mins),
                                theme.faint,
                            ));
                        });
                    });
                }
            }
        });
    }

    /// Tab 6: AI — provider, model, API key & Mascot Hooks
    fn draw_ai_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        let is_id = lang == noktah_core::settings::Lang::Id;

        widgets::section(
            ui,
            if is_id {
                "Konfigurasi Model AI"
            } else {
                "AI Model Configuration"
            },
            &theme,
        );
        widgets::card_group(ui, |ui| {
            widgets::row(ui, i18n::t(lang, "settings.provider"), &theme, |ui| {
                egui::ComboBox::from_id_salt("penyedia")
                    .selected_text(self.settings.provider.label(lang))
                    .show_ui(ui, |ui| {
                        for p in noktah_core::Provider::ALL {
                            if ui
                                .selectable_label(self.settings.provider == p, p.label(lang))
                                .clicked()
                            {
                                self.settings.switch_provider(p);
                                self.ask_epoch = self.ask_epoch.wrapping_add(1);
                                self.touch_settings();
                            }
                        }
                    });
            });
            widgets::card_divider(ui);
            widgets::row(ui, i18n::t(lang, "settings.model"), &theme, |ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.settings.model).desired_width(190.0),
                );
                if resp.changed() {
                    self.ask_epoch = self.ask_epoch.wrapping_add(1);
                    self.touch_settings();
                }
                if resp.lost_focus() && self.settings.model.trim().is_empty() {
                    self.settings.model = self.settings.provider.default_model().to_string();
                    self.ask_epoch = self.ask_epoch.wrapping_add(1);
                    self.touch_settings();
                }
            });
            if !self.settings.provider.keyless() {
                widgets::card_divider(ui);
                widgets::row(ui, i18n::t(lang, "settings.api_key"), &theme, |ui| {
                    let hint = if !self.api_key.is_empty() {
                        "••••••••"
                    } else {
                        "sk-…"
                    };
                    let input_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.api_key_input)
                            .password(true)
                            .hint_text(widgets::hint(hint, &theme))
                            .desired_width(140.0),
                    );
                    let enter_submit =
                        input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let can_save = !self.api_key_input.trim().is_empty();
                    if (widgets::chip_button(
                        ui,
                        if is_id { "Simpan" } else { "Save" },
                        can_save,
                        &theme,
                    ) || enter_submit)
                        && can_save
                    {
                        let key = self.api_key_input.trim().to_string();
                        self.set_api_key(key);
                        self.api_key_input.clear();
                        self.refresh_lyrics_enrichment();
                    }
                    if !self.api_key.is_empty()
                        && widgets::chip_button(
                            ui,
                            if is_id { "Hapus" } else { "Clear" },
                            false,
                            &theme,
                        )
                    {
                        self.set_api_key(String::new());
                        self.api_key_input.clear();
                    }
                });
            }
        });

        widgets::section(
            ui,
            if is_id {
                "Integrasi Maskot & Agent Hooks (Noki)"
            } else {
                "Mascot & Agent Hooks (Noki)"
            },
            &theme,
        );
        widgets::card_group(ui, |ui| {
            ui.label(style::text(
                if is_id {
                    "Sinkronkan Aktivitas AI Agent ke Maskot"
                } else {
                    "Sync AI Agent Activity with Mascot"
                },
                theme.ink,
            ));
            ui.label(style::cap(
                if is_id {
                    "Noki akan otomatis berekspresi saat Claude Code, Antigravity, atau skrip CLI bekerja, berpikir, selesai, atau error."
                } else {
                    "Noki automatically reacts when Claude Code, Antigravity, or CLI scripts work, think, finish, or error."
                },
                theme.faint,
            ));

            widgets::card_divider(ui);

            if self.hook_path_cached.is_none() && !self.hook_path_checking {
                if self
                    .bg_io
                    .tx
                    .send(crate::infrastructure::bg_io::BgIoCmd::CheckHookPath)
                    .is_ok()
                {
                    self.hook_path_checking = true;
                }
            }
            let mut in_path = self.hook_path_cached.unwrap_or(false);
            widgets::row_desc(
                ui,
                i18n::t(lang, "settings.hook_path"),
                i18n::t(lang, "settings.hook_path_desc"),
                &theme,
                |ui| {
                    let toggled = ui
                        .add_enabled_ui(!self.hook_path_busy && !self.hook_path_checking, |ui| {
                            widgets::toggle(ui, &mut in_path, &theme)
                        })
                        .inner;
                    if toggled {
                        if self
                            .bg_io
                            .tx
                            .send(crate::infrastructure::bg_io::BgIoCmd::SetHookPath(in_path))
                            .is_ok()
                        {
                            self.hook_path_busy = true;
                        }
                    }
                },
            );

            widgets::card_divider(ui);

            widgets::row_desc(
                ui,
                if is_id {
                    "Prompt Hook Claude Code"
                } else {
                    "Claude Code Hook Prompt"
                },
                if is_id {
                    "Prompt instruksi otomatis untuk dipaste ke Claude Code"
                } else {
                    "Ready-to-use prompt for Claude Code chat"
                },
                &theme,
                |ui| {
                    if widgets::chip_button(
                        ui,
                        if is_id {
                            "Salin Prompt"
                        } else {
                            "Copy Prompt"
                        },
                        false,
                        &theme,
                    ) {
                        ui.output_mut(|o| o.copied_text = PROMPT_CLAUDE_CODE_HOOKS.to_string());
                        self.banner = Some((
                            if is_id {
                                "Prompt hook Claude Code disalin ke clipboard!".into()
                            } else {
                                "Claude Code hook prompt copied!".into()
                            },
                            std::time::Instant::now(),
                        ));
                    }
                },
            );

            widgets::card_divider(ui);

            widgets::row_desc(
                ui,
                if is_id {
                    "Konfigurasi JSON Hooks"
                } else {
                    "Hooks JSON Configuration"
                },
                if is_id {
                    "Snippet JSON untuk settings.json Claude Code"
                } else {
                    "Raw JSON snippet for settings.json"
                },
                &theme,
                |ui| {
                    if widgets::chip_button(
                        ui,
                        if is_id {
                            "Salin JSON"
                        } else {
                            "Copy JSON"
                        },
                        false,
                        &theme,
                    ) {
                        ui.output_mut(|o| o.copied_text = JSON_CLAUDE_CODE_HOOKS.to_string());
                        self.banner = Some((
                            if is_id {
                                "Konfigurasi JSON hooks disalin ke clipboard!".into()
                            } else {
                                "Hooks JSON snippet copied!".into()
                            },
                            std::time::Instant::now(),
                        ));
                    }
                },
            );

            widgets::card_divider(ui);

            widgets::row_desc(
                ui,
                "Antigravity (hooks.json)",
                if is_id {
                    "Hubungkan agy IDE/CLI ke maskot & refresh agy-quota.json"
                } else {
                    "Connect agy IDE/CLI to mascot & refresh agy-quota.json"
                },
                &theme,
                |ui| {
                    if widgets::chip_button(
                        ui,
                        if is_id {
                            "Salin hooks.json"
                        } else {
                            "Copy hooks.json"
                        },
                        false,
                        &theme,
                    ) {
                        ui.output_mut(|o| o.copied_text = JSON_ANTIGRAVITY_HOOKS.to_string());
                        self.banner = Some((
                            if is_id {
                                "Konfigurasi hooks.json Antigravity disalin!".into()
                            } else {
                                "Antigravity hooks.json copied!".into()
                            },
                            std::time::Instant::now(),
                        ));
                    }
                },
            );

            widgets::card_divider(ui);

            widgets::row_desc(
                ui,
                if is_id {
                    "Panduan CLI Universal"
                } else {
                    "Universal CLI Guide"
                },
                if is_id {
                    "Perintah noktah-hook untuk skrip terminal / CI"
                } else {
                    "noktah-hook commands for terminal scripts"
                },
                &theme,
                |ui| {
                    if widgets::chip_button(
                        ui,
                        if is_id {
                            "Salin Panduan"
                        } else {
                            "Copy Guide"
                        },
                        false,
                        &theme,
                    ) {
                        ui.output_mut(|o| o.copied_text = GUIDE_CLI_HOOKS.to_string());
                        self.banner = Some((
                            if is_id {
                                "Panduan CLI universal disalin ke clipboard!".into()
                            } else {
                                "Universal CLI guide copied!".into()
                            },
                            std::time::Instant::now(),
                        ));
                    }
                },
            );

            widgets::card_divider(ui);

            ui.vertical(|ui| {
                ui.label(style::cap(
                    if is_id {
                        "Langkah Cepat Menghubungkan Noki:"
                    } else {
                        "Quick Setup Steps:"
                    },
                    theme.ink,
                ));
                ui.label(style::cap(
                    if is_id {
                        "1. Pastikan biner `noktah-hook.exe` ada di PATH sistem."
                    } else {
                        "1. Ensure `noktah-hook.exe` is added to system PATH."
                    },
                    theme.faint,
                ));
                ui.label(style::cap(
                    if is_id {
                        "2. Claude Code: Salin Prompt lalu tempel ke chat Claude untuk instalasi hook otomatis."
                    } else {
                        "2. Claude Code: Copy Prompt and paste into Claude chat for automated hook setup."
                    },
                    theme.faint,
                ));
                ui.label(style::cap(
                    if is_id {
                        "3. CLI / Terminal: Panggil `noktah-hook working \"tugas\"` dan `noktah-hook done`."
                    } else {
                        "3. CLI / Terminal: Call `noktah-hook working \"task\"` and `noktah-hook done`."
                    },
                    theme.faint,
                ));
            });
        });
    }

    /// Tab 7: About — version, credits
    pub(crate) fn draw_about_tab(&mut self, ui: &mut egui::Ui, lang: noktah_core::settings::Lang, theme: Theme) {
        widgets::section(ui, "Noktah", &theme);
        widgets::card_group(ui, |ui| {
            ui.label(
                egui::RichText::new(format!("Noktah v{}", env!("CARGO_PKG_VERSION")))
                    .size(style::T_TITLE)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            ui.label(style::text(i18n::t(lang, "settings.about_tagline"), theme.dim));
            ui.add_space(8.0);
            ui.label(style::cap("© 2026 AffanShz. MIT License.", theme.faint));
        });

        widgets::section(ui, i18n::t(lang, "settings.updates"), &theme);
        widgets::card_group(ui, |ui| {
            use crate::infrastructure::updater::{UpdateStatus, UpdaterCmd};

            ui.horizontal(|ui| {
                let busy = matches!(
                    self.update_status,
                    UpdateStatus::Checking | UpdateStatus::Downloading { .. }
                );
                let btn_label = if matches!(self.update_status, UpdateStatus::Checking) {
                    i18n::t(lang, "settings.checking_update")
                } else {
                    i18n::t(lang, "settings.check_update")
                };
                if widgets::chip_button(ui, btn_label, busy, &theme) && !busy {
                    self.update_status = UpdateStatus::Checking;
                    let _ = self.updater.tx.send(UpdaterCmd::Check);
                }
            });

            ui.add_space(6.0);

            let mut pending_cmd: Option<UpdaterCmd> = None;
            let mut apply_staged: Option<(std::path::PathBuf, Option<std::path::PathBuf>)> = None;

            match &self.update_status {
                UpdateStatus::Idle => {
                    ui.label(style::cap(i18n::t(lang, "settings.update_idle"), theme.dim));
                }
                UpdateStatus::Checking => {
                    ui.label(style::cap(
                        i18n::t(lang, "settings.update_checking_hint"),
                        theme.accent,
                    ));
                }
                UpdateStatus::LatestVersion(ver) => {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} ({ver})",
                            i18n::t(lang, "settings.update_latest")
                        ))
                        .size(style::T_CAPTION)
                        .color(Color32::from_rgb(34, 197, 94)),
                    );
                }
                UpdateStatus::UpdateAvailable { version, name, body, url, zip_url } => {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {name} ({version})",
                            i18n::t(lang, "settings.update_available")
                        ))
                        .size(style::T_BODY)
                        .strong()
                        .color(theme.accent),
                    );

                    if !body.trim().is_empty() {
                        ui.add_space(4.0);
                        let snippet: String = body.lines().take(6).collect::<Vec<_>>().join("\n");
                        ui.label(style::cap(snippet, theme.dim));
                    }

                    ui.add_space(6.0);
                    let url_clone = url.clone();
                    let ver_clone = version.clone();
                    let zip_clone = zip_url.clone();
                    ui.horizontal_wrapped(|ui| {
                        if let Some(z_url) = zip_clone {
                            if crate::infrastructure::updater::is_valid_release_zip_url(&z_url)
                                && widgets::chip_button(
                                    ui,
                                    i18n::t(lang, "settings.self_update"),
                                    true,
                                    &theme,
                                )
                            {
                                pending_cmd = Some(UpdaterCmd::DownloadAndStage {
                                    version: ver_clone,
                                    zip_url: z_url,
                                });
                            }
                        }
                        if crate::infrastructure::updater::is_valid_release_url(&url_clone)
                            && widgets::chip_button(
                                ui,
                                i18n::t(lang, "settings.update_open_github"),
                                false,
                                &theme,
                            )
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&url_clone));
                        }
                    });
                }
                UpdateStatus::Downloading { version } => {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} ({version})",
                            i18n::t(lang, "settings.downloading_update")
                        ))
                        .size(style::T_CAPTION)
                        .color(theme.accent),
                    );
                }
                UpdateStatus::ReadyToRestart {
                    version,
                    staged_exe,
                    staged_hook,
                } => {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {version} {}",
                            i18n::t(lang, "settings.update_ready_prefix"),
                            i18n::t(lang, "settings.update_ready_suffix")
                        ))
                        .size(style::T_CAPTION)
                        .color(Color32::from_rgb(34, 197, 94)),
                    );
                    ui.add_space(6.0);
                    if widgets::chip_button(ui, i18n::t(lang, "settings.restart_to_apply"), true, &theme) {
                        apply_staged = Some((staged_exe.clone(), staged_hook.clone()));
                    }
                }
                UpdateStatus::Error(err) => {
                    let detail = format_update_error(lang, err);
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {detail}",
                            i18n::t(lang, "settings.update_failed")
                        ))
                        .size(style::T_CAPTION)
                        .color(Color32::from_rgb(239, 68, 68)),
                    );
                    if matches!(
                        err,
                        crate::infrastructure::updater::UpdateError::Sha256Missing { .. }
                            | crate::infrastructure::updater::UpdateError::Sha256Mismatch { .. }
                    ) {
                        ui.add_space(6.0);
                        let releases_url = crate::infrastructure::updater::RELEASES_PAGE_URL;
                        if crate::infrastructure::updater::is_valid_release_url(releases_url)
                            && widgets::chip_button(
                                ui,
                                i18n::t(lang, "settings.update_open_github"),
                                false,
                                &theme,
                            )
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(releases_url));
                        }
                    }
                }
            }

            if let Some(cmd) = pending_cmd {
                if let UpdaterCmd::DownloadAndStage { ref version, .. } = cmd {
                    self.update_status = UpdateStatus::Downloading {
                        version: version.clone(),
                    };
                }
                let _ = self.updater.tx.send(cmd);
            }

            if let Some((exe, hook)) = apply_staged {
                self.begin_shutdown(Some((exe, hook)));
            }
        });

        widgets::section(ui, i18n::t(lang, "settings.data"), &theme);
        widgets::card_group(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if widgets::chip_button(ui, i18n::t(lang, "settings.export"), false, &theme) {
                    if let Ok(raw) = serde_json::to_string_pretty(&self.settings) {
                        let _ = self.bg_io.tx.send(crate::infrastructure::bg_io::BgIoCmd::SaveJson {
                            name: "settings-export.json",
                            raw,
                        });
                    }
                    self.banner = Some((
                        i18n::t(lang, "settings.exported").to_string(),
                        std::time::Instant::now(),
                    ));
                }
                if widgets::chip_button(ui, i18n::t(lang, "settings.import"), false, &theme) {
                    let path = crate::infrastructure::store::data_dir().join("settings-export.json");
                    let _ = self
                        .bg_io
                        .tx
                        .send(crate::infrastructure::bg_io::BgIoCmd::ImportSettings {
                            path,
                            epoch: self.settings_epoch,
                        });
                }
                let confirming = self
                    .confirm_reset_at
                    .map(|t| t.elapsed() < std::time::Duration::from_secs(5))
                    .unwrap_or(false);
                if !confirming {
                    self.confirm_reset_at = None;
                }
                let reset_label = if confirming {
                    i18n::t(lang, "settings.reset_confirm")
                } else {
                    i18n::t(lang, "settings.reset")
                };
                if widgets::chip_button(ui, reset_label, confirming, &theme) {
                    if !confirming {
                        self.confirm_reset_at = Some(std::time::Instant::now());
                    } else {
                        self.settings_epoch = self.settings_epoch.wrapping_add(1);
                        self.ask_epoch = self.ask_epoch.wrapping_add(1);
                        let _ = self.bg_io.tx.send(crate::infrastructure::bg_io::BgIoCmd::WipeData);
                        self.glass_gen = self.glass_gen.wrapping_add(1);
                        let _ = self
                            .blur_worker
                            .tx
                            .send(crate::infrastructure::blur::BlurCmd::ClearCache);
                        self.settings = noktah_core::Settings::default();
                        self.todos.clear();
                        self.scratchpad = noktah_core::model::Scratchpad::default();
                        self.notes_save_at = None;
                        self.chat.clear();
                        self.ai_busy = false;
                        self.ask_epoch = self.ask_epoch.wrapping_add(1);
                        self.pomodoro = noktah_core::model::PomodoroState::default();
                        self.api_key.clear();
                        self.api_key_input.clear();
                        self.lyrics.clear();
                        self.lyrics_for.clear();
                        self.lyrics_status = crate::app::LyricsStatus::Idle;
                        self.lyrics_provider.clear();
                        self.lyrics_synced = false;
                        self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
                        self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
                        self.custom_tiles.clear();
                        self.system_tiles_mode = false;
                        self.file_shelf.clear();
                        self.calendar_events.clear();
                        self.calendar_error = None;
                        self.calendar_path.clear();
                        self.calendar_debounce_at = None;
                        self.custom_accent_input.clear();
                        self.glass_tex = None;
                        self.glass_has_capture = false;
                        self.glass_in_flight = false;
                        self.confirm_reset_at = None;
                        let _ = crate::infrastructure::os::set_autostart(
                            self.settings.start_with_windows,
                        );
                        crate::infrastructure::os::set_always_on_top(self.settings.always_on_top);
                        self.reduce_motion = !crate::infrastructure::os::animations_enabled()
                            && !self.settings.force_animation;
                        self.touch_settings();
                        self.banner = Some((
                            i18n::t(self.settings.language, "settings.reset_done").into(),
                            std::time::Instant::now(),
                        ));
                    }
                }
            });
        });

        widgets::section(ui, i18n::t(lang, "settings.diagnostics"), &theme);
        widgets::card_group(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if widgets::chip_button(ui, i18n::t(lang, "settings.open_data_dir"), false, &theme)
                {
                    let _ = self
                        .bg_io
                        .tx
                        .send(crate::infrastructure::bg_io::BgIoCmd::OpenDataDir);
                }

                let toggle_label = if self.show_diag_logs {
                    i18n::t(lang, "settings.hide_logs")
                } else {
                    i18n::t(lang, "settings.view_logs")
                };
                if widgets::chip_button(ui, toggle_label, self.show_diag_logs, &theme) {
                    self.show_diag_logs = !self.show_diag_logs;
                    if self.show_diag_logs {
                        let _ = self
                            .bg_io
                            .tx
                            .send(crate::infrastructure::bg_io::BgIoCmd::ReadDiagLogs {
                                max_lines: 200,
                                copy_to_clipboard: false,
                            });
                    }
                }

                if self.show_diag_logs
                    && widgets::chip_button(ui, i18n::t(lang, "common.refresh"), false, &theme)
                {
                    let _ = self
                        .bg_io
                        .tx
                        .send(crate::infrastructure::bg_io::BgIoCmd::ReadDiagLogs {
                            max_lines: 200,
                            copy_to_clipboard: false,
                        });
                }

                if widgets::chip_button(ui, i18n::t(lang, "settings.copy_logs"), false, &theme) {
                    if self.diag_logs_cache.is_empty() {
                        let _ = self
                            .bg_io
                            .tx
                            .send(crate::infrastructure::bg_io::BgIoCmd::ReadDiagLogs {
                                max_lines: 200,
                                copy_to_clipboard: true,
                            });
                    } else {
                        let logs = self.diag_logs_cache.clone();
                        ui.output_mut(|o| o.copied_text = logs);
                        self.banner = Some((
                            i18n::t(lang, "settings.logs_copied").into(),
                            std::time::Instant::now(),
                        ));
                    }
                }

                if widgets::chip_button(ui, i18n::t(lang, "settings.clear_logs"), false, &theme) {
                    let _ = self
                        .bg_io
                        .tx
                        .send(crate::infrastructure::bg_io::BgIoCmd::ClearDiagLogs);
                }
            });

            if self.show_diag_logs {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("diag_logs_scroll")
                    .max_height(150.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let text = if self.diag_logs_cache.trim().is_empty() {
                            i18n::t(lang, "settings.logs_empty")
                        } else {
                            self.diag_logs_cache.as_str()
                        };
                        ui.label(
                            egui::RichText::new(text)
                                .font(egui::FontId::monospace(10.5))
                                .color(theme.dim),
                        );
                    });
            }
        });
    }
}

/// Memformat galat terstruktur updater sesuai bahasa antarmuka.
pub(crate) fn format_update_error(
    lang: noktah_core::settings::Lang,
    err: &crate::infrastructure::updater::UpdateError,
) -> String {
    use crate::infrastructure::updater::UpdateError;
    match err {
        UpdateError::GitHubUnreachable(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.github_unreachable"))
        }
        UpdateError::HttpStatus { status } => {
            format!("{} {status}", i18n::t(lang, "settings.update_err.http_status"))
        }
        UpdateError::InvalidReleaseJson(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.invalid_json"))
        }
        UpdateError::UntrustedDownloadUrl => {
            i18n::t(lang, "settings.update_err.untrusted_url").to_string()
        }
        UpdateError::AssetMissing(file) => {
            format!("{}: {file}", i18n::t(lang, "settings.update_err.asset_missing"))
        }
        UpdateError::StagingDirFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.staging_dir"))
        }
        UpdateError::DownloadFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.download"))
        }
        UpdateError::ArchiveReadFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.archive_read"))
        }
        UpdateError::ArchiveTooLarge { max_mb } => {
            format!("{} ({max_mb} MB)", i18n::t(lang, "settings.update_err.too_large"))
        }
        UpdateError::ArchiveWriteFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.archive_write"))
        }
        UpdateError::ExtractFailed { code } => match code {
            Some(c) => format!(
                "{} ({} {c}).",
                i18n::t(lang, "settings.update_err.extract_status"),
                i18n::t(lang, "settings.update_err.code")
            ),
            None => format!("{}.", i18n::t(lang, "settings.update_err.extract_status")),
        },
        UpdateError::ExtractSpawnFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.extract_spawn"))
        }
        UpdateError::InvalidBinary { file } => {
            format!("{}: {file}", i18n::t(lang, "settings.update_err.invalid_binary"))
        }
        UpdateError::BinaryReadFailed { file, detail } => {
            format!("{} ({file}): {detail}", i18n::t(lang, "settings.update_err.binary_read"))
        }
        UpdateError::Sha256Missing { file } => {
            let releases_url = crate::infrastructure::updater::RELEASES_PAGE_URL;
            match lang {
                noktah_core::settings::Lang::Id => format!(
                    "Verifikasi SHA-256 tidak dapat dilanjutkan ({file} tidak tersedia). Unduh rilis resmi secara manual dari {releases_url}"
                ),
                noktah_core::settings::Lang::En => format!(
                    "SHA-256 verification could not be completed ({file} is missing). Download the official release manually from {releases_url}"
                ),
            }
        }
        UpdateError::Sha256Mismatch { file } => {
            let releases_url = crate::infrastructure::updater::RELEASES_PAGE_URL;
            match lang {
                noktah_core::settings::Lang::Id => format!(
                    "{}: {file}. Unduh rilis resmi secara manual dari {releases_url}",
                    i18n::t(lang, "settings.update_err.sha256_mismatch")
                ),
                noktah_core::settings::Lang::En => format!(
                    "{}: {file}. Download the official release manually from {releases_url}",
                    i18n::t(lang, "settings.update_err.sha256_mismatch")
                ),
            }
        }
        UpdateError::InstallError(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.install"))
        }
        UpdateError::HookUpdateFailed(detail) => {
            format!("{}: {detail}", i18n::t(lang, "settings.update_err.hook_update"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::updater::UpdateError;
    use noktah_core::Lang;

    #[test]
    fn update_error_terlokalisasi_penuh_dalam_id_dan_en() {
        let cases = [
            UpdateError::GitHubUnreachable("dns timeout".into()),
            UpdateError::HttpStatus { status: 503 },
            UpdateError::InvalidReleaseJson("unexpected eof".into()),
            UpdateError::UntrustedDownloadUrl,
            UpdateError::AssetMissing("noktah-win64.zip".into()),
            UpdateError::StagingDirFailed("access denied".into()),
            UpdateError::DownloadFailed("connection reset".into()),
            UpdateError::ArchiveReadFailed("io error".into()),
            UpdateError::ArchiveTooLarge { max_mb: 64 },
            UpdateError::ArchiveWriteFailed("disk full".into()),
            UpdateError::ExtractFailed { code: Some(2) },
            UpdateError::ExtractFailed { code: None },
            UpdateError::ExtractSpawnFailed("not found".into()),
            UpdateError::InvalidBinary {
                file: "noktah-native.exe".into(),
            },
            UpdateError::BinaryReadFailed {
                file: "noktah-native.exe".into(),
                detail: "permission denied".into(),
            },
            UpdateError::Sha256Missing {
                file: "BACA-DULU.txt".into(),
            },
            UpdateError::Sha256Mismatch {
                file: "noktah-native.exe".into(),
            },
            UpdateError::InstallError("script write error".into()),
            UpdateError::HookUpdateFailed("noktah-hook.exe".into()),
        ];

        for err in &cases {
            let id_msg = format_update_error(Lang::Id, err);
            let en_msg = format_update_error(Lang::En, err);
            assert!(!id_msg.trim().is_empty(), "ID msg empty for {err:?}");
            assert!(!en_msg.trim().is_empty(), "EN msg empty for {err:?}");
            assert_ne!(id_msg, en_msg, "ID and EN must differ for {err:?}");

            // EN must not leak Indonesian prose
            for id_word in [
                "Gagal",
                "Tidak dapat",
                "berkas",
                "Berkas",
                "pembaruan",
                "unduhan",
                "paket",
                "kode",
                "mengunduh",
            ] {
                assert!(
                    !en_msg.contains(id_word),
                    "EN msg '{en_msg}' leaked Indonesian '{id_word}' for {err:?}"
                );
            }

            // ID must not leak English prose (ignore language-neutral technical detail tokens)
            for en_phrase in [
                "Unable to",
                "Failed to",
                "Server returned",
                "Release asset missing",
                "Extracted binary",
                "SHA-256 verification failed",
                "Download URL",
            ] {
                assert!(
                    !id_msg.contains(en_phrase),
                    "ID msg '{id_msg}' leaked English '{en_phrase}' for {err:?}"
                );
            }
        }
    }
}

const PROMPT_CLAUDE_CODE_HOOKS: &str = r#"Pasang hook Noktah ke konfigurasi Claude Code agar maskot Noki dapat merespons aktivitas agent secara real-time.

Tambahkan hooks berikut ke konfigurasi Claude Code (settings.json):
{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe SessionStart"
          }
        ]
      }
    ],
    "UserPromptSubmit": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe UserPromptSubmit"
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PreToolUse"
          }
        ]
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PostToolUse"
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe Stop"
          }
        ]
      }
    ],
    "PermissionRequest": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PermissionRequest"
          }
        ]
      }
    ]
  }
}

Catatan: Pastikan `noktah-hook.exe` sudah tersedia di PATH lingkungan sistem Anda."#;

const JSON_CLAUDE_CODE_HOOKS: &str = r#"{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe SessionStart"
          }
        ]
      }
    ],
    "UserPromptSubmit": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe UserPromptSubmit"
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PreToolUse"
          }
        ]
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PostToolUse"
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe Stop"
          }
        ]
      }
    ],
    "PermissionRequest": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "noktah-hook.exe PermissionRequest"
          }
        ]
      }
    ]
  }
}"#;

const GUIDE_CLI_HOOKS: &str = r#"# Panduan Penggunaan noktah-hook (Universal CLI)

Pastikan aplikasi Noktah sedang berjalan.

1. Mengirim status saat mulai bekerja / menjalankan perintah:
   noktah-hook working "Menjalankan cargo test"
   noktah-hook -s working -m "Membangun proyek"

2. Mengirim status saat tugas selesai sukses:
   noktah-hook done "Semua tes lulus"
   noktah-hook -s done -m "Build sukses"

3. Mengirim status saat terjadi kesalahan / kegagalan:
   noktah-hook error "Kompilasi gagal pada modul X"
   noktah-hook -s error -m "Test failed"

4. Mengembalikan maskot ke status menganggur (idle):
   noktah-hook idle
   noktah-hook -s idle

5. Mengirim status persetujuan / konfirmasi:
   noktah-hook -s approval -m "Menunggu konfirmasi pengguna"

6. Mode stdin pipe (membaca output perintah lain):
   cargo check | noktah-hook -s working -m "Memeriksa kode"

7. Mengirim custom status tile:
   noktah-hook tile cpu "85%" "High load" --tone warning
   noktah-hook tile build "Passed" --tone success --progress 100 --pin-mini
   noktah-hook tile-remove cpu
   noktah-hook tile-clear
"#;

const JSON_ANTIGRAVITY_HOOKS: &str = r#"{
  "noktah-mascot": {
    "SessionStart": [
      { "type": "command", "command": "noktah-hook.exe SessionStart" }
    ],
    "PreInvocation": [
      { "type": "command", "command": "noktah-hook.exe PreInvocation" }
    ],
    "PostInvocation": [
      { "type": "command", "command": "noktah-hook.exe PostInvocation" }
    ],
    "PreToolUse": [
      {
        "matcher": "*",
        "hooks": [
          { "type": "command", "command": "noktah-hook.exe PreToolUse" }
        ]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "*",
        "hooks": [
          { "type": "command", "command": "noktah-hook.exe PostToolUse" }
        ]
      }
    ],
    "Stop": [
      { "type": "command", "command": "noktah-hook.exe Stop" }
    ]
  }
}"#;
