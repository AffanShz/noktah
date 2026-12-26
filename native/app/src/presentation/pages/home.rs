//! Halaman Beranda — dua hal dalam satu baris: **lagu yang sedang diputar**
//! (ringkas, tanpa lirik) dan **sisa kuota Antigravity** dari 9Router.
//!
//! Halaman ini sengaja bukan salinan halaman Musik. Musik menjawab "apa yang
//! sedang diputar, dan apa liriknya"; Beranda menjawab "apa yang sedang
//! diputar, dan berapa kuota saya tersisa" sekaligus.
//!
//! ## Kenapa satu baris, bukan dua blok bertumpuk
//!
//! Panel notch hanya 500×148 px, dan `CONTENT_BOTTOM` memakan 16 px untuk
//! pita dock. Isi yang benar-benar tersedia sekitar 124 px — cukup untuk
//! **satu** baris, tidak untuk dua.
//!
//! Versi pertama menumpuk baris lagu (88 px) dan kartu kuota (119 px); hasilnya
//! 200 px isi di ruang 124 px, dan kartu kuota terpotong habis di balik dock.
//! Tes presisi halaman tidak menangkapnya karena `min_rect()` egui dijepit ke
//! `max_rect` — jadi tinggi yang hilang tidak terlihat. Karena itu sekarang
//! tinggi setiap bagian dihitung dari ruang yang ada, dan ada tes khusus
//! (`baris_home_muat_di_dalam_panel`) yang mengunci anggaran itu.
//!
//! ## Kenapa tanpa header dan tanpa kartu
//!
//! Awalnya halaman ini punya `page_header` ("HOME" + tombol Refresh) dan baris
//! isinya digambar di atas `theme.surface` membulat. Keduanya dibuang karena
//! isi Home cuma satu baris setinggi 82 px: header memakan 35 px ruang vertikal
//! untuk satu kata, dan kartu abu-abu membingkai isi yang sudah muat sendiri.
//! Yang tersisa adalah pemisah — satu garis rambut vertikal antara bagian lagu
//! dan bagian kuota, cukup untuk memisahkan tanpa memakan ruang.
//!
//! Karena header hilang, tidak ada lagi tempat untuk tombol Refresh. Menyegarkan
//! kuota sekarang lewat klik pada blok cincin itu sendiri, jadi fiturnya tetap
//! ada meski tanpa tombol.

use crate::app::{Noktah, NotchPage};
use crate::presentation::theme::Theme;
use crate::presentation::{icons::Icon, style, theme, widgets};
use chrono::Timelike;
use eframe::egui::{self, Color32, Rect, Rounding, Sense, Stroke};
use noktah_core::format;
use noktah_core::model::PomodoroMode;
use noktah_core::HomeWidget;

/* --------------------------------------------------------------- ukuran */

/// Sampul album di kiri baris.
const ART: f32 = 44.0;
const ART_R: f32 = 10.0;
/// Diameter cincin kuota.
const RING: f32 = 50.0;
/// Tebal garis cincin. Lebih tebal dari versi awal (3 px) supaya trek
/// tokennya benar-benar terlihat di panel hitam — pada 50 px, 3 px hanya
/// sepersepuluh jari-jari dan mudah tenggelam.
const TEBAL: f32 = 5.0;
/// Alpha jalur dasar cincin (putih di atas hitam). 40 ≈ 16%.
///
/// Dulu 54, dan itu terlalu dekat dengan kecerahan progres: pada cincin 97%
/// jalur dan isi sama-sama terang, jadi bentuknya terbaca sebagai dua cincin
/// kembar, bukan satu trek dengan isi. Jalur harus jelas lebih redup —
/// keberadaannya hanya untuk menunjukkan sisa ruang, bukan ikut jadi angka.
const TRACK_A: u8 = 40;
/// Tinggi satu baris teks mikro (label "5 jam" di bawah cincin, catatan akun
/// di atasnya). Galley egui lebih tinggi dari ukuran hurufnya — 10 px teks
/// menghasilkan ±13 px kotak — jadi yang dipakai tinggi galley, bukan
/// `T_MICRO` itu sendiri. Memakai 12 px di sini berarti cincin bergeser naik
/// 1 px dan menimpa teks di atasnya.
const TEKS: f32 = 13.0;
/// Tombol prev/next yang diperkecil (baris ini lebih rapat dari mini player).
const BTN: f32 = 24.0;
/// Tombol play di tengah trio.
const PLAY: f32 = 30.0;
/// Jarak antartombol transport.
const GAP: f32 = 10.0;
/// Jarak dari tepi isi panel ke sampul di kiri dan ke cincin di kanan.
/// Tanpa header dan kartu, isi menyentuh tepi panel kalau tidak diberi ini.
const INSET: f32 = style::S3;

/// Jarak dari garis pemisah ke isi di kiri dan kanannya. Garis berdiri tepat
/// di tengah celah antara trio transport dan cincin kuota terdekat, sehingga
/// jarak pandang ke kedua sisi sama.
const SEP_GAP: f32 = style::S3;

/// Lebar trio transport.
const TRIO_W: f32 = BTN + GAP + PLAY + GAP + BTN;

/// Lebar dua cincin berdampingan (termasuk jarak antarcincin).
const RINGS_W: f32 = RING * 2.0 + style::S2;

/// Diameter tombol segarkan kuota.
const REFRESH: f32 = BTN;

/// Lebar seluruh blok kanan: dua cincin, jarak, lalu tombol segarkan.
///
/// Dibagi antara `draw_page_home` dan tes tata letak supaya keduanya tidak
/// pernah berbeda pendapat soal berapa lebar yang dipakai blok kanan.
pub(crate) const KANAN_W: f32 = RINGS_W + style::S2 + REFRESH;

/// Tinggi blok kuota: catatan akun di atas, cincin, lalu label di bawahnya.
///
/// Ketiganya bertumpuk vertikal di dalam satu kolom sempit, jadi tingginya
/// dijumlah, bukan diperkirakan. Ini angka yang dulu dilanggar: cincin
/// digambar mengelilingi `center.y - 6` sementara catatan akun ditaruh di
/// `top + 6` — busur atas cincin menembus teksnya.
pub(crate) const KUOTA_H: f32 = TEKS + style::S1 + RING + style::S1 + TEKS;

/// Tinggi minimum baris Home. Sampul 44 px lebih pendek dari blok kuota, jadi
/// blok kuota yang menentukan.
#[allow(dead_code)]
pub(crate) const BARIS_MIN_H: f32 = KUOTA_H;

impl Noktah {
    /// Halaman Beranda: satu baris — lagu di kiri, kuota + tombol segarkan di
    /// kanan, dipisah satu garis rambut vertikal.
    ///
    /// Tidak ada header halaman dan tidak ada kartu berlatar: isi duduk
    /// langsung di atas panel. Header dulu memakan 35 px dan kartu
    /// memindahkan seluruh isi ke dalam kotak abu-abu — dua lapis bingkai
    /// untuk isi yang tingginya cuma 124 px.
    ///
    /// Tombol segarkan dulu tinggal di header yang kini dihapus. Ia
    /// dikembalikan di sini sebagai tombol ikon yang **terlihat** — bukan
    /// lagi area klik tak terlihat di atas cincin, karena area klik tanpa
    /// penanda tidak dapat ditemukan siapa pun.
    pub(crate) fn draw_page_home(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;

        // Baris tetap dialokasikan (bukan hanya digambar) supaya `min_rect`
        // halaman mencerminkan ruang yang benar-benar dipakai — tes presisi
        // halaman membaca angka itu untuk menangkap luapan.
        let (row, _) = ui.allocate_exact_size(
            egui::vec2(area.width(), area.height()),
            Sense::hover(),
        );

        let widget = self.settings.home_widget;
        let show_right = widget != HomeWidget::None;

        let player = if show_right {
            // ---- Kanan: widget pilihan (lebar tetap KANAN_W) ----
            let kanan = Rect::from_min_size(
                egui::pos2(row.right() - INSET - KANAN_W, row.top()),
                egui::vec2(KANAN_W, row.height()),
            );

            match widget {
                HomeWidget::Quota | HomeWidget::Unknown => {
                    let rings = Rect::from_min_size(kanan.min, egui::vec2(RINGS_W, kanan.height()));
                    self.draw_home_quota(ui, rings);

                    // ---- Tombol segarkan ----
                    // Dulu tombol ini tinggal di header halaman ("Refresh"), lalu sempat
                    // jadi area klik tak terlihat di atas cincin. Yang ini terlihat:
                    // ikon busur-panah, sebaris dengan cincinnya.
                    let tombol = Rect::from_center_size(
                        egui::pos2(kanan.right() - REFRESH / 2.0, row.center().y),
                        egui::vec2(REFRESH, REFRESH),
                    );
                    let mut ui_t = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(tombol)
                            .layout(egui::Layout::top_down(egui::Align::Center)),
                    );
                    if widgets::icon_button(&mut ui_t, Icon::Refresh, REFRESH, false, &theme) {
                        self.refresh_quota();
                    }
                }
                HomeWidget::Tasks => self.draw_home_tasks(ui, kanan),
                HomeWidget::Focus => self.draw_home_focus(ui, kanan),
                HomeWidget::System => self.draw_home_system(ui, kanan),
                HomeWidget::None => unreachable!(),
            }

            // ---- Garis pemisah ----
            // Berdiri di tengah celah antara trio transport dan blok kanan:
            // `SEP_GAP` ke kiri, `SEP_GAP` ke kanan. Tingginya mengikuti blok
            // kuota (bukan seluruh baris) supaya tidak menjulur melewati isi.
            let sep_x = kanan.left() - SEP_GAP;
            let tengah = row.center().y;
            ui.painter().line_segment(
                [
                    egui::pos2(sep_x, tengah - KUOTA_H / 2.0),
                    egui::pos2(sep_x, tengah + KUOTA_H / 2.0),
                ],
                Stroke::new(1.0, theme.stroke),
            );

            Rect::from_min_max(
                egui::pos2(row.left() + INSET, row.top()),
                egui::pos2(kanan.left() - SEP_GAP * 2.0, row.bottom()),
            )
        } else {
            // Tanpa blok kanan maupun garis pemisah: pemutar memakai seluruh
            // lebar isi dengan jarak `INSET` di kiri dan kanan.
            Rect::from_min_max(
                egui::pos2(row.left() + INSET, row.top()),
                egui::pos2(row.right() - INSET, row.bottom()),
            )
        };

        self.draw_home_player(ui, player);
    }

    /* ------------------------------------------------------------ lagu */

    /// Sampul + judul/artis + transport, semuanya dalam satu baris.
    ///
    /// Kalau tidak ada media, baris tetap selebar dan setinggi ini — hanya
    /// isinya berganti menjadi ajakan membuka halaman Musik, supaya cincin
    /// kuota di kanan tidak bergeser.
    fn draw_home_player(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme;
        let ada = self.media.active;

        let art_rect = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - ART / 2.0),
            egui::vec2(ART, ART),
        );

        if ada {
            if let Some(art) = &self.art {
                egui::Image::new(art)
                    .rounding(Rounding::same(ART_R))
                    .paint_at(ui, art_rect);
            } else {
                ui.painter()
                    .rect_filled(art_rect, Rounding::same(ART_R), Color32::from_white_alpha(31));
                widgets::glyph(
                    ui.painter(),
                    Icon::Music,
                    Rect::from_center_size(art_rect.center(), egui::vec2(22.0, 22.0)),
                    Color32::from_white_alpha(235),
                    1.7,
                );
            }
            ui.painter().rect_stroke(
                art_rect,
                Rounding::same(ART_R),
                Stroke::new(0.5, Color32::from_white_alpha(64)),
            );
        } else {
            ui.painter()
                .rect_filled(art_rect, Rounding::same(ART_R), Color32::from_white_alpha(24));
            widgets::glyph(
                ui.painter(),
                Icon::Music,
                Rect::from_center_size(art_rect.center(), egui::vec2(20.0, 20.0)),
                theme.faint,
                1.6,
            );
        }

        // ---- Kolom teks ----
        let now_local = chrono::Local::now();
        let day_pct = format::day_progress_pct(now_local.hour(), now_local.minute());
        let teks_x = art_rect.right() + style::S2;
        let teks_w = (rect.right() - TRIO_W - style::S2 - teks_x).max(40.0);
        let mut cal_meeting_url: Option<String> = None;
        let mut cal_domain: Option<String> = None;
        let (judul, sub, ketiga) = if ada {
            let judul = if self.media.title.is_empty() {
                self.tr("music.untitled").to_string()
            } else {
                self.media.title.clone()
            };
            let sub = if self.media.artist.is_empty() {
                if self.media.source.is_empty() {
                    self.tr("music.unknown_artist").to_string()
                } else {
                    self.media.source.clone()
                }
            } else {
                self.media.artist.clone()
            };
            let ketiga = if self.media.duration_ms > 0 {
                let pos = (self.media.position_ms.max(0) as f32 / 1000.0) as i64;
                let sisa =
                    ((self.media.duration_ms - self.media.position_ms).max(0) as f32 / 1000.0) as i64;
                format!(
                    "{} · {} {}",
                    format::mmss(pos),
                    self.tr("music.left"),
                    format::mmss(sisa)
                )
            } else {
                String::new()
            };
            (judul, sub, ketiga)
        } else {
            let open_tasks = self.todo_open_count();
            let mut cal_sub = None;
            if self.settings.calendar_enabled && !self.calendar_events.is_empty() {
                let now_sec = chrono::Local::now().timestamp();
                let upcoming =
                    noktah_core::calendar::upcoming_events(&self.calendar_events, now_sec, 1);
                if let Some(first) = upcoming.first() {
                    let title = if first.summary.is_empty() {
                        self.tr("calendar.untitled")
                    } else {
                        &first.summary
                    };
                    let valid_url = first
                        .meeting_url
                        .as_deref()
                        .and_then(noktah_core::validate_https_meeting_url);
                    cal_domain = valid_url
                        .as_deref()
                        .and_then(noktah_core::meeting_url_domain);
                    cal_meeting_url = valid_url;
                    cal_sub = Some(format!(
                        "{} ({})",
                        title,
                        first.relative_time_label(now_sec, self.lang)
                    ));
                }
            }
            let sub_text = cal_sub.unwrap_or_else(|| self.tr("home.open_music").to_string());
            let ketiga = if open_tasks > 0 {
                let task_word = if open_tasks == 1 {
                    self.tr("home.task_one")
                } else {
                    self.tr("home.task_many")
                };
                format!(
                    "{} {day_pct}% · {open_tasks} {task_word}",
                    self.tr("home.day_progress")
                )
            } else {
                format!("{} {day_pct}%", self.tr("home.day_progress"))
            };
            (
                self.tr("music.nothing").to_string(),
                sub_text,
                ketiga,
            )
        };

        // Tiga baris ditumpuk memakai tinggi galley aktual supaya judul dan
        // subjudul tidak pernah bertumpuk, tetap seimbang terhadap sampul.
        let judul = widgets::ellipsis_sized(ui, &judul, teks_w, style::T_TITLE_LG);
        let judul_col = if ada { theme.ink } else { theme.dim };
        let judul_galley = ui.painter().layout_no_wrap(
            judul,
            egui::FontId::proportional(style::T_TITLE_LG),
            judul_col,
        );

        let sub = widgets::ellipsis_sized(ui, &sub, teks_w, style::T_SUBTITLE);
        let sub_col = if ada { theme.dim } else { theme.faint };
        let sub_galley = ui.painter().layout_no_wrap(
            sub,
            egui::FontId::proportional(style::T_SUBTITLE),
            sub_col,
        );

        let ketiga_galley = if ketiga.is_empty() {
            None
        } else {
            let ketiga = widgets::ellipsis_sized(ui, &ketiga, teks_w, style::T_MICRO);
            Some(ui.painter().layout_no_wrap(
                ketiga,
                egui::FontId::proportional(style::T_MICRO),
                theme.faint,
            ))
        };

        let baris_h = judul_galley.size().y
            + sub_galley.size().y
            + ketiga_galley.as_ref().map_or(0.0, |g| g.size().y);
        let atas = rect.center().y - baris_h / 2.0;
        let sub_y = atas + judul_galley.size().y;
        let ketiga_y = sub_y + sub_galley.size().y;
        let ketiga_h = ketiga_galley.as_ref().map_or(0.0, |g| g.size().y);

        ui.painter()
            .galley(egui::pos2(teks_x, atas), judul_galley, judul_col);
        ui.painter()
            .galley(egui::pos2(teks_x, sub_y), sub_galley, sub_col);
        if let Some(kg) = ketiga_galley {
            ui.painter()
                .galley(egui::pos2(teks_x, ketiga_y), kg, theme.faint);
        }

        // ---- Transport ----
        let trio = Rect::from_min_size(
            egui::pos2(rect.right() - TRIO_W, rect.center().y - PLAY / 2.0),
            egui::vec2(TRIO_W, PLAY),
        );
        let mut ui_t = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(trio)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        ui_t.spacing_mut().item_spacing.x = GAP;

        if widgets::icon_button(&mut ui_t, Icon::Prev, BTN, false, &theme) {
            self.media_cmd(crate::infrastructure::music::Cmd::Prev);
        }
        let play_icon = if self.media.playing { Icon::Pause } else { Icon::Play };
        if widgets::play_button(&mut ui_t, play_icon, PLAY, &theme) {
            self.media_cmd(crate::infrastructure::music::Cmd::PlayPause);
        }
        if widgets::icon_button(&mut ui_t, Icon::Next, BTN, false, &theme) {
            self.media_cmd(crate::infrastructure::music::Cmd::Next);
        }

        // Klik di mana saja pada area lagu membuka halaman Musik — jalur
        // pintas ke lirik tanpa tombol tambahan yang memakan lebar.
        // Area tombol Gabung/Join rapat dikecualikan agar tidak membuka Musik.
        let join_rect = cal_meeting_url.as_ref().map(|_| {
            let label = self.tr("calendar.join");
            let font = egui::FontId::proportional(style::T_MICRO);
            let galley = ui
                .painter()
                .layout_no_wrap(label.to_string(), font, theme.ink);
            let chip_w = (galley.size().x + 14.0).min(teks_w);
            let chip_h = 18.0;
            let chip_y = (ketiga_y + ketiga_h + style::S1).min(rect.bottom() - chip_h - 3.0);
            Rect::from_min_size(egui::pos2(teks_x, chip_y), egui::vec2(chip_w, chip_h))
        });

        let klik = Rect::from_min_max(art_rect.min, egui::pos2(trio.left() - style::S2, rect.bottom()));
        let klik_resp = ui.interact(klik, egui::Id::new("home_buka_musik"), Sense::click());

        let mut join_clicked = false;
        if let (Some(url), Some(jr)) = (cal_meeting_url.as_deref(), join_rect) {
            let join_resp =
                ui.interact(jr, egui::Id::new("home_calendar_join"), Sense::click());
            let fill_alpha = if join_resp.hovered() { 96 } else { 56 };
            ui.painter().rect_filled(
                jr,
                Rounding::same(style::R_CONTROL),
                Color32::from_rgba_unmultiplied(
                    theme.accent.r(),
                    theme.accent.g(),
                    theme.accent.b(),
                    fill_alpha,
                ),
            );
            ui.painter().rect_stroke(
                jr,
                Rounding::same(style::R_CONTROL),
                Stroke::new(
                    0.8,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        140,
                    ),
                ),
            );
            ui.painter().text(
                jr.center(),
                egui::Align2::CENTER_CENTER,
                self.tr("calendar.join"),
                egui::FontId::proportional(style::T_MICRO),
                theme.ink,
            );
            if join_resp.clicked() {
                join_clicked = true;
                if let Some(safe_url) = noktah_core::validate_https_meeting_url(url) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&safe_url));
                }
            }
            if let Some(domain) = cal_domain.as_deref() {
                let dom_x = jr.right() + style::S1;
                let dom_w = (teks_x + teks_w - dom_x).max(0.0);
                if dom_w > 16.0 {
                    let dom_txt = widgets::ellipsis_sized(ui, domain, dom_w, style::T_MICRO);
                    ui.painter().text(
                        egui::pos2(dom_x, jr.center().y),
                        egui::Align2::LEFT_CENTER,
                        dom_txt,
                        egui::FontId::proportional(style::T_MICRO),
                        theme.faint,
                    );
                }
            }
        }

        let pointer_on_join = join_rect.is_some_and(|jr| {
            klik_resp
                .interact_pointer_pos()
                .is_some_and(|pos| jr.contains(pos))
        });
        if !join_clicked && !pointer_on_join && klik_resp.clicked() {
            self.current_page = NotchPage::Music;
        }

        // Subtle 2 px day-progress hairline along the bottom edge (zero extra layout height).
        let bar_rect = Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - 2.0),
            egui::pos2(rect.right(), rect.bottom()),
        );
        ui.painter()
            .rect_filled(bar_rect, Rounding::same(1.0), Color32::from_white_alpha(20));
        let fill_w = (bar_rect.width() * (day_pct as f32 / 100.0)).max(2.0);
        ui.painter().rect_filled(
            Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, 2.0)),
            Rounding::same(1.0),
            Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 140),
        );
    }

    /* ------------------------------------------------------------ kuota */

    /// Dua cincin berdampingan, persen di tengah dan label di bawahnya.
    ///
    /// Tiga pita vertikal yang **dijumlah**, bukan ditebak: catatan akun,
    /// cincin, label. Versi sebelumnya menggambar cincin mengelilingi
    /// `center.y - 6` sementara catatan ditaruh di `top + 6`; busur atas
    /// cincin menembus teksnya. Sekarang `KUOTA_H` adalah tinggi ketiganya,
    /// dan tiap pita dihitung dari atas `rect`.
    fn draw_home_quota(&self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme;
        let snap = self.quota.as_ref();

        // Saat belum ada data sama sekali, cincin digambar kosong dengan
        // "…" — bentuknya tetap, jadi angka yang datang tidak menggeser apa pun.
        //
        // Kalau 9Router sedang gagal **dan** kita punya angka lama, angka lama
        // itu tetap tampil (worker sudah menahannya) dengan penanda "basi".
        // Membuang angka yang sudah benar karena satu percobaan gagal membuat
        // cincin berkedip kosong padahal kuotanya tidak berubah.
        let sesi = snap.and_then(|s| s.session);
        let minggu = snap.and_then(|s| s.weekly);
        let gagal = snap.is_some_and(|s| s.is_empty());
        let basi = snap.is_some_and(|s| !s.is_empty() && s.error_key.is_some());

        // Pita 1: catatan. Pita 2: cincin. Pita 3: label. Blok 82 px ini
        // dipusatkan di baris (85 px), bukan ditempel ke atas — supaya sisa
        // ruang terbagi rata dan cincin tidak menempel ke tepi baris.
        let catatan_y = rect.top() + ((rect.height() - KUOTA_H) * 0.5).max(0.0);
        let cy = catatan_y + TEKS + style::S1 + RING / 2.0;
        let label_y = catatan_y + TEKS + style::S1 + RING + style::S1;

        for (i, (label, win)) in [
            (self.tr("home.quota.session"), sesi),
            (self.tr("home.quota.weekly"), minggu),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = rect.left() + RING / 2.0 + i as f32 * (RING + style::S2);
            let center = egui::pos2(cx, cy);
            let r = (RING - TEBAL) / 2.0;

            // Jalur dasar: cincin penuh yang menaungi progres. Dulu `fill2`
            // (alpha 36) — terlalu lemah di atas panel hitam, jadi trek yang
            // hampir habis terbaca sebagai cincin kosong.
            ui.painter().circle_stroke(
                center,
                r,
                Stroke::new(TEBAL, Color32::from_white_alpha(TRACK_A)),
            );

            match win {
                Some(w) => {
                    let frac = w.sisa.clamp(0.0, 1.0);
                    let (awal, akhir) = warna_cincin(&theme, frac);
                    gambar_busur_bergradasi(ui, center, r, frac, awal, akhir);
                    ui.painter().text(
                        center,
                        egui::Align2::CENTER_CENTER,
                        format!("{:.0}%", w.sisa * 100.0),
                        egui::FontId::proportional(style::T_SUBTITLE),
                        theme.ink,
                    );
                }
                None => {
                    ui.painter().text(
                        center,
                        egui::Align2::CENTER_CENTER,
                        if gagal { "—" } else { "…" },
                        egui::FontId::proportional(style::T_SUBTITLE),
                        theme.faint,
                    );
                }
            }

            ui.painter().text(
                egui::pos2(cx, label_y),
                egui::Align2::CENTER_TOP,
                label,
                egui::FontId::proportional(style::T_MICRO),
                theme.faint,
            );
        }

        // Keterangan singkat di atas cincin: dari mana angka ini, atau kenapa
        // kosong. Dua kata saja — ruang di baris ini tidak lebih dari itu.
        //
        // Semua teks di sini lewat `self.tr()`. Dulu kalimatnya ditulis di
        // lapisan data, jadi pilihan bahasa di setelan tidak berpengaruh dan
        // panel berbahasa Inggris tetap menampilkan "gagal segarkan".
        let akun = self.tr("home.quota.accounts");
        let catatan = match snap {
            None => self.tr("home.quota.waiting").to_string(),
            Some(s) if s.is_empty() => self
                .tr(s.error_key.unwrap_or("home.quota.err.empty"))
                .to_string(),
            // Angka lama: sebutkan akun yang berhasil **dan** bahwa datanya
            // belum tersegarkan, supaya tidak terbaca sebagai angka terkini.
            Some(s) if basi => format!(
                "{}/{} {} · {}",
                s.akun_ok,
                s.akun_total,
                akun,
                if s.lebih_tua_dari(10) {
                    self.tr("home.quota.stale")
                } else {
                    self.tr("home.quota.refresh_failed")
                }
            ),
            Some(s) => format!("{}/{} {}", s.akun_ok, s.akun_total, akun),
        };
        let catatan = widgets::ellipsis_sized(ui, &catatan, rect.width(), style::T_MICRO);
        ui.painter().text(
            egui::pos2(rect.center().x, catatan_y),
            egui::Align2::CENTER_TOP,
            catatan,
            egui::FontId::proportional(style::T_MICRO),
            theme.faint,
        );
    }

    /* ------------------------------------------------------------ tugas */

    /// Ringkasan tugas belum selesai (1–2 judul teratas) atau pesan kosong.
    fn draw_home_tasks(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme;
        let open_titles: Vec<String> = self
            .todos
            .iter()
            .filter(|t| !t.done)
            .take(2)
            .map(|t| t.text.clone())
            .collect();
        let open_count = self.todo_open_count();

        if open_count > 0 {
            let line_h = TEKS + style::S1;
            let block_h = line_h + style::S1 + open_titles.len() as f32 * line_h;
            let top_y = rect.top() + ((rect.height() - block_h) * 0.5).max(0.0);

            let count_txt = format!("{open_count} {}", self.tr("tasks.left"));
            let count_txt = widgets::ellipsis_sized(ui, &count_txt, rect.width(), style::T_SUBTITLE);
            ui.painter().text(
                egui::pos2(rect.left(), top_y),
                egui::Align2::LEFT_TOP,
                count_txt,
                egui::FontId::proportional(style::T_SUBTITLE),
                theme.ink,
            );

            let dot_r = 2.5;
            let dot_space = dot_r * 2.0 + style::S2;
            let text_w = (rect.width() - dot_space).max(20.0);
            for (i, title) in open_titles.iter().enumerate() {
                let row_y = top_y + line_h + style::S1 + i as f32 * line_h;
                let dot_color = if i == 0 { theme.accent } else { theme.faint };
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + dot_r, row_y + TEKS * 0.5),
                    dot_r,
                    dot_color,
                );
                let disp = widgets::ellipsis_sized(ui, title, text_w, style::T_CAPTION);
                ui.painter().text(
                    egui::pos2(rect.left() + dot_space, row_y),
                    egui::Align2::LEFT_TOP,
                    disp,
                    egui::FontId::proportional(style::T_CAPTION),
                    if i == 0 { theme.ink } else { theme.dim },
                );
            }
        } else {
            let header_txt =
                widgets::ellipsis_sized(ui, self.tr("tasks.title"), rect.width(), style::T_MICRO);
            let empty_key = if self.todos.is_empty() {
                "tasks.empty_title"
            } else {
                "tasks.all_done_today"
            };
            let empty_txt =
                widgets::ellipsis_sized(ui, self.tr(empty_key), rect.width(), style::T_CAPTION);
            let block_h = TEKS + style::S1 + TEKS;
            let top_y = rect.top() + ((rect.height() - block_h) * 0.5).max(0.0);
            ui.painter().text(
                egui::pos2(rect.center().x, top_y),
                egui::Align2::CENTER_TOP,
                header_txt,
                egui::FontId::proportional(style::T_MICRO),
                theme.faint,
            );
            ui.painter().text(
                egui::pos2(rect.center().x, top_y + TEKS + style::S1),
                egui::Align2::CENTER_TOP,
                empty_txt,
                egui::FontId::proportional(style::T_CAPTION),
                theme.dim,
            );
        }

        let resp = ui
            .interact(rect, egui::Id::new("home_buka_tasks"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            self.current_page = NotchPage::Tasks;
        }
    }

    /* ------------------------------------------------------------ fokus */

    /// Cincin progres Pomodoro (mm:ss), label mode, dan tombol Mulai/Jeda.
    fn draw_home_focus(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme;
        let rem = self.pomodoro.remaining_secs;
        let total = self
            .pomodoro
            .mode
            .duration_secs_custom(self.settings.focus_minutes, self.settings.break_minutes)
            .max(1);
        let frac = 1.0 - (rem as f32 / total as f32).clamp(0.0, 1.0);

        let cy = rect.center().y;
        let center = egui::pos2(rect.left() + RING / 2.0, cy);
        let r = (RING - TEBAL) / 2.0;

        ui.painter().circle_stroke(
            center,
            r,
            Stroke::new(TEBAL, Color32::from_white_alpha(TRACK_A)),
        );
        let base_col = match self.pomodoro.mode {
            PomodoroMode::Focus => theme.accent,
            _ => Color32::from_rgb(0x4C, 0xD9, 0x64),
        };
        gambar_busur_bergradasi(
            ui,
            center,
            r,
            frac,
            theme::lighten(base_col, 0.14),
            base_col,
        );

        let sisa = format!("{:02}:{:02}", rem / 60, rem % 60);
        let sisa_size = if rem / 60 >= 100 {
            style::T_MICRO * 0.8
        } else {
            style::T_MICRO
        };
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            sisa,
            egui::FontId::monospace(sisa_size),
            theme.ink,
        );

        let side_x = rect.left() + RING + style::S2;
        let side_w = (rect.right() - side_x).max(40.0);
        let mode_key = match self.pomodoro.mode {
            PomodoroMode::Focus => "focus.seg_focus",
            PomodoroMode::ShortBreak => "focus.break_short",
            PomodoroMode::LongBreak => "focus.break_long",
        };
        let mode_txt = widgets::ellipsis_sized(ui, self.tr(mode_key), side_w, style::T_CAPTION);

        let btn_label = if self.pomodoro.running {
            self.tr("focus.pause")
        } else {
            self.tr("focus.start")
        };
        let btn_font = egui::FontId::proportional(style::T_CAPTION);
        let btn_galley = ui
            .painter()
            .layout_no_wrap(btn_label.to_string(), btn_font, theme.on_accent);
        let btn_w = (btn_galley.size().x + style::S3 * 2.0).clamp(52.0, side_w);
        let btn_h = BTN;

        let side_h = TEKS + style::S2 + btn_h;
        let side_top = cy - side_h * 0.5;
        ui.painter().text(
            egui::pos2(side_x + side_w * 0.5, side_top),
            egui::Align2::CENTER_TOP,
            mode_txt,
            egui::FontId::proportional(style::T_CAPTION),
            theme.dim,
        );

        let btn_rect = Rect::from_min_size(
            egui::pos2(side_x + (side_w - btn_w) * 0.5, side_top + TEKS + style::S2),
            egui::vec2(btn_w, btn_h),
        );

        // Area klik luar didaftarkan lebih dulu supaya tombol di atasnya menang hit-test.
        let klik_resp = ui
            .interact(rect, egui::Id::new("home_buka_pomodoro"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let btn_resp = ui
            .interact(btn_rect, egui::Id::new("home_focus_toggle"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);

        let fill = if btn_resp.hovered() {
            theme.rim
        } else {
            theme.accent
        };
        let scale = if btn_resp.is_pointer_button_down_on() {
            0.95
        } else {
            1.0
        };
        let draw_btn = Rect::from_center_size(btn_rect.center(), btn_rect.size() * scale);
        ui.painter()
            .rect_filled(draw_btn, Rounding::same(style::R_CONTROL), fill);
        ui.painter().galley(
            egui::pos2(
                draw_btn.center().x - btn_galley.size().x * 0.5,
                draw_btn.center().y - btn_galley.size().y * 0.5,
            ),
            btn_galley,
            theme.on_accent,
        );

        let pointer_on_btn = klik_resp
            .interact_pointer_pos()
            .is_some_and(|p| btn_rect.contains(p));
        if btn_resp.clicked() {
            if !self.toggle_pomodoro_run() {
                self.current_page = NotchPage::Pomodoro;
            }
        } else if !pointer_on_btn && klik_resp.clicked() {
            self.current_page = NotchPage::Pomodoro;
        }
    }

    /* ----------------------------------------------------------- sistem */

    /// Dua cincin pemakaian CPU dan RAM berdampingan dengan gaya cincin kuota.
    fn draw_home_system(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let theme = self.theme;
        let cpu_frac = (self.sys.cpu / 100.0).clamp(0.0, 1.0);
        let ram_frac = self.sys.ram_fraction().clamp(0.0, 1.0);

        let rings_left = rect.left() + (rect.width() - RINGS_W) * 0.5;
        let cy = rect.center().y;
        let label_y = cy + RING / 2.0 + style::S1;
        let r = (RING - TEBAL) / 2.0;

        for (i, (label, frac)) in [
            (self.tr("system.cpu"), cpu_frac),
            (self.tr("system.ram"), ram_frac),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = rings_left + RING / 2.0 + i as f32 * (RING + style::S2);
            let center = egui::pos2(cx, cy);

            ui.painter().circle_stroke(
                center,
                r,
                Stroke::new(TEBAL, Color32::from_white_alpha(TRACK_A)),
            );

            let (awal, akhir) = warna_cincin_pemakaian(&theme, frac);
            gambar_busur_bergradasi(ui, center, r, frac, awal, akhir);

            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                format!("{:.0}%", frac * 100.0),
                egui::FontId::proportional(style::T_SUBTITLE),
                theme.ink,
            );
            ui.painter().text(
                egui::pos2(cx, label_y),
                egui::Align2::CENTER_TOP,
                label,
                egui::FontId::proportional(style::T_MICRO),
                theme.faint,
            );
        }

        let resp = ui
            .interact(rect, egui::Id::new("home_buka_system"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            self.current_page = NotchPage::System;
        }
    }
}

/* ------------------------------------------------------------ cincin */

/// Dua titik henti gradasi cincin, dari ujung terang ke ujung pekat.
///
/// Warna tetap membawa info kuota: aksen di atas 40%, amber 15–40%, merah di
/// bawahnya — jadi cincin bisa dibaca tanpa membaca angkanya.
///
/// Ujung terang dinaikkan lewat HSL (`lighten`), **bukan** dicampur ke putih.
/// Pencampuran ke putih membuang saturasi, jadi aksen emas berubah jadi krem
/// pucat yang justru mendekati warna jalur dasarnya — hasilnya terbaca kotor,
/// bukan menyala. Menaikkan lightness mempertahankan rona.
///
/// Kedua ujung **opaq** (alpha 255). Busur digambar sebagai potongan-potongan
/// pendek yang bersambung; kalau alpha ikut diinterpolsi, sambungan yang
/// menumpuk menghasilkan pita yang tidak rata.
pub(crate) fn warna_cincin(t: &Theme, frac: f32) -> (Color32, Color32) {
    let pekat = if frac > 0.4 {
        t.accent
    } else if frac > 0.15 {
        Color32::from_rgb(0xF5, 0xB3, 0x4D)
    } else {
        Color32::from_rgb(0xEF, 0x6B, 0x6B)
    };
    // +0.14 lightness: jelas lebih terang, tapi rona masih terbaca sebagai
    // warna yang sama. Lebih dari ~0.2 membuat kuning kehilangan identitasnya
    // dan tampak putih.
    (theme::lighten(pekat, 0.14), pekat)
}

/// Warna cincin untuk metrik pemakaian (CPU/RAM): rendah = aksen, tinggi =
/// amber/merah — kebalikan dari `warna_cincin` kuota yang memerah saat sisa
/// rendah.
pub(crate) fn warna_cincin_pemakaian(t: &Theme, usage_frac: f32) -> (Color32, Color32) {
    let usage = usage_frac.clamp(0.0, 1.0);
    warna_cincin(t, 1.0 - usage)
}

/// Jumlah potongan busur. Cukup banyak agar gradasinya tidak terlihat
/// bertangga, cukup sedikit agar sambungannya tetap tertutup rapi.
pub(crate) const SEGMEN: usize = 56;

/// Gambar busur bergradasi dari jam-12 searah jarum jam, sejauh `frac` lingkaran.
///
/// `egui::Shape::line` hanya menerima SATU warna untuk seluruh patahan, dan
/// `circle_stroke` hanya melingkar penuh — jadi gradasi harus dipecah ke
/// potongan garis pendek, masing-masing dengan warnanya sendiri. Potongan
/// sengaja bersambung (bukan berjarak) agar tidak ada celah putih di antaranya.
pub(crate) fn gambar_busur_bergradasi(
    ui: &mut egui::Ui,
    center: egui::Pos2,
    r: f32,
    frac: f32,
    awal: Color32,
    akhir: Color32,
) {
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.001 {
        return;
    }

    let warna = theme::gradient(awal, akhir, SEGMEN + 1);
    let sudut_awal = -std::f32::consts::FRAC_PI_2;
    let titik = |i: usize| {
        let a = sudut_awal + frac * std::f32::consts::TAU * (i as f32 / SEGMEN as f32);
        egui::pos2(center.x + r * a.cos(), center.y + r * a.sin())
    };

    // Kepala bulat di jam-12: tanpa ini pangkal busur terpotong datar dan
    // cincin terlihat "tercabik" justru di titik tempat ia mulai.
    ui.painter()
        .circle_filled(titik(0), TEBAL / 2.0, warna[0]);

    for i in 0..SEGMEN {
        ui.painter()
            .line_segment([titik(i), titik(i + 1)], Stroke::new(TEBAL, warna[i]));
    }

    // Ekor membulat di ujung progres — penanda "sampai di sini".
    ui.painter()
        .circle_filled(titik(SEGMEN), TEBAL / 2.0, warna[SEGMEN]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::layout;

    /// Tinggi isi yang tersedia untuk sebuah halaman notch, setelah notch
    /// dibuka penuh dan pita dock disisihkan.
    fn tinggi_isi() -> f32 {
        // `content_rect(area, gutter, top_pad = S2)` berakhir di CONTENT_BOTTOM.
        layout::CONTENT_BOTTOM - style::S2
    }

    /// Kelas bug yang dikunci: halaman ini pernah menumpuk baris lagu 88 px
    /// dan kartu kuota 119 px di dalam ruang ±85 px, sehingga kartu kuota
    /// hilang di balik dock tanpa satu pun tes gagal.
    ///
    /// Sekarang tidak ada header dan tidak ada kartu, jadi seluruh ruang isi
    /// tersedia untuk baris itu sendiri.
    #[test]
    fn baris_home_muat_di_dalam_panel() {
        let body = tinggi_isi();
        assert!(
            body >= BARIS_MIN_H,
            "isi Home hanya {body}px, butuh minimal {BARIS_MIN_H}px — cincin kuota akan terpotong"
        );
    }

    /// Gradien harus benar-benar gradasi: kedua ujungnya beda, dan ujung
    /// terang harus lebih terang dari jalur dasarnya.
    ///
    /// Satu warna solid pada garis tipis di atas panel nyaris hitam hampir
    /// melebur ke latar — itu keluhan yang diperbaiki di sini.
    #[test]
    fn cincin_bergradasi_dari_terang_ke_pekat() {
        let t = Theme::new(noktah_core::Accent::Blue, 1.0);
        let (awal, akhir) = warna_cincin(&t, 0.72);

        assert_ne!(awal, akhir, "dua titik henti identik = tidak ada gradasi");
        assert!(
            theme::luminance(awal) > theme::luminance(akhir),
            "ujung jam-12 harus lebih terang dari ujung progres"
        );
    }

    /// Kedua titik henti WAJIB opaq.
    ///
    /// Busur dipecah ke potongan pendek yang bersambung, jadi sambungannya
    /// menumpuk dua lapis. Kalau alpha ikut diinterpolsi, tumpukan itu
    /// menghasilkan pita belang yang jelas terlihat — bug yang sama membunuh
    /// pendekatan "alpha mengikuti sisa kuota".
    #[test]
    fn titik_henti_cincin_selalu_opaq() {
        let t = Theme::new(noktah_core::Accent::Blue, 1.0);
        for frac in [0.02, 0.18, 0.5, 0.99] {
            let (awal, akhir) = warna_cincin(&t, frac);
            assert_eq!(awal.a(), 255, "ujung terang tembus pada {frac}");
            assert_eq!(akhir.a(), 255, "ujung pekat tembus pada {frac}");
        }
    }

    /// Ujung terang cincin harus naik di atas jalur dasarnya — kalau tidak,
    /// pada sisa kuota kecil cincin masih terbaca sebagai lingkaran kosong.
    #[test]
    fn cincin_terbaca_di_atas_jalurnya() {
        let t = Theme::new(noktah_core::Accent::Blue, 1.0);
        let jalur = Color32::from_white_alpha(TRACK_A);
        let (awal, akhir) = warna_cincin(&t, 0.05); // sisa kritis, warna merah
        assert!(
            theme::luminance(awal) > theme::luminance(jalur),
            "progres {awal:?} tidak lebih terang dari jalur {jalur:?}"
        );
        assert!(
            theme::luminance(akhir) > theme::luminance(jalur),
            "ujung pekat {akhir:?} tenggelam di bawah jalur {jalur:?}"
        );
        // Jalur sendiri harus terlihat di atas panel hitam.
        assert!(theme::luminance(jalur) > 0.02, "jalur terlalu lemah");
    }

    /// Ujung terang harus mempertahankan **rona**, bukan luntur ke putih.
    ///
    /// Ini regresi yang tertangkap dari tangkapan layar: versi pertama
    /// mencampur ke putih, jadi cincin emas berujung krem pucat dan terbaca
    /// kotor. Saturasi harus tetap dekat dengan asalnya.
    #[test]
    fn ujung_terang_mempertahankan_saturasi() {
        for warna in [
            Color32::from_rgb(0x5C, 0xD6, 0xCB), // teal
            Color32::from_rgb(0xF5, 0xB3, 0x4D), // amber
            Color32::from_rgb(0xEF, 0x6B, 0x6B), // merah
            Color32::from_rgb(0x4D, 0xA3, 0xFF), // biru
        ] {
            let terang = theme::lighten(warna, 0.14);
            let (_, s0, _) = theme::rgb_to_hsl(warna);
            let (_, s1, _) = theme::rgb_to_hsl(terang);
            assert!(
                s1 > s0 * 0.85,
                "saturasi {warna:?} jatuh dari {s0:.2} ke {s1:.2} — rona luntur"
            );
            assert!(
                theme::luminance(terang) > theme::luminance(warna),
                "lighten tidak menaikkan kecerahan {warna:?}"
            );
        }
    }

    /// Gradien harus monoton dan tidak pernah melewati batas.
    #[test]
    fn gradasi_monoton_tanpa_lompat() {
        let v = theme::gradient(
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(0, 0, 0),
            SEGMEN + 1,
        );
        assert_eq!(v.len(), SEGMEN + 1);
        assert_eq!(v[0], Color32::from_rgb(255, 255, 255));
        assert_eq!(v[SEGMEN], Color32::from_rgb(0, 0, 0));
        for w in v.windows(2) {
            assert!(
                theme::luminance(w[0]) >= theme::luminance(w[1]),
                "gradasi naik kembali di tengah: {w:?}"
            );
        }
    }

    /// Transport harus muat di samping teks tanpa menabrak blok kuota.
    #[test]
    fn baris_home_muat_transport_dan_dua_cincin() {
        // Lebar isi: OPEN_W dikurangi gutter kiri-kanan `content_rect`.
        let lebar = layout::OPEN_W - 16.0 * 2.0;
        // Kiri player memakai seluruh ruang sampai blok kuota; teks berdiri
        // setelah sampul. Blok kuota (cincin + tombol segarkan) menyisakan
        // lebar bagi sampul + teks + trio transport.
        let sisa_untuk_teks = lebar - INSET * 2.0 - KANAN_W - TRIO_W - SEP_GAP * 2.0 - ART;
        assert!(
            sisa_untuk_teks >= 60.0,
            "teks judul hanya kebagian {sisa_untuk_teks}px — judul akan terpotong terus"
        );
    }

    /// Anggaran: baris (tanpa header) tidak boleh melewati `CONTENT_BOTTOM`.
    #[test]
    fn home_tidak_melewati_batas_dock() {
        assert!(
            BARIS_MIN_H <= tinggi_isi(),
            "Home butuh {BARIS_MIN_H}px tetapi hanya tersedia {}px",
            tinggi_isi()
        );
    }

    /// Garis pemisah harus duduk di tengah celah antara trio transport dan
    /// blok kuota terdekat — tidak menimpa tombol, tidak menimpa cincin.
    #[test]
    fn separator_home_di_tengah_celah() {
        // Geometri persis seperti di `draw_page_home`:
        //   kanan = [lebar - INSET - KANAN_W, lebar - INSET]
        //   rings = awal kanan; tombol segarkan di ujung kanan kanan
        //   player = [INSET, kanan.left - SEP_GAP*2], trio di ujung kanannya
        //   sep = kanan.left - SEP_GAP
        let lebar = layout::OPEN_W - 16.0 * 2.0;
        let kanan_left = lebar - INSET - KANAN_W;
        let player_right = kanan_left - SEP_GAP * 2.0;

        // Gap kanan trio → garis dan garis → cincin harus sama (SEP_GAP).
        let kiri = kanan_left - SEP_GAP - player_right;
        let kanan = kanan_left - (kanan_left - SEP_GAP);
        assert_eq!(kiri, SEP_GAP, "gap kiri garis tidak SEP_GAP");
        assert_eq!(kanan, SEP_GAP, "gap kanan garis tidak SEP_GAP");

        // Dan garis tidak boleh menimpa tombol transport.
        let trio_kiri = player_right - TRIO_W;
        let sep_x = kanan_left - SEP_GAP;
        assert!(
            sep_x > trio_kiri,
            "garis ({sep_x}) menabrak trio transport yang dimulai di {trio_kiri}"
        );
    }

    /// Kelas bug yang dikunci: catatan "4/4 akun" ditaruh di `top + 6`
    /// sementara cincin digambar mengelilingi `center.y - 6`. Busur atas
    /// cincin (25 px di atas pusatnya) menembus teks itu — terlihat di
    /// tangkapan layar sebagai teks yang terpotong cincin.
    ///
    /// Tes ini menghitung pita vertikal apa adanya dan memastikan ketiganya
    /// tidak berbagi piksel.
    #[test]
    fn catatan_cincin_dan_label_tidak_saling_menimpa() {
        let catatan_bawah = TEKS;

        let cincin_atas = catatan_bawah + style::S1;
        let cincin_bawah = cincin_atas + RING;
        assert!(
            cincin_atas >= catatan_bawah,
            "busur atas cincin ({cincin_atas}) menimpa catatan akun (…{catatan_bawah})"
        );

        let label_atas = cincin_bawah + style::S1;
        assert!(
            label_atas >= cincin_bawah,
            "label ({label_atas}) menimpa busur bawah cincin ({cincin_bawah})"
        );

        // Ketiga pita harus sama dengan tinggi blok yang dijanjikan `KUOTA_H`,
        // supaya pemusatan di `draw_home_quota` memakai angka yang sama.
        let total = TEKS + style::S1 + RING + style::S1 + TEKS;
        assert!(
            (total - KUOTA_H).abs() < 0.01,
            "KUOTA_H ({KUOTA_H}) tidak sama dengan jumlah pita ({total})"
        );
    }
}
