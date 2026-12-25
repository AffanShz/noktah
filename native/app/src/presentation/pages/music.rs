//! Halaman Musik — tata letak dua kolom dari prototipe `noktah-redesign.html`:
//! kolom kiri 272 px (sampul, judul, scrubber, transport), kolom kanan lirik
//! dengan mask gradasi atas-bawah.
//!
//! Perbedaan penting dari versi sebelumnya: sampul 68 px (bukan 40) dengan
//! lengkung 16 px, judul 17 px semi-bold, dan transport memakai pola grid
//! `36px 1fr 36px` supaya tombol tengah selalu benar-benar di tengah kolom —
//! bukan hasil pembagian yang bergeser saat lebar label berubah.

use crate::app::{LyricsStatus, Noktah};
use crate::presentation::{icons::Icon, style, widgets};
use eframe::egui::{self, Color32, Id, Rect, Rounding, Sense, Stroke};
use noktah_core::format;

/// Ukuran huruf SEMUA baris lirik — tetap, tidak pernah dianimasikan.
///
/// Sama dengan `style::T_TITLE`. Ukuran TIDAK boleh dianimasikan: baris yang
/// panjangnya berada di ambang pembungkusan bisa berubah jumlah baris wrap di
/// tengah animasi ("And in your eyes you're holding mine" = 1 baris/22.0 px
/// @13.5 tapi 2 baris/44.0 px @16, flip di 15.51), yaitu +22.0 px tinggi dalam
/// SATU frame — itulah lompatan yang harus dibunuh. Hierarki dibawa alpha.
pub(crate) const LYRIC_SIZE: f32 = 13.5;

/// Ukuran huruf baris lirik yang SEDANG aktif.
///
/// Ini nilai "besar" yang dulu dianimasikan 13.5→16 px. Sekarang penekanannya
/// kembali, tetapi geometrinya (tinggi slot tiap baris) dibekukan di ukuran
/// BESAR ini — lihat `lyric_size` dan komentar reservasi di `draw_page_music`.
/// Baris non-aktif tetap 13.5 px.
#[allow(dead_code)]
pub(crate) const LYRIC_SIZE_BIG: f32 = 16.0;
/// Selisih ukuran baris aktif terhadap ukuran dasar (`16.0 - 13.5 = 2.5`).
pub(crate) const LYRIC_ACTIVE_BOOST: f32 = 2.5;

/// Ukuran huruf baris lirik aktif untuk ukuran dasar tertentu.
pub(crate) fn lyric_size_big_for(base: f32) -> f32 {
    let clean = if base.is_finite() {
        base.clamp(
            noktah_core::Settings::LYRIC_FONT_SIZE_MIN,
            noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
        )
    } else {
        LYRIC_SIZE
    };
    clean + LYRIC_ACTIVE_BOOST
}

/// Ukuran huruf baris lirik sebagai fungsi ukuran dasar dan jarak `d = |idx − posisi_aktif|`.
pub(crate) fn lyric_size_with(base: f32, d: f32) -> f32 {
    let clean = if base.is_finite() {
        base.clamp(
            noktah_core::Settings::LYRIC_FONT_SIZE_MIN,
            noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
        )
    } else {
        LYRIC_SIZE
    };
    let big = lyric_size_big_for(clean);
    let t = 1.0 - d.clamp(0.0, 1.0); // d=0 → 1 (paling besar), d>=1 → 0
    clean + (big - clean) * t
}

/// Ukuran huruf baris lirik dengan dasar bawaan (`13.5`..`16.0`).
#[allow(dead_code)]
pub(crate) fn lyric_size(d: f32) -> f32 {
    lyric_size_with(LYRIC_SIZE, d)
}

/// Tinggi area lirik yang terlihat, dalam koordinat lokal galley.
///
/// Dipakai bersama oleh produksi (`draw_page_music`) dan tes. Galley egui
/// mengukur lebih tinggi dari ukuran huruf: ada kelonggaran ascent/descent dan
/// baris galley mengembalikan tinggi yang berbeda pada 13.5 px vs 16 px, jadi
/// selisih ini tidak boleh dianggap sepele. Dipisah supaya tes invariansi
/// memakai angka yang BENAR-BENAR sama dengan produksi, bukan perkiraan.
pub(crate) const LYRIC_TEXT_SLACK: f32 = 6.0;

/// Tinggi slot satu baris lirik dari tinggi galley GEOMETRI-nya.
///
/// Galley geometri SELALU diukur pada `LYRIC_SIZE_BIG` (16 px), apa pun
/// keadaan baris itu, sehingga `slot_h` tidak pernah berubah saat baris aktif
/// berganti. Karena `galley.size().y` tidak menurun ketika ukuran naik, slot
/// ini selalu cukup untuk ukuran berapa pun antara 13.5 dan 16 px.
pub(crate) fn lyric_slot_h(galley_big_h: f32) -> f32 {
    galley_big_h + LYRIC_TEXT_SLACK
}

/// Jarak vertikal antar-slot lirik (`ui.spacing_mut().item_spacing.y`).
pub(crate) const LYRIC_ROW_GAP: f32 = 4.0;

/// Tinggi baris header chip tetap di atas area gulir lirik (offset, sematan, R/T).
pub(crate) const LYRIC_HEADER_H: f32 = 22.0;

/// Ukuran tombol toggle mode lirik penuh di header lirik (>= 20x20).
const LYRIC_HEADER_TOGGLE_SIZE: f32 = 22.0;

/// Lebar kolom kiri di mode lirik penuh: tombol kembali + jarak ke lirik.
const LYRIC_RAIL_W: f32 = LYRIC_HEADER_TOGGLE_SIZE + style::S2;

/// Tinggi pudar di tepi atas dan bawah kolom lirik.
const LYRIC_FADE_H: f32 = 22.0;

/// Opasitas teks pada `y` di dalam jendela gulir `top..bottom`.
///
/// `fade_top` mengecil menjadi 0 saat kolom belum digulir, supaya baris
/// pertama lagu tidak ikut memudar.
pub(crate) fn lyric_edge_fade(y: f32, top: f32, bottom: f32, fade_top: f32, fade_bottom: f32) -> f32 {
    let halus = |jarak: f32, tinggi: f32| {
        if tinggi <= 0.5 {
            return 1.0;
        }
        let t = (jarak / tinggi).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    halus(y - top, fade_top).min(halus(bottom - y, fade_bottom))
}

/// Terapkan pudar tepi langsung ke warna huruf.
///
/// Dulu tepi ditutup gradasi hitam setinggi 12 px dengan alpha di bawah penuh,
/// jadi sisa huruf yang terpotong clip tetap terlihat seperti teriris. Memudarkan
/// hurufnya sendiri juga aman di atas latar kaca.
fn fade_galley(
    galley: std::sync::Arc<egui::Galley>,
    y0: f32,
    window: Rect,
    fade: impl Fn(f32) -> f32,
) -> std::sync::Arc<egui::Galley> {
    let y1 = y0 + galley.size().y;
    let tengah = (y0 + y1) * 0.5;
    // Di luar jendela gulir: sudah dibuang clip, tidak perlu disalin.
    if y1 <= window.top() || y0 >= window.bottom() {
        return galley;
    }
    if fade(y0) >= 1.0 && fade(y1) >= 1.0 && fade(tengah) >= 1.0 {
        return galley;
    }
    let mut g = (*galley).clone();
    for row in &mut g.rows {
        // Warna diinterpolasi linear sepanjang huruf, jadi baris yang sebagian
        // besar di luar jendela masih menyisakan potongan. Redupkan juga menurut
        // porsi tingginya yang terlihat.
        let (atas, bawah) = (y0 + row.rect.top(), y0 + row.rect.bottom());
        let terlihat = (bawah.min(window.bottom()) - atas.max(window.top())).max(0.0)
            / (bawah - atas).max(1.0);
        let porsi = ((terlihat - 0.4) / 0.6).clamp(0.0, 1.0);
        for v in &mut row.visuals.mesh.vertices {
            v.color = v.color.gamma_multiply(porsi * fade(y0 + v.pos.y));
        }
    }
    std::sync::Arc::new(g)
}

/// Gambar tombol ikon bulat untuk toggle mode lirik penuh dengan tooltip & fade.
#[allow(clippy::too_many_arguments)]
fn draw_lyrics_full_toggle(
    ui: &mut egui::Ui,
    id: Id,
    rect: Rect,
    icon: Icon,
    active: bool,
    alpha: f32,
    tip: &str,
    tip_side: widgets::TipSide,
    theme: &crate::presentation::theme::Theme,
) -> bool {
    // Tombol yang nyaris tak terlihat selama transisi tidak boleh menelan klik.
    let sense = if alpha >= 0.5 { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense);
    let hover = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let size = rect.width().min(rect.height());
    let d = if pressed { size * 0.90 } else { size };

    let mul_alpha = |c: Color32| {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            ((c.a() as f32) * alpha.clamp(0.0, 1.0)).round() as u8,
        )
    };

    let bg = if active {
        mul_alpha(theme.accent_soft)
    } else if hover {
        mul_alpha(theme.surface)
    } else {
        Color32::TRANSPARENT
    };
    if bg.a() > 0 {
        ui.painter().circle_filled(rect.center(), d / 2.0, bg);
    }

    let fg = mul_alpha(if active { theme.accent } else { theme.ink });
    let glyph_d = (d * 0.50).round();
    crate::presentation::icons::draw(
        ui.painter(),
        icon,
        crate::presentation::icons::square_rect(rect.center(), glyph_d),
        fg,
        1.7,
    );

    let jangkar_x = match tip_side {
        widgets::TipSide::Left | widgets::TipSide::Above => rect.left(),
        widgets::TipSide::Right | widgets::TipSide::Below => rect.right(),
    };
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if alpha < 0.5 {
        return resp.clicked();
    }
    widgets::tip(resp, tip, tip_side, jangkar_x, theme).clicked()
}

/// Pusat vertikal tiap baris lirik dari tinggi galley slot-nya.
///
/// Murni (tanpa egui) supaya produksi dan tes memakai model yang SAMA, bukan
/// perkiraan paralel. `slot_galley_h[i]` = tinggi galley baris `i` pada ukuran
/// slot — di produksi selalu `LYRIC_SIZE_BIG`, jadi hasilnya invarian terhadap
/// indeks aktif. Kalau tinggi slot justru diukur dari ukuran baris itu sendiri,
/// vektor ini berubah saat baris aktif berganti — itulah regresi yang dijaga
/// tes invariansi.
pub(crate) fn lyric_row_centers(slot_galley_h: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(slot_galley_h.len());
    let mut cur_y = 0.0_f32;
    for &h in slot_galley_h {
        let slot_h = lyric_slot_h(h);
        out.push(cur_y + slot_h * 0.5);
        cur_y += slot_h + LYRIC_ROW_GAP;
    }
    out
}

/// Pusat tiap baris dari daftar teks + lebar kolom, diukur pada galley
/// GEOMETRI (`LYRIC_SIZE_BIG`) — model yang SAMA dipakai produksi.
///
/// Disediakan untuk tes invariansi: karena galley geometri selalu 16 px,
/// vektor ini TIDAK bergantung pada indeks baris aktif. Kalau tinggi slot
/// justru diukur dari ukuran baris itu sendiri, vektor ini akan berubah saat
/// baris aktif berganti — itulah regresi yang dijaga tes. Dipakai bersama
/// `lyric_row_centers` supaya tidak ada model kedua yang bisa menyimpang.
#[allow(dead_code)]
pub(crate) fn lyric_row_centers_for_size(
    ctx: &egui::Context,
    texts: &[String],
    col_right_w: f32,
    base_size: f32,
) -> Vec<f32> {
    let big = lyric_size_big_for(base_size);
    let wrap_w = (col_right_w - style::S2).max(10.0);
    let slot_galley_h: Vec<f32> = ctx.fonts(|f| {
        texts
            .iter()
            .map(|t| {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = wrap_w;
                job.append(
                    t,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(big),
                        color: egui::Color32::PLACEHOLDER,
                        ..Default::default()
                    },
                );
                f.layout_job(job).size().y
            })
            .collect()
    });
    lyric_row_centers(&slot_galley_h)
}

#[allow(dead_code)]
pub(crate) fn lyric_row_centers_for(
    ctx: &egui::Context,
    texts: &[String],
    col_right_w: f32,
) -> Vec<f32> {
    lyric_row_centers_for_size(ctx, texts, col_right_w, LYRIC_SIZE)
}

/// Celah vertikal antar sub-baris (asli -> romaji -> terjemahan) dalam satu slot.
pub(crate) const LYRIC_SUB_GAP: f32 = 2.0;

/// Ukuran huruf sub-baris (romaji / terjemahan) relatif terhadap ukuran dasar lirik.
pub(crate) fn lyric_sub_size(base: f32) -> f32 {
    let clean = if base.is_finite() {
        base.clamp(
            noktah_core::Settings::LYRIC_FONT_SIZE_MIN,
            noktah_core::Settings::LYRIC_FONT_SIZE_MAX,
        )
    } else {
        LYRIC_SIZE
    };
    (clean * 0.78).clamp(9.5, 15.0)
}

/// Tinggi slot satu baris lirik (termasuk sub-baris romaji/terjemahan opsional)
/// dihitung dari tinggi galley geometri utama (`big_lyric_size`) dan sub-baris.
pub(crate) fn lyric_stacked_slot_h(main_big_h: f32, sub_heights: &[f32]) -> f32 {
    if sub_heights.is_empty() {
        lyric_slot_h(main_big_h)
    } else {
        let sub_sum: f32 = sub_heights.iter().sum();
        let gaps = LYRIC_SUB_GAP * (sub_heights.len() as f32);
        main_big_h + gaps + sub_sum + LYRIC_TEXT_SLACK
    }
}

/// Alpha baris lirik sebagai fungsi jarak `d` = |indeks_baris − posisi_aktif|.
///
/// Reproduksi PERSIS nilai istirahat yang lama (d=0 → 255, d=1 → 110,
/// d≥1.5 → 55) tetapi kontinu dengan kemiringan terbatas, sehingga baris
/// tetangga "dijalani" — bukan dilompati dalam satu frame seperti tabel
/// peran lama. Baris aktif memakai 255 (paling terang); baris tetangga 110;
/// selebihnya 55.
pub(crate) fn lyric_alpha(d: f32) -> f32 {
    if d <= 1.0 {
        255.0 + (110.0 - 255.0) * d
    } else if d <= 1.5 {
        110.0 + (55.0 - 110.0) * ((d - 1.0) / 0.5)
    } else {
        55.0
    }
}

impl Noktah {
    /// Halaman 0: Music & Synced Lyrics split view.
    pub(crate) fn draw_page_music(&mut self, ui: &mut egui::Ui, area: Rect) {
        let theme = self.theme;
        let eff_offset_ms = self.effective_lyric_offset_ms();
        let aktif = noktah_core::lrc::active_line(
            &self.lyrics,
            self.media.position_ms + eff_offset_ms,
        );
        // Pergantian baris aktif menggerakkan SATU spring (indeks baris) alih-alih
        // menganimasikan ukuran huruf. Ukuran dulu dianimasikan 13.5→16 px dan itu
        // +22.0 px tinggi dalam satu frame untuk baris di ambang pembungkusan.
        // Spring membawa kecepatan: pergantian cepat beruntun melanjutkan gerak,
        // bukan restart dari nol.
        //
        // INI SATU-SATUNYA TEMPAT `lyric_anim_pos` DIMAJUKAN. `frame.rs` sengaja
        // tidak memajukannya: dua pemanggil `step()` pada frame yang sama membuat
        // pegas maju 2x — durasi 0.34 s jadi efektif ~0.17 s, tanpa error apa pun.
        // Yang dilakukan `frame.rs` hanya membaca `lyric_line_animating()` untuk
        // penjadwalan, bukan memajukan pegasnya.
        let berubah_baris = aktif != self.last_active_lyric;
        if berubah_baris {
            let was_none = self.last_active_lyric.is_none();
            self.last_active_lyric = aktif;
            self.lyric_line_active_at = std::time::Instant::now();
            self.lyric_anim_pos.target = aktif.map(|i| i as f32).unwrap_or(0.0);
            // Akuisisi pertama, reduce_motion, dan seek/lompat jauh harus instan
            // (sama seperti `t_trans` dulu dipaksa 1.0). Hanya pergantian antar
            // baris berdekatan yang boleh beranimasi.
            if was_none
                || self.reduce_motion
                || (self.lyric_anim_pos.target - self.lyric_anim_pos.pos).abs() > 3.0
            {
                self.lyric_anim_pos.snap();
            }
        }

        // Pada frame pergantian JANGAN `step()`: kalau frame sebelumnya berjarak
        // 80 ms, langkah pertama dengan dt penuh akan besar. Frame pertama sesudah
        // pergantian mulai dari kecepatan nol, jadi tidak ada lompatan.
        if self.reduce_motion {
            self.lyric_anim_pos.snap();
        } else if !berubah_baris {
            self.lyric_anim_pos.step(ui.input(|i| i.stable_dt).min(0.1));
        }
        if !self.lyric_anim_pos.settled() {
            ui.ctx().request_repaint();
        }

        let body_h = area.height().max(60.0);
        let elapsed_manual = self.lyric_manual_at.elapsed();
        let auto_scroll = self.is_lyrics_synced() && elapsed_manual >= std::time::Duration::from_secs(3);
        if self.is_lyrics_synced() && !auto_scroll {
            let remain = std::time::Duration::from_secs(3) - elapsed_manual;
            ui.ctx().request_repaint_after(remain);
        } else if auto_scroll {
            if self.reduce_motion {
                self.lyric_scroll_pos = self.lyric_target_scroll;
            } else {
                let dt = ui.input(|i| i.stable_dt).min(0.1);
                let speed = 8.5; // Smooth Apple-like spring/damping
                let factor = (1.0 - (-speed * dt).exp()).clamp(0.0, 1.0);
                self.lyric_scroll_pos += (self.lyric_target_scroll - self.lyric_scroll_pos) * factor;
                if (self.lyric_target_scroll - self.lyric_scroll_pos).abs() > 0.5 {
                    ui.ctx().request_repaint();
                }
            }
        }
        let mut seek: Option<i64> = None;
        let mut toggle_lyrics_full = false;
        let mut toggle_romaji = false;
        let mut toggle_translate = false;
        let mut toggle_menu = false;
        let mut toggle_pins = false;
        let mut offset_delta: Option<i64> = None;
        let mut reset_offset = false;
        let mut new_source: Option<noktah_core::lyric_prefs::LyricSource> = None;
        let mut do_import_lrc = false;
        let mut new_allow_remote: Option<bool> = None;
        let mut toggle_pin_idx: Option<usize> = None;
        let mut unpin_idx: Option<usize> = None;
        let has_track = self.current_track_key().is_some();
        let track_prefs = self.current_track_prefs().cloned().unwrap_or_default();
        let pin_count = track_prefs.pinned.len();
        let lang = self.lang;
        let mut lyrics_area_opt: Option<Rect> = None;

        // Buka-tutup kolom lirik & transisi mode lirik penuh dengan pegas:
        // `lyrics_full_anim` di-step oleh `frame.rs` — jangan panggil `step()` di sini.
        let gap_max = style::S3;
        let can_show_lyrics = self.can_show_lyrics_panel(area.width());
        self.lyrics_anim.target = if self.settings.lyrics_enabled && can_show_lyrics { 1.0 } else { 0.0 };

        let t_lyr = if self.reduce_motion {
            self.lyrics_anim.target
        } else {
            self.lyrics_anim.pos.clamp(0.0, 1.0)
        };

        if !self.lyrics_anim.settled() {
            ui.ctx().request_repaint();
        }

        let target_full = if self.settings.lyrics_full && self.settings.lyrics_enabled && can_show_lyrics {
            1.0
        } else {
            0.0
        };
        let t_full = if can_show_lyrics && t_lyr > 0.01 {
            if self.reduce_motion {
                target_full
            } else {
                self.lyrics_full_anim.pos.clamp(0.0, 1.0)
            }
        } else {
            0.0
        };
        if !self.lyrics_full_anim.settled() {
            ui.ctx().request_repaint();
        }

        let base_left_w = if can_show_lyrics {
            egui::lerp(area.width()..=192.0, t_lyr)
        } else {
            area.width()
        };
        let base_gap = if can_show_lyrics { gap_max * t_lyr } else { 0.0 };
        let col_left_w = base_left_w * (1.0 - t_full);
        let gap = base_gap * (1.0 - t_full);
        let left_alpha = (1.0 - t_full).clamp(0.0, 1.0);
        let draw_left = col_left_w > 1.0 && left_alpha > 0.01;
        let draw_gap = draw_left && gap > 0.5 && t_lyr > 0.01;
        let left_used_w = if draw_left { col_left_w } else { 0.0 };
        let gap_used = if draw_gap { gap } else { 0.0 };
        let col_right_w = (area.width() - left_used_w - gap_used).max(0.0);
        let lyrics_full_tip = if self.settings.lyrics_enabled && self.settings.lyrics_full {
            noktah_core::i18n::t(lang, "music.lyrics_with_player")
        } else {
            noktah_core::i18n::t(lang, "music.lyrics_only")
        };

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // ---- Kiri: sampul, judul, scrubber, transport ----
            // Pertahankan lebar layout `base_left_w` (192 px saat lirik terbuka) lalu
            // potong dengan clip & fade agar teks tidak membungkus ulang saat transisi.
            if draw_left {
                const ART: f32 = 44.0;
                const SCRUBBER: f32 = 12.0;
                const PLAY: f32 = 36.0;
                const TOTAL_H: f32 = ART + SCRUBBER + PLAY; // 92.0 px
                const IB: f32 = 28.0;
                let gap_y = ((body_h - TOTAL_H) / 2.0).clamp(4.0, 10.0);

                let (left_slot, _) =
                    ui.allocate_exact_size(egui::vec2(col_left_w, body_h), Sense::hover());
                let left_layout_rect =
                    Rect::from_min_size(left_slot.min, egui::vec2(base_left_w, body_h));
                let mut left_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(left_layout_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                left_ui.set_clip_rect(left_slot.intersect(ui.clip_rect()));
                left_ui.multiply_opacity(left_alpha);
                left_ui.spacing_mut().item_spacing.y = 0.0;

                // Sampul 44 px, radius 10.
                const ART_R: f32 = 10.0;
                left_ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = style::S2;
                    if let Some(tex) = &self.art {
                        let img = egui::Image::new(tex)
                            .fit_to_exact_size(egui::vec2(ART, ART))
                            .rounding(Rounding::same(ART_R));
                        let resp = ui.add(img);
                        ui.painter().rect_stroke(
                            resp.rect,
                            Rounding::same(ART_R),
                            Stroke::new(0.5, Color32::from_white_alpha(64)),
                        );
                    } else {
                        let (kotak, _) =
                            ui.allocate_exact_size(egui::vec2(ART, ART), Sense::hover());
                        ui.painter().rect_filled(
                            kotak,
                            Rounding::same(ART_R),
                            Color32::from_white_alpha(31),
                        );
                        widgets::glyph(
                            ui.painter(),
                            Icon::Music,
                            Rect::from_center_size(kotak.center(), egui::vec2(22.0, 22.0)),
                            Color32::from_white_alpha(235),
                            1.7,
                        );
                    }

                    let meta_w = (base_left_w - ART - style::S2).max(40.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(meta_w, ART),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add_space(style::S1);
                            widgets::marquee_title(
                                ui,
                                &self.media.title,
                                egui::FontId::proportional(style::T_TITLE_LG),
                                theme.ink,
                                meta_w,
                                self.reduce_motion,
                            );
                            let artis = widgets::ellipsis_sized(ui, &self.media.artist, meta_w, style::T_SUBTITLE);
                            ui.label(style::subtitle(artis, theme.dim));
                        },
                    );
                });

                left_ui.add_space(gap_y);

                // ---- Scrubber ----
                let dur_s = (self.media.duration_ms as f32 / 1000.0).max(1.0);
                // Saat seek belum dikonfirmasi SMTC, tahan thumb di target
                // supaya tidak memantul ke posisi lama (siklus ≤ 500 ms).
                let pos_disp = if let Some((t, _)) = self.seek_at {
                    (t as f32 / 1000.0).clamp(0.0, dur_s)
                } else {
                    (self.media.position_ms as f32 / 1000.0).clamp(0.0, dur_s)
                };
                let mut pos_s = pos_disp;
                let elapsed = format::mmss(pos_s as i64);
                let remain = format::mmss((dur_s - pos_s).max(0.0) as i64);

                left_ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = style::S2;
                    // Lebar label diukur dari durasi lagu, bukan angka tetap:
                    // "-01:24" butuh 36 px dan dulu terpotong di slot 32 px.
                    // Memakai durasi penuh membuat jalur tidak bergeser saat
                    // digit berganti.
                    let waktu_font = egui::FontId::monospace(style::T_MICRO);
                    let lebar = |ui: &egui::Ui, s: String| {
                        ui.painter()
                            .layout_no_wrap(s, waktu_font.clone(), theme.dim)
                            .size()
                            .x
                            .ceil()
                    };
                    let dur_teks = format::mmss(dur_s as i64);
                    let kiri_w = lebar(ui, dur_teks.clone());
                    let kanan_w = lebar(ui, format!("-{dur_teks}"));
                    let (kiri_rect, _) =
                        ui.allocate_exact_size(egui::vec2(kiri_w, 12.0), Sense::hover());
                    ui.painter().text(
                        kiri_rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        elapsed.clone(),
                        waktu_font.clone(),
                        theme.dim,
                    );

                    let track_w =
                        (base_left_w - kiri_w - kanan_w - style::S2 * 2.0).max(40.0);
                    let (jalur_rect, resp) = ui.allocate_exact_size(
                        egui::vec2(track_w, 12.0),
                        Sense::click_and_drag(),
                    );

                    let hover = resp.hovered() || resp.dragged();
                    let jalur_h = if hover { 5.0 } else { 3.5 };
                    let jalur = Rect::from_center_size(
                        jalur_rect.center(),
                        egui::vec2(jalur_rect.width(), jalur_h),
                    );

                    let can_seek = self.media.active && self.media.duration_ms > 0;
                    let drag_id = Id::new("music_scrubber_drag_pos");
                    if can_seek && (resp.dragged() || resp.clicked()) {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let f = ((p.x - jalur.left()) / jalur.width()).clamp(0.0, 1.0);
                            pos_s = f * dur_s;
                            ui.data_mut(|d| d.insert_temp(drag_id, pos_s));
                            self.lyric_manual_at = std::time::Instant::now();
                        }
                    } else if can_seek && resp.drag_stopped() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let f = ((p.x - jalur.left()) / jalur.width()).clamp(0.0, 1.0);
                            pos_s = f * dur_s;
                        } else if let Some(saved) = ui.data(|d| d.get_temp::<f32>(drag_id)) {
                            pos_s = saved.clamp(0.0, dur_s);
                        }
                    }
                    if can_seek && (resp.drag_stopped() || resp.clicked()) {
                        // Klik langsung DAN lepas drag sama-sama melompat ke
                        // posisi kursor. Ditahan di `seek_at` supaya thumb
                        // tidak memantul balik sebelum SMTC mengonfirmasi.
                        let target_ms = (pos_s * 1000.0) as i64;
                        self.seek_at = Some((target_ms, std::time::Instant::now()));
                        self.media_cmd(crate::infrastructure::music::Cmd::Seek(
                            target_ms,
                        ));
                        self.lyric_manual_at = std::time::Instant::now();
                    }

                    let frac = (pos_s / dur_s).clamp(0.0, 1.0);

                    ui.painter().rect_filled(
                        jalur,
                        Rounding::same(jalur_h / 2.0),
                        Color32::from_white_alpha(51),
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            jalur.min,
                            egui::vec2(jalur.width() * frac, jalur.height()),
                        ),
                        Rounding::same(jalur_h / 2.0),
                        Color32::from_white_alpha(230),
                    );

                    if hover {
                        ui.painter().circle_filled(
                            egui::pos2(jalur.left() + jalur.width() * frac, jalur.center().y),
                            5.0,
                            Color32::WHITE,
                        );
                    }

                    let (kanan_rect, _) =
                        ui.allocate_exact_size(egui::vec2(kanan_w, 12.0), Sense::hover());
                    ui.painter().text(
                        kanan_rect.right_center(),
                        egui::Align2::RIGHT_CENTER,
                        format!("-{remain}"),
                        waktu_font.clone(),
                        theme.dim,
                    );
                });

                left_ui.add_space(gap_y);

                // ---- Transport: 4 tombol lirik/playback + 1 tombol speaker ----
                // Meluncur mulus antara posisi closed (3-slot simetris) dan open (4-slot padat)
                let (baris, _) =
                    left_ui.allocate_exact_size(egui::vec2(base_left_w, PLAY), Sense::hover());

                // 1. Toggle lirik penuh (28.0 px) -> kiri tetap
                let lyr_rect = Rect::from_center_size(
                    egui::pos2(baris.left() + 14.0, baris.center().y),
                    egui::vec2(IB, IB),
                );
                let lyr_on = self.settings.lyrics_enabled;
                let lyr_icon = if lyr_on { Icon::LyricsOn } else { Icon::LyricsOff };
                if draw_lyrics_full_toggle(
                    &mut left_ui,
                    Id::new("p_lyr_full_toggle_transport"),
                    lyr_rect,
                    lyr_icon,
                    lyr_on && self.settings.lyrics_full,
                    1.0,
                    lyrics_full_tip,
                    widgets::TipSide::Above,
                    &theme,
                ) {
                    toggle_lyrics_full = true;
                }

                // 2. Trio tengah: Prev, Play, Next meluncur halus
                let closed_cx = base_left_w * 0.5;
                let prev_cx = egui::lerp((closed_cx - 48.0)..=66.0, t_lyr);
                let play_cx = egui::lerp(closed_cx..=122.0, t_lyr);
                let next_cx = egui::lerp((closed_cx + 48.0)..=178.0, t_lyr);

                // Prev (28.0 px)
                let prev_rect = Rect::from_center_size(
                    egui::pos2(baris.left() + prev_cx, baris.center().y),
                    egui::vec2(IB, IB),
                );
                let mut prev_ui = left_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(prev_rect)
                        .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                prev_ui.spacing_mut().item_spacing.x = 0.0;
                if widgets::icon_button(&mut prev_ui, Icon::Prev, IB, false, &theme) {
                    self.media_cmd(crate::infrastructure::music::Cmd::Prev);
                }

                // Play (36.0 px)
                let play_rect = Rect::from_center_size(
                    egui::pos2(baris.left() + play_cx, baris.center().y),
                    egui::vec2(PLAY, PLAY),
                );
                let mut play_ui = left_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(play_rect)
                        .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                play_ui.spacing_mut().item_spacing.x = 0.0;
                let play_icon = if self.media.playing {
                    Icon::Pause
                } else {
                    Icon::Play
                };
                if widgets::play_button(&mut play_ui, play_icon, PLAY, &theme) {
                    self.media_cmd(crate::infrastructure::music::Cmd::PlayPause);
                }

                // Next (28.0 px)
                let next_rect = Rect::from_center_size(
                    egui::pos2(baris.left() + next_cx, baris.center().y),
                    egui::vec2(IB, IB),
                );
                let mut next_ui = left_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(next_rect)
                        .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                next_ui.spacing_mut().item_spacing.x = 0.0;
                if widgets::icon_button(&mut next_ui, Icon::Next, IB, false, &theme) {
                    self.media_cmd(crate::infrastructure::music::Cmd::Next);
                }

                // 3. Speaker (28.0 px) - memudar halus saat kolom lirik dibuka
                let speaker_alpha = (1.0 - t_lyr * 2.5).clamp(0.0, 1.0);
                if speaker_alpha > 0.01 {
                    let spk_rect = Rect::from_center_size(
                        egui::pos2(baris.left() + base_left_w - 14.0, baris.center().y),
                        egui::vec2(IB, IB),
                    );
                    let mut spk_ui = left_ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(spk_rect)
                            .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                    );
                    spk_ui.spacing_mut().item_spacing.x = 0.0;
                    let mut spk_theme = theme;
                    spk_theme.ink = Color32::from_rgba_unmultiplied(
                        theme.ink.r(),
                        theme.ink.g(),
                        theme.ink.b(),
                        ((theme.ink.a() as f32) * speaker_alpha) as u8,
                    );
                    spk_theme.surface = Color32::from_rgba_unmultiplied(
                        theme.surface.r(),
                        theme.surface.g(),
                        theme.surface.b(),
                        ((theme.surface.a() as f32) * speaker_alpha) as u8,
                    );
                    if widgets::icon_button(&mut spk_ui, Icon::Speaker, IB, false, &spk_theme) {
                        crate::infrastructure::os::toggle_volume_mute();
                    }
                }
            }

            // Kontrol pemutar yang memudar tidak boleh menerima klik: penghalang ini
            // didaftarkan paling akhir sehingga menang atas semuanya.
            if draw_left && left_alpha < 0.5 {
                let kiri = Rect::from_min_size(area.min, egui::vec2(col_left_w, area.height()));
                ui.interact(kiri, Id::new("p_lyr_full_blocker"), Sense::click_and_drag());
            }

            // ---- Pemisah tipis ----
            if draw_gap && col_right_w > 1.0 {
                ui.add_space(gap * 0.5);
                let div_x = ui.cursor().min.x;
                let stroke_alpha = ((18.0 * t_lyr * left_alpha) as u8).clamp(0, 255);
                ui.painter().line_segment(
                    [
                        egui::pos2(div_x, ui.cursor().min.y),
                        egui::pos2(div_x, ui.cursor().min.y + body_h),
                    ],
                    Stroke::new(1.0, Color32::from_white_alpha(stroke_alpha)),
                );
                ui.add_space(gap * 0.5);
            }

            // ---- Kanan: lirik tersinkron ----
            if col_right_w > 10.0 && t_lyr > 0.01 {
                let lyrics_area = Rect::from_min_size(ui.cursor().min, egui::vec2(col_right_w, body_h));
                lyrics_area_opt = Some(lyrics_area);
                let pointer_in_lyrics = ui.rect_contains_pointer(lyrics_area);
                let scrolled_wheel = pointer_in_lyrics && ui.input(|i| i.raw_scroll_delta.y.abs() > 0.1);
                let dragged_lyrics = pointer_in_lyrics && ui.input(|i| i.pointer.is_decidedly_dragging());
                if (scrolled_wheel || dragged_lyrics) && !self.music_menu_open && !self.music_pins_open {
                    self.lyric_manual_at = std::time::Instant::now();
                }

                let mut lyrics_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(lyrics_area)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                lyrics_ui.set_clip_rect(lyrics_area.intersect(ui.clip_rect()));
                lyrics_ui.spacing_mut().item_spacing.y = 0.0;

                // Satu baris header chip tetap (22 px) — tanpa toolbar kedua sehingga
                // CONTENT_BOTTOM = 132.0 tetap terjaga.
                let show_rt_chips = !self.lyrics.is_empty()
                    && noktah_core::translit::lyrics_need_quick_toggles(&self.lyrics);
                let header_h = LYRIC_HEADER_H;

                // Lebar tiap chip dihitung di depan: kelompok chip menentukan ruang
                // kanan lirik di mode penuh dan letak tooltip.
                const CHIP_GAP: f32 = 4.0;
                let offset_label = noktah_core::lyric_prefs::format_offset_ms(eff_offset_ms);
                let pin_label = if pin_count > 0 {
                    format!("P {pin_count}")
                } else {
                    "P".to_string()
                };
                let show_pin_chip = pin_count > 0 || self.music_pins_open;
                let chip_w = |label: &str, min: f32| {
                    let w = lyrics_ui
                        .painter()
                        .layout_no_wrap(
                            label.to_owned(),
                            egui::FontId::proportional(style::T_MICRO),
                            theme.ink,
                        )
                        .size()
                        .x;
                    (w + 12.0).ceil().max(min)
                };
                let ctrl_w = chip_w(&offset_label, 28.0);
                let pin_w = chip_w(&pin_label, 22.0);
                let mut chips_w = ctrl_w;
                if show_pin_chip {
                    chips_w += CHIP_GAP + pin_w;
                }
                if show_rt_chips {
                    chips_w += (CHIP_GAP + 20.0) * 2.0;
                }

                // Mode split: lirik di bawah header 22 px. Mode penuh: tombol kembali
                // dan chip punya kolom sendiri di kiri dan kanan, sehingga lirik
                // memakai tinggi halaman penuh tanpa ada yang menimpanya.
                let rail_l = LYRIC_RAIL_W * t_full;
                let rail_r = (chips_w + style::S2) * t_full;
                let scroll_top = header_h * (1.0 - t_full);
                let scroll_h = (body_h - scroll_top).max(24.0);
                let scroll_w = (col_right_w - rail_l - rail_r).max(10.0);
                let scroll_area_rect = Rect::from_min_size(
                    egui::pos2(lyrics_area.left() + rail_l, lyrics_area.top() + scroll_top),
                    egui::vec2(scroll_w, scroll_h),
                );

                // Lebar bungkus teks memakai geometri TUJUAN, bukan lebar sesaat:
                // baris hanya disusun ulang sekali saat toggle, tidak tiap frame,
                // sehingga scroll tidak tersentak. Selisihnya ditutup clip.
                let wrap_col_w = area.width() - (base_left_w + base_gap) * (1.0 - target_full);
                let wrap_w = (wrap_col_w
                    - (LYRIC_RAIL_W + chips_w + style::S2) * target_full
                    - egui::lerp(style::S2..=20.0, target_full))
                .max(10.0);

                {
                    let (header_rect, _) = lyrics_ui.allocate_exact_size(
                        egui::vec2(col_right_w, header_h),
                        Sense::hover(),
                    );
                    let show_header_toggle = t_full > 0.01;
                    let mut chips_left = header_rect.left();
                    if show_header_toggle {
                        let toggle_rect = Rect::from_min_size(
                            header_rect.min,
                            egui::vec2(LYRIC_HEADER_TOGGLE_SIZE, header_h),
                        );
                        let mut hdr_toggle_ui = lyrics_ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(toggle_rect)
                                .layout(egui::Layout::centered_and_justified(
                                    egui::Direction::LeftToRight,
                                )),
                        );
                        hdr_toggle_ui.set_clip_rect(toggle_rect.intersect(lyrics_ui.clip_rect()));
                        if draw_lyrics_full_toggle(
                            &mut hdr_toggle_ui,
                            Id::new("p_lyr_full_toggle_header"),
                            toggle_rect,
                            Icon::LyricsOn,
                            true,
                            t_lyr * t_full,
                            lyrics_full_tip,
                            widgets::TipSide::Right,
                            &theme,
                        ) {
                            toggle_lyrics_full = true;
                        }
                        chips_left = toggle_rect.right() + style::S1;
                    }
                    let chips_right = header_rect.right().max(chips_left);
                    let chips_rect = Rect::from_min_max(
                        egui::pos2(chips_left, header_rect.top()),
                        egui::pos2(chips_right, header_rect.bottom()),
                    );
                    let mut chips_ui = lyrics_ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(chips_rect)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    chips_ui.set_clip_rect(chips_rect.intersect(lyrics_ui.clip_rect()));
                    let menu_has_override = track_prefs.has_override();
                    {
                        let ui = &mut chips_ui;
                        ui.spacing_mut().item_spacing.x = CHIP_GAP;
                        let (tip_side, tip_x) = if t_full >= 0.5 {
                            (widgets::TipSide::Below, chips_right)
                        } else {
                            (widgets::TipSide::Left, chips_right - chips_w)
                        };
                        let mut draw_chip =
                            |id_salt: &str, label: &str, width: f32, active: bool, highlight: bool, tip: &str| -> bool {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(width, 18.0),
                                    Sense::hover(),
                                );
                                let resp =
                                    ui.interact(rect, Id::new(id_salt), Sense::click());
                                let bg = if active {
                                    let c = theme.accent;
                                    Color32::from_rgba_unmultiplied(
                                        c.r(),
                                        c.g(),
                                        c.b(),
                                        ((c.a() as f32) * t_lyr).round() as u8,
                                    )
                                } else {
                                    let a = if resp.hovered() { 34.0 } else { 18.0 };
                                    Color32::from_rgba_unmultiplied(
                                        theme.ink.r(),
                                        theme.ink.g(),
                                        theme.ink.b(),
                                        (a * t_lyr).round() as u8,
                                    )
                                };
                                let fg_base = if active {
                                    crate::presentation::theme::on_color(theme.accent)
                                } else if highlight {
                                    theme.accent
                                } else {
                                    theme.dim
                                };
                                let fg = Color32::from_rgba_unmultiplied(
                                    fg_base.r(),
                                    fg_base.g(),
                                    fg_base.b(),
                                    ((fg_base.a() as f32) * t_lyr).round() as u8,
                                );
                                ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
                                if !active {
                                    let sc = if highlight { theme.accent } else { theme.ink };
                                    let sa = if highlight { 120.0 } else { 28.0 };
                                    ui.painter().rect_stroke(
                                        rect,
                                        Rounding::same(6.0),
                                        Stroke::new(
                                            0.5,
                                            Color32::from_rgba_unmultiplied(
                                                sc.r(),
                                                sc.g(),
                                                sc.b(),
                                                (sa * t_lyr).round() as u8,
                                            ),
                                        ),
                                    );
                                }
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    egui::FontId::proportional(style::T_MICRO),
                                    fg,
                                );
                                widgets::tip(
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand),
                                    tip,
                                    tip_side,
                                    tip_x,
                                    &theme,
                                )
                                .clicked()
                            };

                        // Chip offset/sumber (.lrc) popup trigger
                        if draw_chip(
                            "p_lyr_controls",
                            &offset_label,
                            ctrl_w,
                            self.music_menu_open,
                            menu_has_override,
                            noktah_core::i18n::t(lang, "music.controls_tip"),
                        ) {
                            toggle_menu = true;
                        }

                        // Chip sematan (tampil jika ada sematan atau drawer sedang terbuka)
                        if show_pin_chip {
                            if draw_chip(
                                "p_lyr_pins",
                                &pin_label,
                                pin_w,
                                self.music_pins_open,
                                pin_count > 0,
                                noktah_core::i18n::t(lang, "music.pins_title"),
                            ) {
                                toggle_pins = true;
                            }
                        }

                        if show_rt_chips {
                            if draw_chip(
                                "p_lyr_quick_t",
                                "T",
                                20.0,
                                self.settings.lyrics_translate,
                                false,
                                noktah_core::i18n::t(lang, "settings.lyrics_translate"),
                            ) {
                                toggle_translate = true;
                            }
                            if draw_chip(
                                "p_lyr_quick_r",
                                "R",
                                20.0,
                                self.settings.lyrics_romaji,
                                false,
                                noktah_core::i18n::t(lang, "settings.lyrics_romaji"),
                            ) {
                                toggle_romaji = true;
                            }
                        }
                    }
                }

                if self.lyrics.is_empty() {
                    lyrics_ui.vertical_centered(|ui| {
                        ui.add_space((scroll_h * 0.22).max(4.0));
                        let (icon, msg) = match self.lyrics_status {
                            LyricsStatus::Searching => {
                                (Icon::Sparkles, noktah_core::i18n::t(lang, "music.searching"))
                            }
                            LyricsStatus::NotFound => {
                                (Icon::Music, noktah_core::i18n::t(lang, "music.no_lyrics"))
                            }
                            _ => (Icon::Music, noktah_core::i18n::t(lang, "music.lyrics_idle")),
                        };
                        let (g, _) = ui.allocate_exact_size(
                            egui::vec2(22.0, 22.0),
                            Sense::hover(),
                        );
                        let faint_alpha = ((theme.faint.a() as f32) * t_lyr) as u8;
                        let faint_color = Color32::from_rgba_unmultiplied(
                            theme.faint.r(),
                            theme.faint.g(),
                            theme.faint.b(),
                            faint_alpha,
                        );
                        widgets::glyph(ui.painter(), icon, g, faint_color, 1.4);
                        ui.add_space(style::S2);
                        ui.label(style::text(msg, faint_color));
                    });
                } else {
                    let mut scroll_area = egui::ScrollArea::vertical()
                        .id_salt("page_lyrics_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .drag_to_scroll(true)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        );

                    if auto_scroll {
                        scroll_area = scroll_area.vertical_scroll_offset(self.lyric_scroll_pos);
                    }

                    // Pusat tiap baris (indeks-lokal) untuk interpolasi posisi spring,
                    // dihitung dari tinggi slot GEOMETRI (selalu LYRIC_SIZE_BIG) di
                    // luar loop menggambar supaya invarian terhadap indeks aktif.
                    let mut row_center: Vec<f32> = Vec::with_capacity(self.lyrics.len());

                    let mut scroll_ui = lyrics_ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(scroll_area_rect)
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    );
                    let scroll_output = scroll_area.show(&mut scroll_ui, |ui| {
                        // Tidak ada yang memudar di atas selama kolom belum digulir.
                        let tergulir = (scroll_area_rect.top() - ui.min_rect().top()).max(0.0);
                        let fade_top = tergulir.min(LYRIC_FADE_H);
                        let fade = move |y: f32| {
                            lyric_edge_fade(
                                y,
                                scroll_area_rect.top(),
                                scroll_area_rect.bottom(),
                                fade_top,
                                LYRIC_FADE_H,
                            )
                        };
                        ui.set_width(scroll_w);
                        ui.spacing_mut().item_spacing.y = LYRIC_ROW_GAP;

                        // Jarak galley slot tiap baris, diukur pada ukuran BESAR yang
                        // konstan — inilah yang membuat tinggi kolom tidak bergantung
                        // pada baris mana yang aktif.
                        let base_lyric_size = self.settings.clamped_lyric_font_size();
                        let big_lyric_size = lyric_size_big_for(base_lyric_size);
                        let show_romaji = self.settings.lyrics_romaji;
                        let show_translate = self.settings.lyrics_translate;
                        let sub_size = lyric_sub_size(base_lyric_size);
                        let sub_font_id = egui::FontId::proportional(sub_size);
                        let mut slot_galley_h: Vec<f32> = Vec::with_capacity(self.lyrics.len());

                        for (idx, line) in self.lyrics.iter().enumerate() {
                            // Hierarki baris dibawa ALPHA, bukan typeface dan bukan
                            // ukuran: dulu baris aktif memakai Plus Jakarta Bold
                            // sehingga terlihat milik aplikasi lain, lalu diganti
                            // animasi ukuran yang justru mengubah tinggi kolom.
                            // Semua baris kini Skynight dengan ukuran TETAP
                            // (fonts.rs: Proportional dimulai dari "skynight").
                            // Alpha murni nilai paint — tidak bisa mengganggu geometri.
                            let alpha = match aktif {
                                None => if self.is_lyrics_synced() { 110.0 } else { 190.0 },
                                Some(_) => lyric_alpha((idx as f32 - self.lyric_anim_pos.pos).abs()),
                            };

                            // Ukuran huruf baris ini sebagai fungsi jarak dari posisi
                            // aktif (kontinu). Baris tetangga/selebihnya = `base_lyric_size`.
                            let d = (idx as f32 - self.lyric_anim_pos.pos).abs();
                            let size_teks = if self.is_lyrics_synced() && aktif.is_some() {
                                lyric_size_with(base_lyric_size, d)
                            } else {
                                base_lyric_size
                            };
                            let font_id = egui::FontId::proportional(size_teks);

                            let item_alpha = (alpha * t_lyr).clamp(0.0, 255.0);
                            let warna = Color32::from_rgba_unmultiplied(
                                theme.ink.r(),
                                theme.ink.g(),
                                theme.ink.b(),
                                item_alpha.round() as u8,
                            );
                            let sub_alpha = (item_alpha * 0.72).round() as u8;
                            let sub_color = Color32::from_rgba_unmultiplied(
                                theme.dim.r(),
                                theme.dim.g(),
                                theme.dim.b(),
                                sub_alpha,
                            );

                            // GEOMETRI: diukur SELALU di `big_lyric_size` (`base + 2.5 px`). Tinggi slot
                            // tidak boleh menurun saat ukuran naik, jadi ini batas atas
                            // yang selalu cukup untuk teks `base..base + 2.5 px`.
                            let mut job_geom = egui::text::LayoutJob::default();
                            job_geom.wrap.max_width = wrap_w;
                            job_geom.append(
                                &line.text,
                                0.0,
                                egui::TextFormat {
                                    font_id: egui::FontId::proportional(big_lyric_size),
                                    color: egui::Color32::PLACEHOLDER,
                                    ..Default::default()
                                },
                            );
                            let galley_geom = ui.painter().layout_job(job_geom);

                            let mut sub_galleys = Vec::with_capacity(2);
                            let mut sub_heights = Vec::with_capacity(2);
                            if show_romaji {
                                if let Some(rom) = line
                                    .romaji
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| {
                                        !s.is_empty()
                                            && *s != line.text.trim()
                                            && noktah_core::translit::is_clean_romaji(s)
                                    })
                                {
                                    let mut sub_job = egui::text::LayoutJob::default();
                                    sub_job.wrap.max_width = wrap_w;
                                    sub_job.append(
                                        rom,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: sub_font_id.clone(),
                                            color: sub_color,
                                            ..Default::default()
                                        },
                                    );
                                    let sub_galley = ui.painter().layout_job(sub_job);
                                    sub_heights.push(sub_galley.size().y);
                                    sub_galleys.push(sub_galley);
                                }
                            }
                            if show_translate {
                                if let Some(tr) = line
                                    .translation
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                {
                                    let mut sub_job = egui::text::LayoutJob::default();
                                    sub_job.wrap.max_width = wrap_w;
                                    sub_job.append(
                                        tr,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: sub_font_id.clone(),
                                            color: sub_color,
                                            ..Default::default()
                                        },
                                    );
                                    let sub_galley = ui.painter().layout_job(sub_job);
                                    sub_heights.push(sub_galley.size().y);
                                    sub_galleys.push(sub_galley);
                                }
                            }

                            let slot_h =
                                lyric_stacked_slot_h(galley_geom.size().y, &sub_heights);
                            slot_galley_h.push((slot_h - LYRIC_TEXT_SLACK).max(0.0));

                            // TEKS: digambar di ukuran baris itu sendiri, dipusatkan di
                            // slot. Galley ini di-cache egui; baris jauh konstan
                            // `base_lyric_size` sehingga cache-hit. Wrapping alami ke newline.
                            let mut job = egui::text::LayoutJob::default();
                            job.wrap.max_width = wrap_w;
                            job.append(
                                &line.text,
                                0.0,
                                egui::TextFormat {
                                    font_id,
                                    color: warna,
                                    ..Default::default()
                                },
                            );

                            let galley = ui.painter().layout_job(job);

                            let (row, _) = ui.allocate_exact_size(
                                egui::vec2(scroll_w, slot_h),
                                Sense::hover(),
                            );
                            let sub_total_h: f32 = sub_galleys
                                .iter()
                                .map(|g| LYRIC_SUB_GAP + g.size().y)
                                .sum();
                            let stack_h = galley.size().y + sub_total_h;
                            let mut cy = row.top() + ((slot_h - stack_h) * 0.5).max(0.0);
                            let main_h = galley.size().y;
                            let text_x = row.left();
                            ui.painter().galley(
                                egui::pos2(text_x, cy),
                                fade_galley(galley, cy, scroll_area_rect, fade),
                                warna,
                            );
                            cy += main_h;
                            for sub_galley in sub_galleys {
                                cy += LYRIC_SUB_GAP;
                                let sh = sub_galley.size().y;
                                ui.painter().galley(
                                    egui::pos2(text_x, cy),
                                    fade_galley(sub_galley, cy, scroll_area_rect, fade),
                                    sub_color,
                                );
                                cy += sh;
                            }
                            // Aksi semat hover-only/klik di overlay pojok kanan atas baris:
                            // tidak mengubah `wrap_w`, `slot_h`, maupun `lyric_row_centers`.
                            let is_pinned = has_track
                                && track_prefs.pinned.iter().any(|p| {
                                    noktah_core::lyric_prefs::matches_pinned_line(
                                        p,
                                        &self.lyrics_provider,
                                        noktah_core::lyric_prefs::line_time_ms(line),
                                        &line.text,
                                    )
                                });
                            // Didaftarkan sebelum titik sematan supaya titik itu berada
                            // di atas dan menang saat diklik.
                            let line_resp = ui.interact(
                                row,
                                Id::new("p_lyric_click").with(idx),
                                Sense::click(),
                            );
                            let pin_rect = Rect::from_min_size(
                                egui::pos2(row.right() - 16.0, row.top() + 2.0),
                                egui::vec2(14.0, 14.0),
                            );
                            let pin_resp = if has_track && !self.music_menu_open && !self.music_pins_open {
                                Some(ui.interact(
                                    pin_rect,
                                    Id::new("p_lyric_pin").with(idx),
                                    Sense::click(),
                                ))
                            } else {
                                None
                            };
                            let pin_hovered = pin_resp.as_ref().is_some_and(|r| r.hovered());
                            let row_hovered = ui.rect_contains_pointer(row);
                            if (row_hovered || is_pinned) && has_track {
                                let c = if is_pinned || pin_hovered {
                                    theme.accent
                                } else {
                                    theme.dim
                                };
                                let a = if is_pinned {
                                    230.0
                                } else if pin_hovered {
                                    210.0
                                } else {
                                    110.0
                                };
                                let dot_col = Color32::from_rgba_unmultiplied(
                                    c.r(),
                                    c.g(),
                                    c.b(),
                                    (a * t_lyr * fade(pin_rect.center().y)).round() as u8,
                                );
                                let center = pin_rect.center();
                                if is_pinned {
                                    ui.painter().circle_filled(center, 3.0, dot_col);
                                } else {
                                    ui.painter().circle_stroke(
                                        center,
                                        3.0,
                                        Stroke::new(1.0, dot_col),
                                    );
                                }
                            }
                            let mut pin_clicked = false;
                            if let Some(resp) = pin_resp {
                                let resp = widgets::tip(
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand),
                                    noktah_core::i18n::t(
                                        lang,
                                        if is_pinned {
                                            "music.unpin"
                                        } else {
                                            "music.pin"
                                        },
                                    ),
                                    widgets::TipSide::Left,
                                    pin_rect.left(),
                                    &theme,
                                );
                                if resp.clicked() {
                                    toggle_pin_idx = Some(idx);
                                    pin_clicked = true;
                                }
                            }

                            if line_resp.clicked() && !pin_clicked && !pin_hovered && line.time >= 0.0 {
                                seek = Some(noktah_core::lrc::seek_target_ms(
                                    line.time,
                                    eff_offset_ms,
                                ));
                                // Klik pada baris lirik: langsung sinkron dan auto-follow baris tersebut
                                self.lyric_manual_at = std::time::Instant::now()
                                    .checked_sub(std::time::Duration::from_secs(10))
                                    .unwrap_or_else(std::time::Instant::now);
                            }
                        }

                        // Pusat baris dari tinggi galley slot (model murni bersama tes).
                        row_center = lyric_row_centers(&slot_galley_h);

                        ui.add_space(scroll_h * 0.5);
                    });

                    // Target gulir diinterpolasi dari posisi spring (indeks pecahan),
                    // bukan dari indeks aktif bulat. Dulu target melompat 35.5 px
                    // hampir seluruhnya pada frame pergantian (kecepatan 0,60,0,0,60),
                    // jadi easing mengejar fungsi tangga. Kini target bergerak mulus
                    // sejak frame 0 sehingga easing `1 - exp(-8.5*dt)` yang ada
                    // benar-benar meredam ramp, bukan lompatan.
                    let n = row_center.len();
                    if n > 0 && self.is_lyrics_synced() && aktif.is_some() {
                        let p = self.lyric_anim_pos.pos.clamp(0.0, (n - 1) as f32);
                        let i0 = p.floor() as usize;
                        let i1 = (i0 + 1).min(n - 1);
                        let f = p - i0 as f32;
                        let cy = egui::lerp(row_center[i0]..=row_center[i1], f);
                        let target = (cy - scroll_h * 0.5).max(0.0);
                        if (self.lyric_target_scroll - target).abs() > 0.5 {
                            self.lyric_target_scroll = target;
                            if auto_scroll {
                                ui.ctx().request_repaint();
                            }
                        }
                    }

                    if !auto_scroll {
                        if (scroll_output.state.offset.y - self.lyric_scroll_pos).abs() > 0.5 {
                            self.lyric_manual_at = std::time::Instant::now();
                        }
                        self.lyric_scroll_pos = scroll_output.state.offset.y;
                    }
                }
            }
        });

        // Popup kontrol lirik (offset, sumber, impor .lrc lokal, privasi) & drawer sematan.
        // Digambar di `Order::Foreground` agar tidak menambah tinggi halaman (`CONTENT_BOTTOM = 132.0`).
        if let Some(lyrics_area) = lyrics_area_opt {
            const POPUP_MARGIN: f32 = 8.0;
            const POPUP_STROKE: f32 = 0.75;
            let max_popup_w = (area.width() - POPUP_STROKE * 2.0).max(120.0);
            // 300 px: kelima sumber lirik muat satu baris, tidak terpotong di tepi bawah.
            let popup_w = 300.0_f32.min(max_popup_w);
            let inner_w = (popup_w - POPUP_MARGIN * 2.0).max(80.0);
            let popup_pos = egui::pos2(
                (lyrics_area.right() - popup_w).clamp(
                    area.left() + POPUP_STROKE,
                    (area.right() - popup_w - POPUP_STROKE).max(area.left() + POPUP_STROKE),
                ),
                (lyrics_area.top() + 21.0).max(area.top() + POPUP_STROKE),
            );
            let popup_frame = egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(
                    theme.panel.r(),
                    theme.panel.g(),
                    theme.panel.b(),
                    255,
                ))
                .stroke(Stroke::new(POPUP_STROKE, Color32::from_white_alpha(38)))
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::same(POPUP_MARGIN));

            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.music_menu_open = false;
                self.music_pins_open = false;
            }

            if self.music_menu_open {
                egui::Area::new(Id::new("music_controls_popup"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(popup_pos)
                    .constrain(false)
                    .show(ui.ctx(), |ui| {
                        popup_frame.show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            // Sisakan margin bawah + stroke agar seluruh popup berhenti di <= area.bottom().
                            let scroll_max_h =
                                (area.bottom() - POPUP_STROKE - POPUP_MARGIN - ui.cursor().top())
                                    .max(0.0);
                            egui::ScrollArea::vertical()
                                .id_salt("music_controls_popup_scroll")
                                .min_scrolled_height(0.0)
                                .max_height(scroll_max_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    if !has_track {
                                        ui.label(style::cap(
                                            noktah_core::i18n::t(lang, "music.no_active_track"),
                                            theme.dim,
                                        ));
                                        return;
                                    }

                                    // Offset lagu ini
                                    let status_key = if track_prefs.offset_ms.is_some() {
                                        "music.offset_track_override"
                                    } else {
                                        "music.offset_using_global"
                                    };
                                    // Label dan tombol offset sebaris supaya impor .lrc ikut terlihat
                                    // tanpa menggulir; turun baris bila tidak muat.
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                        ui.label(style::cap(
                                            format!(
                                                "{}: {}",
                                                noktah_core::i18n::t(lang, "music.offset"),
                                                noktah_core::lyric_prefs::format_offset_ms(
                                                    eff_offset_ms
                                                )
                                            ),
                                            theme.ink,
                                        ));
                                        ui.label(style::cap(
                                            format!("({})", noktah_core::i18n::t(lang, status_key)),
                                            theme.dim,
                                        ));
                                        if widgets::chip_button(ui, "−100ms", false, &theme) {
                                            offset_delta = Some(-100);
                                        }
                                        if widgets::chip_button(ui, "+100ms", false, &theme) {
                                            offset_delta = Some(100);
                                        }
                                        if track_prefs.offset_ms.is_some()
                                            && widgets::chip_button(
                                                ui,
                                                noktah_core::i18n::t(lang, "music.offset_reset"),
                                                false,
                                                &theme,
                                            )
                                        {
                                            reset_offset = true;
                                        }
                                    });

                                    ui.add_space(2.0);
                                    ui.label(style::cap(
                                        noktah_core::i18n::t(lang, "music.source"),
                                        theme.dim,
                                    ));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                                        for src in noktah_core::lyric_prefs::LyricSource::ALL {
                                            if widgets::chip_button(
                                                ui,
                                                src.label(lang),
                                                track_prefs.source == src,
                                                &theme,
                                            ) {
                                                new_source = Some(src);
                                            }
                                        }
                                    });

                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let edit_w = (popup_w - 94.0).max(90.0);
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.local_lrc_path_input,
                                            )
                                            .id(Id::new("music_local_lrc_path_input"))
                                            .hint_text(widgets::hint(
                                                noktah_core::i18n::t(lang, "music.lrc_path_hint"),
                                                &theme,
                                            ))
                                            .desired_width(edit_w),
                                        );
                                        if widgets::chip_button(
                                            ui,
                                            noktah_core::i18n::t(lang, "music.lrc_import"),
                                            false,
                                            &theme,
                                        ) {
                                            do_import_lrc = true;
                                        }
                                    });

                                    let mut allow_remote = track_prefs.allow_local_remote_enrich;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if widgets::toggle(ui, &mut allow_remote, &theme) {
                                            new_allow_remote = Some(allow_remote);
                                        }
                                        ui.label(style::cap(
                                            noktah_core::i18n::t(
                                                lang,
                                                "music.local_remote_enrich",
                                            ),
                                            theme.dim,
                                        ))
                                        .on_hover_text(noktah_core::i18n::t(
                                            lang,
                                            "music.local_remote_enrich_desc",
                                        ));
                                    });
                                });
                        });
                    });
            } else if self.music_pins_open {
                egui::Area::new(Id::new("music_pins_drawer"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(popup_pos)
                    .constrain(false)
                    .show(ui.ctx(), |ui| {
                        popup_frame.show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(style::cap(
                                noktah_core::i18n::t(lang, "music.pins_title"),
                                theme.ink,
                            ));
                            if track_prefs.pinned.is_empty() {
                                ui.label(style::cap(
                                    noktah_core::i18n::t(lang, "music.pins_empty"),
                                    theme.dim,
                                ));
                            } else {
                                // Hitung ruang gulir dari sisa aktual di bawah judul sampai area.bottom().
                                let scroll_max_h = (area.bottom()
                                    - POPUP_STROKE
                                    - POPUP_MARGIN
                                    - ui.cursor().top())
                                .max(0.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("music_pins_drawer_scroll")
                                    .min_scrolled_height(0.0)
                                    .max_height(scroll_max_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for (p_idx, pin) in track_prefs.pinned.iter().enumerate() {
                                            let matched_idx =
                                                noktah_core::lyric_prefs::find_pinned_match(
                                                    pin,
                                                    &self.lyrics_provider,
                                                    &self.lyrics,
                                                );
                                            let can_seek_pin = matched_idx
                                                .and_then(|i| self.lyrics.get(i))
                                                .is_some_and(|l| l.time >= 0.0);
                                            let row_w = ui.available_width().min(inner_w);
                                            // Gambar kanan-ke-kiri: tombol lepas, label sumber, lalu teks elipsis.
                                            ui.horizontal(|ui| {
                                                ui.set_width(row_w);
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if widgets::chip_button(
                                                            ui,
                                                            noktah_core::i18n::t(
                                                                lang,
                                                                "music.unpin",
                                                            ),
                                                            false,
                                                            &theme,
                                                        ) {
                                                            unpin_idx = Some(p_idx);
                                                        }
                                                        if !pin.source.is_empty() {
                                                            ui.add(
                                                                egui::Label::new(
                                                                    style::micro_mono(
                                                                        pin.source.clone(),
                                                                        theme.faint,
                                                                    ),
                                                                )
                                                                .truncate(),
                                                            );
                                                        }
                                                        let text_w = ui.available_width().max(0.0);
                                                        if text_w > 0.0 {
                                                            let disp = widgets::ellipsis_sized(
                                                                ui,
                                                                &pin.text,
                                                                text_w,
                                                                style::T_CAPTION,
                                                            );
                                                            let col = if can_seek_pin {
                                                                theme.ink
                                                            } else {
                                                                theme.dim
                                                            };
                                                            let label_resp = ui
                                                                .with_layout(
                                                                    egui::Layout::left_to_right(
                                                                        egui::Align::Center,
                                                                    ),
                                                                    |ui| {
                                                                        ui.set_max_width(text_w);
                                                                        ui.add(
                                                                            egui::Label::new(
                                                                                style::cap(
                                                                                    disp, col,
                                                                                ),
                                                                            )
                                                                            .truncate()
                                                                            .sense(
                                                                                if can_seek_pin {
                                                                                    Sense::click()
                                                                                } else {
                                                                                    Sense::hover()
                                                                                },
                                                                            ),
                                                                        )
                                                                    },
                                                                )
                                                                .inner;
                                                            if can_seek_pin {
                                                                if label_resp
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::PointingHand,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    if let Some(target_line) =
                                                                        matched_idx.and_then(|i| {
                                                                            self.lyrics.get(i)
                                                                        })
                                                                    {
                                                                        seek = Some(
                                                                            noktah_core::lrc::seek_target_ms(
                                                                                target_line.time,
                                                                                eff_offset_ms,
                                                                            ),
                                                                        );
                                                                    }
                                                                }
                                                            } else {
                                                                label_resp.on_hover_text(
                                                                    noktah_core::i18n::t(
                                                                        lang,
                                                                        "music.pin_unavailable",
                                                                    ),
                                                                );
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    });
                            }
                        });
                    });
            }
        }

        if toggle_lyrics_full {
            if !self.settings.lyrics_enabled {
                self.settings.lyrics_enabled = true;
                self.settings.lyrics_full = true;
                self.touch_settings();
                if self.media.active {
                    let track = format!("{}|{}", self.media.title, self.media.artist);
                    if self.lyrics_for != track || self.lyrics.is_empty() {
                        self.lyrics_for = track.clone();
                        self.lyrics_status = LyricsStatus::Searching;
                        self.lyrics_provider.clear();
                        self.lyrics_synced = false;
                        let req = self.build_lyrics_request(track);
                        let _ = self.lyrics_client.tx.send(req);
                    }
                }
            } else {
                self.settings.lyrics_full = !self.settings.lyrics_full;
                self.touch_settings();
            }
            ui.ctx().request_repaint();
        }
        if toggle_menu {
            self.music_menu_open = !self.music_menu_open;
            if self.music_menu_open {
                self.music_pins_open = false;
            }
            ui.ctx().request_repaint();
        }
        if toggle_pins {
            self.music_pins_open = !self.music_pins_open;
            if self.music_pins_open {
                self.music_menu_open = false;
            }
            ui.ctx().request_repaint();
        }
        if let Some(delta) = offset_delta {
            self.set_track_offset_ms(eff_offset_ms + delta);
            ui.ctx().request_repaint();
        }
        if reset_offset {
            self.reset_track_offset_ms();
            ui.ctx().request_repaint();
        }
        if let Some(src) = new_source {
            self.set_track_lyric_source(src);
            ui.ctx().request_repaint();
        }
        if do_import_lrc {
            let trimmed = self.local_lrc_path_input.trim().to_string();
            if !trimmed.is_empty() {
                let _ = self.import_local_lrc_from_path(std::path::Path::new(&trimmed));
                ui.ctx().request_repaint();
            }
        }
        if let Some(allow) = new_allow_remote {
            self.set_local_remote_enrich(allow);
            ui.ctx().request_repaint();
        }
        if let Some(idx) = toggle_pin_idx {
            if let Some(line) = self.lyrics.get(idx).cloned() {
                self.toggle_pin_lyric(&line);
                ui.ctx().request_repaint();
            }
        }
        if let Some(idx) = unpin_idx {
            self.unpin_lyric(idx);
            ui.ctx().request_repaint();
        }

        if toggle_romaji {
            self.settings.lyrics_romaji = !self.settings.lyrics_romaji;
            self.touch_settings();
            self.refresh_lyrics_enrichment();
            ui.ctx().request_repaint();
        }
        if toggle_translate {
            self.settings.lyrics_translate = !self.settings.lyrics_translate;
            self.touch_settings();
            self.refresh_lyrics_enrichment();
            ui.ctx().request_repaint();
        }

        if let Some(target) = seek {
            self.lyric_manual_at = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(std::time::Instant::now);
            self.request_seek(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyric_sub_size_scales_and_clamps_cleanly() {
        assert!((lyric_sub_size(13.5) - (13.5 * 0.78)).abs() < 0.01);
        assert!(lyric_sub_size(11.0) >= 9.5);
        assert!((lyric_sub_size(20.0) - 15.0).abs() < 0.01);
        assert!((lyric_sub_size(f32::NAN) - lyric_sub_size(LYRIC_SIZE)).abs() < 0.01);
    }

    #[test]
    fn lyric_stacked_slot_h_preserves_base_when_no_sub_lines() {
        assert_eq!(lyric_stacked_slot_h(22.0, &[]), lyric_slot_h(22.0));
        assert_eq!(
            lyric_stacked_slot_h(22.0, &[14.0, 15.0]),
            22.0 + 14.0 + 15.0 + 2.0 * LYRIC_SUB_GAP + LYRIC_TEXT_SLACK
        );
    }
}
