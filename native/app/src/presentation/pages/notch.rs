//! Kerangka notch: area isi dan dock navigasi.
//!
//! Dock mengikuti pola **grabber** seperti panel bawah macOS: saat menganggur
//! ia hanya tiga garis pendek di dasar panel, dan melebar menjadi deretan ikon
//! ketika kursor mendekat. Sebelumnya dock selalu terbuka — latar kapsulnya
//! menutupi baris terakhir isi halaman, dan chevron/setelan duduk di atas
//! konten alih-alih di ruangnya sendiri.
//!
//! Tombol tidak memakai latar saat aktif maupun hover; keadaan dibawa oleh
//! warna ikon saja.

use crate::app::{Noktah, NotchPage};
use crate::presentation::{icons::Icon, layout, style, widgets};
use eframe::egui::{self, Color32, Id, Rect, Rounding, Sense};

impl Noktah {
    /// Notch shell: konten memakai panel dasar, sedangkan menu dock memakai
    /// ekstensi shell yang dapat tumbuh di bawahnya.
    pub fn draw_notch_pages(&mut self, ui: &mut egui::Ui, base_rect: Rect, shell_rect: Rect) {
        let theme = self.theme;

        let active_pages = self.active_nav_pages();
        // Izin yang menunggu tetap tampil walau halaman Agent dimatikan di
        // Setelan: tanpa itu panel terkunci terbuka tanpa tombol Allow/Deny.
        let izin_menunggu =
            self.current_page == NotchPage::Agent && !self.pending_permissions.is_empty();
        if !izin_menunggu && !active_pages.contains(&self.current_page) {
            self.current_page = active_pages[0];
        }

        // Urutan tombol datang dari `self.active_nav_pages()` — disesuaikan
        // dengan pilihan pengguna di setelan, menjaga konsistensi antara dock dan chevron.
        let halaman: Vec<(NotchPage, Icon, &'static str)> = active_pages
            .into_iter()
            .map(|p| {
                let label = match p {
                    NotchPage::Home => self.tr("tab.home"),
                    NotchPage::Music => self.tr("tab.music"),
                    NotchPage::Pomodoro => self.tr("tab.focus"),
                    NotchPage::Tasks => self.tr("tab.tasks"),
                    NotchPage::System => self.tr("tab.system"),
                    NotchPage::Ask => self.tr("tab.ask"),
                    NotchPage::Agent => self.tr("tab.agent"),
                };
                (p, p.icon(), label)
            })
            .collect();

        // `dock_open` adalah spring 0..1 dari `frame.rs`.
        let dock_open = self.dock_open.pos.clamp(0.0, 1.0);

        // Ruang dock SELALU disediakan penuh, terlepas dari pegas.
        //
        // Dulu tinggi isi mengikuti `dock_h`, jadi saat dock menganggur isi
        // halaman memanjang 44 px lebih dalam daripada kapsul dock. Dua
        // akibatnya terlihat sekaligus: kapsul menimpa baris transport, dan
        // kursor yang berada di dasar panel membuka dock → isi menyempit →
        // tombol bergeser naik meninggalkan kursor → dock menutup → tombol
        // kembali ke bawah kursor → begitu terus tanpa henti.
        //
        // Dengan cadangan tetap, isi halaman tidak pernah bergerak karena
        // dock, jadi tidak ada umpan balik yang bisa berayun — dan kapsul
        // tidak mungkin menimpa isi karena keduanya tidak berbagi ruang.
        let content_rect = layout::content_rect(base_rect, 16.0, style::S2);

        self.track_page_change(ui.ctx(), &halaman);

        // Halaman aktif dan halaman yang keluar bergeser berdampingan.
        const PAGE_GAP: f32 = 32.0;
        let langkah = content_rect.width() + PAGE_GAP;
        let geser = if self.page_leaving.is_some() {
            self.page_slide.pos
        } else {
            0.0
        };
        // Selama bergeser, isi boleh lewat sampai tepi panel; 4 px disisakan
        // untuk lengkung sudut bawah.
        let clip = if self.page_leaving.is_some() {
            Rect::from_min_max(
                egui::pos2(base_rect.left() + 4.0, content_rect.top()),
                egui::pos2(base_rect.right() - 4.0, content_rect.bottom()),
            )
        } else {
            content_rect
        };
        let halaman_aktif = self.current_page;
        let halaman_keluar = self.page_leaving;
        // Tiap halaman selalu memakai nomor urut anak UI yang sama, digambar atau
        // tidak. Id otomatis egui ikut nomor itu; tanpa ini posisi gulir halaman
        // yang keluar kembali ke atas dan id chevron berubah saat animasi selesai.
        for page in NotchPage::ALL {
            let x = if page == halaman_aktif {
                geser
            } else {
                match halaman_keluar {
                    Some((p, arah)) if p == page => geser - arah,
                    _ => 1.0,
                }
            };
            if x.abs() >= 1.0 {
                ui.skip_ahead_auto_ids(1);
                continue;
            }
            let area = content_rect.translate(egui::vec2(x * langkah, 0.0));
            let mut page_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("page", page as u8))
                    .max_rect(area)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            page_ui.set_clip_rect(clip.intersect(ui.clip_rect()));
            if x != 0.0 {
                page_ui.multiply_opacity(1.0 - 0.7 * x.abs());
            }
            self.draw_page(page, &mut page_ui, area);
        }
        if let Some((_, arah)) = halaman_keluar {
            // Halaman yang keluar tidak boleh menerima klik. Didaftarkan paling
            // akhir sehingga menang atas isinya.
            let keluar = content_rect
                .translate(egui::vec2((geser - arah) * langkah, 0.0))
                .intersect(clip);
            if keluar.is_positive() {
                ui.interact(keluar, Id::new("page_keluar_blocker"), Sense::click_and_drag());
            }
            ui.ctx().request_repaint();
        }

        // ---- Dock ----
        // Hover/linger dimutasi di `frame.rs`, karena lifecycle harus melihat
        // geometri outer sebelum Area menu menerima event egui.
        let (mx, my) = self.hover.get();
        let cursor = egui::pos2(mx, my);
        let compact_band = layout::dock_band(base_rect);
        let menu_band = layout::dock_menu_band(base_rect, dock_open);

        // Strip penanda tiga garis hanya tampil saat dock menganggur.
        // Saat dock membuka, strip memudar halus digantikan oleh kapsul menu.
        let strip_alpha = (1.0 - dock_open * 2.5).clamp(0.0, 1.0);
        if strip_alpha > 0.01 {
            self.draw_dock_strip(ui, compact_band, compact_band.contains(cursor), strip_alpha);
        }

        // Tab hanya mulai menerima interaksi setelah menu cukup tinggi untuk
        // kelompok 30 px. Semua kontrol dock berada di ekstensi yang di-clip
        // oleh shell saat ini.
        if menu_band.height() < 28.0 {
            return;
        }

        let muted = dock_open < 0.6;
        let aktif_idx = halaman.iter().position(|(p, _, _)| *p == self.current_page);

        let dock_rect = Rect::from_min_max(
            egui::pos2(menu_band.left() + 10.0, menu_band.top()),
            egui::pos2(menu_band.right() - 10.0, menu_band.bottom()),
        )
        .intersect(shell_rect);

        // Kelompok ikon: satu tab 36 px, jumlahnya mengikuti SWITCHER.
        const TAB_W: f32 = layout::DOCK_TAB_W;
        let group_w = TAB_W * halaman.len() as f32;
        let group_rect = Rect::from_center_size(
            egui::pos2(dock_rect.center().x, dock_rect.center().y),
            egui::vec2(group_w, 30.0),
        );

        // Latar kapsul: baris tab ditambah padding kiri-kanan.
        let capsule = Rect::from_center_size(
            egui::pos2(dock_rect.center().x, dock_rect.center().y),
            egui::vec2(layout::dock_group_w(halaman.len()), 30.0),
        );
        ui.painter().rect_filled(
            capsule,
            Rounding::same(capsule.height() / 2.0),
            theme.surface.gamma_multiply(dock_open),
        );

        let left = group_rect.center().x - (TAB_W * halaman.len() as f32) / 2.0;

        // Penanda posisi: garis 2 px di bawah ikon aktif, meluncur ke tab tujuan
        // bersama geseran halaman.
        if aktif_idx.is_some() && dock_open > 0.5 {
            let bar = Rect::from_center_size(
                egui::pos2(
                    left + (self.nav_bar_pos.pos + 0.5) * TAB_W,
                    group_rect.bottom() - 3.0,
                ),
                egui::vec2(12.0, 2.0),
            );
            ui.painter().rect_filled(
                bar,
                Rounding::same(1.0),
                theme.accent.gamma_multiply(dock_open),
            );
        }

        for (idx, (page, icon, label)) in halaman.iter().enumerate() {
            let r = Rect::from_min_size(
                egui::pos2(left + idx as f32 * TAB_W, group_rect.top()),
                egui::vec2(TAB_W, group_rect.height()),
            );
            let resp = ui.interact(
                r,
                Id::new("dock_tab").with(idx),
                if muted {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            let hover = resp.hovered() && !muted;
            let aktif = Some(idx) == aktif_idx;

            // Tanpa latar. Hierarki warna: aktif = aksen, hover = ink,
            // sisanya dim. Semua dikalikan alpha supaya ikut memudar masuk.
            let warna = if aktif {
                theme.accent
            } else if hover {
                theme.ink
            } else {
                theme.dim
            };
            widgets::glyph(
                ui.painter(),
                *icon,
                Rect::from_center_size(r.center(), egui::vec2(16.0, 16.0)),
                warna.gamma_multiply(dock_open),
                1.7,
            );

            if hover && resp.hovered() && dock_open > 0.9 {
                let g =
                    ui.painter()
                        .layout_no_wrap((*label).to_string(), style::micro(), theme.ink);
                let tip_size = egui::vec2(g.size().x + style::S2 * 2.0, g.size().y + style::S1);
                let min_top = base_rect.bottom() - layout::DOCK_STRIP_H;
                let tip_bottom = group_rect.top() - style::S1;
                let tip_top = (tip_bottom - tip_size.y).max(min_top);
                let min_left = shell_rect.left() + style::S2;
                let max_left = (shell_rect.right() - style::S2 - tip_size.x).max(min_left);
                let tip_left = (r.center().x - tip_size.x * 0.5).clamp(min_left, max_left);
                let tip = Rect::from_min_size(egui::pos2(tip_left, tip_top), tip_size);
                ui.painter().rect_filled(
                    tip,
                    Rounding::same(style::R_SMALL),
                    Color32::from_rgba_unmultiplied(22, 23, 28, 245),
                );
                ui.painter().galley(
                    egui::pos2(
                        tip.center().x - g.size().x / 2.0,
                        tip.center().y - g.size().y / 2.0,
                    ),
                    g.clone(),
                    theme.ink,
                );
            }

            if resp.clicked() {
                self.current_page = *page;
            }
        }

        // Chevron kiri di tepi, setelan + chevron kanan di tepi kanan.
        const NAV: f32 = 30.0;
        let chev_left = Rect::from_center_size(
            egui::pos2(dock_rect.left() + NAV / 2.0, group_rect.center().y),
            egui::vec2(NAV, NAV),
        );
        let chev_right = Rect::from_center_size(
            egui::pos2(dock_rect.right() - NAV / 2.0, group_rect.center().y),
            egui::vec2(NAV, NAV),
        );
        let gear = Rect::from_center_size(
            egui::pos2(
                dock_rect.right() - NAV * 1.5 - style::S2,
                group_rect.center().y,
            ),
            egui::vec2(NAV, NAV),
        );

        // Setelan membuka jendela terpisah — bukan halaman dalam siklus,
        // jadi ia duduk di luar kelompok ikon.
        let gear_resp = ui.interact(
            gear,
            Id::new("dock_gear"),
            if muted {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        widgets::glyph(
            ui.painter(),
            Icon::Settings,
            Rect::from_center_size(gear.center(), egui::vec2(18.0, 18.0)),
            (if gear_resp.hovered() && !muted {
                theme.ink
            } else {
                theme.dim
            })
            .gamma_multiply(dock_open),
            1.7,
        );
        if gear_resp.clicked() {
            self.show_settings = true;
        }

        for (rect, prev, icon) in [
            (chev_left, true, Icon::ChevronLeft),
            (chev_right, false, Icon::ChevronRight),
        ] {
            let resp = ui.allocate_rect(
                rect,
                if muted {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            widgets::glyph(
                ui.painter(),
                icon,
                Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
                (if resp.hovered() && !muted {
                    theme.ink
                } else {
                    theme.dim
                })
                .gamma_multiply(dock_open),
                1.8,
            );
            if resp.clicked() {
                self.page_dir_hint = Some(if prev { -1.0 } else { 1.0 });
                self.current_page = if prev {
                    self.prev_nav_page()
                } else {
                    self.next_nav_page()
                };
            }
        }
    }

    fn draw_page(&mut self, page: NotchPage, ui: &mut egui::Ui, area: Rect) {
        match page {
            NotchPage::Music => self.draw_page_music(ui, area),
            NotchPage::Tasks => self.draw_page_todo(ui, area),
            NotchPage::Pomodoro => self.draw_page_pomodoro(ui, area),
            NotchPage::System => self.draw_page_system(ui, area),
            NotchPage::Home => self.draw_page_home(ui, area),
            NotchPage::Ask => self.draw_page_ai(ui, area),
            NotchPage::Agent => self.draw_page_agent(ui, area),
        }
    }

    /// +1 bila halaman tujuan ada di kanan halaman asal, -1 bila di kiri.
    fn arah_geser(&self, petunjuk: Option<f32>, asal: Option<usize>, tujuan: f32) -> f32 {
        petunjuk.unwrap_or(match asal {
            Some(i) if (i as f32) > tujuan => -1.0,
            _ => 1.0,
        })
    }

    /// Mulai geseran bila `current_page` berubah sejak frame terakhir.
    ///
    /// Dideteksi di satu tempat karena halaman bisa berganti dari banyak jalur:
    /// tab, chevron, Alt+1..7, kartu Beranda, dan izin agent. Arah mengikuti
    /// urutan ikon di navbar.
    fn track_page_change(
        &mut self,
        ctx: &egui::Context,
        halaman: &[(NotchPage, Icon, &'static str)],
    ) {
        let indeks = |p: NotchPage| halaman.iter().position(|(q, _, _)| *q == p);
        // Agent yang dimatikan di navbar tetap bisa tampil untuk izin; anggap ia di
        // ujung kanan, tempat ikonnya biasa berada.
        let tujuan = indeks(self.current_page).unwrap_or(halaman.len()) as f32;
        self.nav_bar_pos.target = tujuan;
        let petunjuk = self.page_dir_hint.take();

        let lama = self.page_shown.replace(self.current_page);
        // Halaman bawaan dipilih saat panel baru membuka: tampilkan langsung,
        // jangan bergeser di dalam panel yang masih melebar.
        let langsung = self.reduce_motion || self.open.pos < 0.6;
        match lama {
            // `lama` yang tidak ada di navbar baru saja dimatikan di Setelan:
            // jangan digambar lagi, langsung ganti.
            Some(lama) if lama != self.current_page && !langsung && indeks(lama).is_some() => {
                // Popup melayang di luar halaman, jadi tidak ikut bergeser.
                self.music_menu_open = false;
                self.music_pins_open = false;
                ctx.data_mut(|d| d.insert_temp(Id::new("focus_task_picker_open"), false));
                // Kolom teks di halaman yang keluar tidak boleh terus menerima
                // ketikan atau Enter.
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });

                // Lanjut dari posisi sekarang, bukan mulai ulang, supaya berganti
                // lagi di tengah geseran tidak membuat halaman melompat.
                let x = self.page_slide.pos;
                let (keluar, x_keluar, arah) = match self.page_leaving {
                    // Berbalik ke halaman yang sedang keluar.
                    Some((p, arah)) if p == self.current_page => (lama, x, -arah),
                    // `lama` belum sempat masuk: yang masih memenuhi panel adalah
                    // halaman sebelumnya, jadi dialah yang keluar. Tanpa ini klik
                    // beruntun menumpuk simpangan dan panel sempat kosong.
                    Some((p, arah)) if x.abs() > 0.5 => {
                        (p, x - arah, self.arah_geser(petunjuk, indeks(p), tujuan))
                    }
                    _ => (lama, x, self.arah_geser(petunjuk, indeks(lama), tujuan)),
                };
                self.page_slide.pos = x_keluar + arah;
                self.page_leaving = Some((keluar, arah));
            }
            Some(_) if !langsung && !self.page_slide.settled() => {}
            _ => {
                self.page_slide.snap();
                self.page_leaving = None;
                if langsung || lama.is_none() {
                    self.nav_bar_pos.snap();
                }
            }
        }
    }

    /// Strip penanda saat dock menganggur: tiga garis pendek di tengah dasar.
    fn draw_dock_strip(&self, ui: &mut egui::Ui, reveal: Rect, hover: bool, alpha: f32) {
        let theme = self.theme;
        let cy = reveal.center().y;
        let cx = reveal.center().x;

        // Warnanya naik saat kursor mendekat — isyarat bahwa ini bisa dibuka,
        // tanpa harus memunculkan kontrol lebih awal. Alpha memudarkannya saat menu membuka.
        let base_col = if hover { theme.ink } else { theme.faint };
        let warna = base_col.gamma_multiply(alpha);

        for i in 0..3 {
            let y = cy - 4.0 + i as f32 * 4.0;
            // Baris tengah paling panjang; tepinya menyempit 1,5 px.
            let w = 13.0 - (i as f32 - 1.0).abs() * 1.5;
            ui.painter().line_segment(
                [egui::pos2(cx - w / 2.0, y), egui::pos2(cx + w / 2.0, y)],
                egui::Stroke::new(1.5, warna),
            );
        }
    }
}
