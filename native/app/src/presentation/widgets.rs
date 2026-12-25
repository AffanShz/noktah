//! Komponen kecil yang digambar sendiri, mengikuti bentuk di prototipe.
//!
//! Semua angka spasi, ukuran huruf, dan radius datang dari `crate::presentation::style`.
//! Jangan menulis angka mentah di sini — itulah yang dulu membuat panel
//! terlihat tidak rata.

use crate::presentation::icons::{self, Icon};
use crate::presentation::style::{
    self, R_CARD, R_CONTROL, R_PILL, S1, S2, S3, T_BODY, T_MICRO,
};
use crate::presentation::theme::Theme;
use eframe::egui::{self, Color32, Rect, Rounding, Stroke};

/// Saklar 36×20 dengan kenop yang meluncur.
///
/// Ukuran sengaja tetap: ini kontrol yang paling sering disentuh, dan
/// mengecilkannya mengikuti skala tipografi hanya membuatnya sulit diklik.
pub fn toggle(ui: &mut egui::Ui, value: &mut bool, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    let clicked = resp.clicked();
    if clicked {
        *value = !*value;
    }

    let nyala = *value;
    let track = if nyala {
        Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 200)
    } else {
        Color32::from_white_alpha(36)
    };

    ui.painter().rect_filled(rect, Rounding::same(R_PILL), track);

    let r = 7.0;
    let cx = if nyala {
        rect.right() - 3.0 - r
    } else {
        rect.left() + 3.0 + r
    };
    ui.painter().circle_filled(
        egui::pos2(cx, rect.center().y),
        r,
        if nyala {
            Color32::WHITE
        } else {
            Color32::from_white_alpha(220)
        },
    );

    clicked
}

/// Judul bagian di dalam panel setelan.
///
/// Dulu: HURUF KAPITAL SEMUA ukuran 9,5 dengan garis pemisah di bawahnya.
/// Kapital semua memperlambat membaca, dan garis itu menambah satu elemen
/// visual untuk setiap bagian — padahal jarak sudah cukup memisahkan.
/// Sekarang: teks biasa yang lebih tebal, tanpa garis.
pub fn section(ui: &mut egui::Ui, judul: &str, _theme: &Theme) {
    ui.add_space(S2);
    ui.label(
        egui::RichText::new(judul)
            .size(11.5)
            .color(Color32::from_rgb(142, 142, 147)),
    );
    ui.add_space(S1);
}

/// Kontainer kartu setelan modern (dark rounded card).
pub fn card_group(ui: &mut egui::Ui, isi: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(Color32::from_rgb(37, 37, 41))
        .rounding(Rounding::same(style::R_GROUP))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(10)))
        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            isi(ui);
        });
    ui.add_space(S2);
}

/// Garis pemisah halus antar baris di dalam kartu.
pub fn card_divider(ui: &mut egui::Ui) {
    ui.add_space(S2);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, Color32::from_white_alpha(26)),
    );
    ui.add_space(S2);
}

/// Baris label + kontrol di kanan.
pub fn row(ui: &mut egui::Ui, label: &str, theme: &Theme, isi: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.label(style::text(label, theme.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            isi(ui);
        });
    });
}

/// Baris label + keterangan kecil di bawahnya, kontrol di kanan.
///
/// Judul memakai warna `ink` (bukan `dim`) supaya hierarki datang dari
/// kontras, bukan dari ukuran — aturan Apple: bangun hierarki dari bobot,
/// ukuran, dan warna sebagai satu set.
pub fn row_desc(
    ui: &mut egui::Ui,
    label: &str,
    ket: &str,
    theme: &Theme,
    isi: impl FnOnce(&mut egui::Ui),
) {
    let row_id = ui.next_auto_id().with(label);
    let avail_w = ui.available_width();
    let min_left_w = 150.0_f32.min(avail_w);
    let max_ctrl_w = (avail_w - min_left_w - S3).max(36.0);
    let cached_ctrl_w = ui.ctx().data(|d| d.get_temp::<f32>(row_id));
    let reserve_w = cached_ctrl_w
        .unwrap_or_else(|| (avail_w * 0.50).clamp(36.0, 200.0_f32.min(max_ctrl_w)))
        .min(max_ctrl_w);
    let left_max_w = (avail_w - reserve_w - S3).max(min_left_w);

    let mut ctrl_w = 0.0_f32;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(left_max_w);
            ui.label(style::text(label, theme.ink));
            if !ket.is_empty() {
                ui.label(style::cap(ket, theme.faint));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            isi(ui);
            ctrl_w = ui.min_rect().width();
        });
    });

    if ctrl_w > 0.0 && cached_ctrl_w.map(|c| (c - ctrl_w).abs() > 0.5).unwrap_or(true) {
        ui.ctx().data_mut(|d| d.insert_temp(row_id, ctrl_w));
        ui.ctx().request_repaint();
    }
}

/// Bulatan warna untuk memilih aksen.
pub fn swatch(ui: &mut egui::Ui, warna: Color32, dipilih: bool, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
    let r = 8.0;
    ui.painter().circle_filled(rect.center(), r, warna);
    if dipilih {
        ui.painter()
            .circle_stroke(rect.center(), r + 3.0, egui::Stroke::new(1.5_f32, theme.ink));
    } else if resp.hovered() {
        ui.painter()
            .circle_stroke(rect.center(), r + 3.0, egui::Stroke::new(1.0_f32, theme.dim));
    }
    resp.clicked()
}

/// Tombol kecil bergaya kaca.
pub fn chip_button(ui: &mut egui::Ui, label: &str, aktif: bool, theme: &Theme) -> bool {
    let teks = egui::RichText::new(label)
        .size(T_BODY)
        .color(if aktif { theme.ink } else { theme.dim });

    let tombol = egui::Button::new(teks)
        .fill(if aktif {
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                80,
            )
        } else {
            Color32::from_white_alpha(22)
        })
        .rounding(Rounding::same(R_CONTROL))
        .stroke(egui::Stroke::NONE);

    ui.add(tombol).clicked()
}

/// Chip ringkas untuk pengalih di header halaman (Fokus, Tugas, Sistem).
///
/// Lebih kecil dari [`chip_button`] supaya tidak menyentuh garis pemisah
/// `page_header` yang hanya setinggi 20 px.
pub fn header_chip(ui: &mut egui::Ui, label: &str, aktif: bool, theme: &Theme) -> bool {
    let teks = egui::RichText::new(label)
        .size(T_MICRO)
        .color(if aktif { theme.ink } else { theme.dim });
    let isi = if aktif {
        Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 85)
    } else {
        Color32::from_white_alpha(18)
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(S2, 1.0);
        ui.add(
            egui::Button::new(teks)
                .fill(isi)
                .stroke(egui::Stroke::NONE)
                .rounding(Rounding::same(style::R_SMALL))
                .min_size(egui::vec2(34.0, 16.0)),
        )
        .clicked()
    })
    .inner
}

/// Teks petunjuk `TextEdit` yang terbaca di atas `theme.surface`.
///
/// Warna bawaan egui hampir sama dengan abu-abu permukaan kolom input. Tetap lebih
/// redup dari `theme.dim` supaya tidak disangka isi yang sudah terisi.
pub fn hint(teks: impl Into<String>, theme: &Theme) -> egui::RichText {
    egui::RichText::new(teks).color(hint_color(theme))
}

/// Warna [`hint`].
pub fn hint_color(theme: &Theme) -> Color32 {
    theme.dim.gamma_multiply(0.62)
}

/// Letak tooltip ringkas terhadap elemennya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipSide {
    /// Sebaris dengan elemen, di sebelah kiri titik jangkar.
    Left,
    /// Sebaris dengan elemen, di sebelah kanan titik jangkar.
    Right,
    /// Di bawah elemen, tepi kanannya di titik jangkar.
    Below,
    /// Di atas elemen, tepi kirinya di titik jangkar.
    Above,
}

/// Tooltip ringkas satu baris yang tidak menutupi isi di bawah elemen.
///
/// `jangkar_x` = tepi kelompok tombol yang menjadi patokan, supaya tooltip
/// tidak menimpa tombol tetangga.
pub fn tip(
    resp: egui::Response,
    teks: &str,
    sisi: TipSide,
    jangkar_x: f32,
    theme: &Theme,
) -> egui::Response {
    if resp.hovered() {
        let r = resp.rect;
        let (pivot, pos) = match sisi {
            TipSide::Left => (
                egui::Align2::RIGHT_CENTER,
                egui::pos2(jangkar_x - S1, r.center().y),
            ),
            TipSide::Right => (
                egui::Align2::LEFT_CENTER,
                egui::pos2(jangkar_x + S1, r.center().y),
            ),
            TipSide::Below => (egui::Align2::RIGHT_TOP, egui::pos2(jangkar_x, r.bottom() + S1)),
            TipSide::Above => (egui::Align2::LEFT_BOTTOM, egui::pos2(jangkar_x, r.top() - 2.0)),
        };
        egui::Area::new(resp.id.with("tip"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .pivot(pivot)
            .fixed_pos(pos)
            .show(&resp.ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(34, 35, 41))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(teks).size(T_MICRO).color(theme.ink),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend)
                            .selectable(false),
                        );
                    });
            });
    }
    resp
}

/// Tombol bulat bergaya kaca, dipakai untuk kontrol pemutar.
#[allow(dead_code)]
pub fn circle_button(
    ui: &mut egui::Ui,
    glyph: &str,
    diameter: f32,
    utama: bool,
    theme: &Theme,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::click());
    let hover = resp.hovered();
    let tekan = resp.is_pointer_button_down_on();

    // Press scaling 0.90x kenyal ala Mochy / Apple
    let d = if tekan {
        diameter * 0.90
    } else if hover {
        diameter * 1.05
    } else {
        diameter
    };

    let fill = if utama {
        if hover {
            Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 220)
        } else {
            Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 160)
        }
    } else if hover {
        Color32::from_white_alpha(45)
    } else {
        Color32::from_white_alpha(24)
    };

    let center = rect.center();

    // Pendar aksen halus saat hover tombol
    if hover {
        ui.painter().circle_filled(center, diameter * 0.65, theme.accent_soft);
    }

    ui.painter().circle_filled(center, d / 2.0, fill);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(d * 0.38),
        theme.ink,
    );

    resp.clicked()
}

/// Tombol kontrol media bergaya Spotify dengan ikon vektor dan efek hover/tekan tactile.
#[allow(dead_code)]
pub fn spotify_media_button(
    ui: &mut egui::Ui,
    icon: Icon,
    diameter: f32,
    utama: bool,
    _theme: &Theme,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::click());
    let hover = resp.hovered();
    let tekan = resp.is_pointer_button_down_on();

    let scale = if tekan {
        0.91
    } else if hover {
        1.06
    } else {
        1.0
    };
    let d = diameter * scale;
    let center = rect.center();

    if utama {
        // Tombol Play/Pause utama ala Spotify:
        // Lingkaran putih terang solid dengan ikon hitam pekat kontras tinggi di tengah
        let bg_color = if hover {
            Color32::WHITE
        } else {
            Color32::from_rgb(245, 245, 245)
        };
        let icon_color = Color32::from_rgb(18, 18, 18);

        if hover {
            ui.painter().circle_filled(
                center,
                diameter * 0.70,
                Color32::from_white_alpha(35),
            );
        }

        ui.painter().circle_filled(center, d / 2.0, bg_color);
        let icon_size = (d * 0.44).round();
        let icon_rect = icons::square_rect(center, icon_size);
        icons::draw(ui.painter(), icon, icon_rect, icon_color, 2.0);
    } else {
        // Tombol sekunder (Prev, Next): ikon warna dim/abu-abu terang, menyala putih saat hover
        if hover {
            ui.painter().circle_filled(
                center,
                d / 2.0,
                Color32::from_white_alpha(30),
            );
        }

        let icon_color = if hover {
            Color32::WHITE
        } else {
            Color32::from_rgb(175, 175, 180)
        };
        let icon_size = (d * 0.48).round();
        let icon_rect = icons::square_rect(center, icon_size);
        icons::draw(ui.painter(), icon, icon_rect, icon_color, 1.8);
    }

    resp.clicked()
}

/// Tombol ikon polos (tanpa latar) untuk tombol tutup dan aksi header.
#[allow(dead_code)]
pub fn icon_hit(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    theme: &Theme,
    aktif: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hover = resp.hovered();

    if hover {
        ui.painter().rect_filled(
            rect,
            Rounding::same(R_CONTROL),
            Color32::from_white_alpha(26),
        );
    }

    let warna = if aktif || hover { theme.ink } else { theme.dim };
    let glyph = icons::square_rect(rect.center(), size * 0.62);
    icons::draw(ui.painter(), icon, glyph, warna, 1.5);

    resp.clicked()
}

/// Satu tab di bilah header: tombol ikon bersih berukuran 28×28 px tanpa tag teks keterangan.
#[allow(dead_code)]
pub fn tab_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    aktif: bool,
    badge: u32,
    theme: &Theme,
) -> bool {
    let size = 28.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hover = resp.hovered();

    let bg = if aktif {
        theme.accent_soft
    } else if hover {
        Color32::from_white_alpha(26)
    } else {
        Color32::TRANSPARENT
    };
    if bg.a() > 0 {
        ui.painter().rect_filled(rect, Rounding::same(R_CONTROL), bg);
    }

    let warna = if aktif {
        theme.accent
    } else if hover {
        theme.ink
    } else {
        theme.dim
    };

    let glyph = icons::square_rect(rect.center(), 16.0);
    icons::draw(ui.painter(), icon, glyph, warna, 1.7);

    // Badge angka kecil di pojok kanan atas ikon jika ada
    if badge > 0 {
        let teks = badge.min(99).to_string();
        let font = egui::FontId::proportional(T_MICRO);
        let g = ui.painter().layout_no_wrap(teks, font, theme.on_accent);
        let bw = (g.size().x + 6.0).max(12.0);
        let c = egui::pos2(rect.right() - 3.0, rect.top() + 5.0);
        let pill = egui::Rect::from_center_size(c, egui::vec2(bw, 11.0));
        ui.painter()
            .rect_filled(pill, Rounding::same(R_PILL), theme.accent);
        ui.painter().galley(
            egui::pos2(
                pill.center().x - g.size().x / 2.0,
                pill.center().y - g.size().y / 2.0,
            ),
            g,
            theme.on_accent,
        );
    }

    let _ = label; // Tag teks keterangan dihilangkan dari tampilan menu

    resp.clicked()
}


/// Pil filter (Semua / Aktif / Selesai) dengan latar aksen saat aktif.
#[allow(dead_code)]
pub fn pill(ui: &mut egui::Ui, label: &str, aktif: bool, theme: &Theme) -> bool {
    let font = egui::FontId::proportional(T_BODY);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, theme.ink);
    let w = g.size().x + 22.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
    let hover = resp.hovered();

    if aktif {
        ui.painter()
            .rect_filled(rect, Rounding::same(R_PILL), theme.accent_soft);
        ui.painter().rect_stroke(
            rect,
            Rounding::same(R_PILL),
            egui::Stroke::new(1.0_f32, theme.accent),
        );
    } else {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(R_PILL),
            egui::Stroke::new(
                1.0_f32,
                if hover {
                    Color32::from_white_alpha(46)
                } else {
                    theme.stroke
                },
            ),
        );
    }

    let warna = if aktif {
        theme.accent
    } else if hover {
        theme.ink
    } else {
        theme.dim
    };
    ui.painter().galley(
        egui::pos2(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        warna,
    );

    resp.clicked()
}

/// Tombol terisi aksen penuh, dipakai untuk aksi utama (mis. "Tambah").
#[allow(dead_code)]
pub fn solid_button(ui: &mut egui::Ui, label: &str, theme: &Theme) -> bool {
    let font = egui::FontId::proportional(T_BODY);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, theme.ink);
    let w = g.size().x + 26.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
    let hover = resp.hovered();

    ui.painter().rect_filled(
        rect,
        Rounding::same(R_CONTROL),
        if hover {
            theme.accent
        } else {
            theme.accent_soft
        },
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(R_CONTROL),
        egui::Stroke::new(1.0_f32, theme.accent),
    );

    let warna = if hover { theme.on_accent } else { theme.accent };
    ui.painter().galley(
        egui::pos2(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        warna,
    );

    resp.clicked()
}

/// Tombol utama berikon (mis. "Mulai" di tab Fokus).
#[allow(dead_code)]
pub fn primary_button(ui: &mut egui::Ui, icon: Icon, label: &str, theme: &Theme) -> bool {
    let font = egui::FontId::proportional(T_BODY);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, theme.ink);
    let w = g.size().x + 56.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 38.0), egui::Sense::click());
    let hover = resp.hovered();

    let bg = if hover { theme.accent } else { theme.accent_soft };
    ui.painter().rect_filled(rect, Rounding::same(R_CARD), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(R_CARD),
        egui::Stroke::new(1.0_f32, theme.accent),
    );

    let warna = if hover { theme.on_accent } else { theme.accent };

    let glyph_rect = icons::square_rect(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        14.0,
    );
    icons::draw(ui.painter(), icon, glyph_rect, warna, 1.8);

    ui.painter().galley(
        egui::pos2(
            rect.left() + 36.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        warna,
    );

    resp.clicked()
}

/// Tombol sekunder bergaris (mis. "Ulang" di tab Fokus).
#[allow(dead_code)]
pub fn ghost_button(ui: &mut egui::Ui, icon: Icon, label: &str, theme: &Theme) -> bool {
    let font = egui::FontId::proportional(T_BODY);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, theme.dim);
    let w = g.size().x + 52.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 38.0), egui::Sense::click());
    let hover = resp.hovered();

    ui.painter().rect_filled(
        rect,
        Rounding::same(R_CARD),
        if hover {
            Color32::from_white_alpha(30)
        } else {
            theme.surface
        },
    );

    let warna = if hover { theme.ink } else { theme.dim };
    let glyph_rect = icons::square_rect(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        14.0,
    );
    icons::draw(ui.painter(), icon, glyph_rect, warna, 1.8);

    ui.painter().galley(
        egui::pos2(
            rect.left() + 34.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        warna,
    );

    resp.clicked()
}

/// Menggambar ikon garis ke `rect` dengan warna dan ketebalan tertentu.
pub fn glyph(painter: &egui::Painter, icon: Icon, rect: egui::Rect, warna: Color32, tebal: f32) {
    icons::draw(painter, icon, rect, warna, tebal);
}

/// Segmented control (`.seg` di prototipe): wadah abu-abu dengan segmen yang
/// dipilih berwarna terang.
///
/// Mengembalikan indeks segmen yang baru diklik, atau `None`.
pub fn segmented(
    ui: &mut egui::Ui,
    pilihan: &[(&str, bool)],
    theme: &Theme,
) -> Option<usize> {
    let font = egui::FontId::proportional(style::T_SUBTITLE);
    const PAD_X: f32 = 13.0;
    const H: f32 = 30.0;

    // Ukur dulu: lebar tiap segmen mengikuti teksnya.
    let lebar: Vec<f32> = pilihan
        .iter()
        .map(|(label, _)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), theme.ink)
                .size()
                .x
                + PAD_X * 2.0
        })
        .collect();
    let total: f32 = lebar.iter().sum::<f32>() + 4.0;

    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, H), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::same(10.0), theme.surface);

    let mut hasil = None;
    let mut x = rect.left() + 2.0;
    for (i, (label, aktif)) in pilihan.iter().enumerate() {
        let w = lebar[i];
        let seg = egui::Rect::from_min_size(
            egui::pos2(x, rect.top() + 2.0),
            egui::vec2(w, H - 4.0),
        );
        let resp = ui.interact(seg, egui::Id::new("seg").with(i).with(label), egui::Sense::click());

        if *aktif {
            // `.seg button[aria-pressed=true]{background:rgba(255,255,255,.2)}`
            ui.painter()
                .rect_filled(seg, Rounding::same(8.0), Color32::from_white_alpha(51));
        } else if resp.hovered() {
            ui.painter().rect_filled(
                seg,
                Rounding::same(8.0),
                Color32::from_white_alpha(26),
            );
        }

        let g = ui.painter().layout_no_wrap(
            (*label).to_owned(),
            font.clone(),
            if *aktif { theme.ink } else { theme.dim },
        );
        ui.painter().galley(
            egui::pos2(
                seg.center().x - g.size().x / 2.0,
                seg.center().y - g.size().y / 2.0,
            ),
            g,
            if *aktif { theme.ink } else { theme.dim },
        );

        if resp.clicked() {
            hasil = Some(i);
        }
        x += w;
    }

    hasil
}

/// Tombol pil (`.pill` di prototipe): tinggi 36, radius penuh.
///
/// `utama = true` memberi latar aksen penuh — satu-satunya tombol berwarna
/// di halaman, jadi aksi utama selalu terbaca tanpa label tambahan.
pub fn pill_button(ui: &mut egui::Ui, label: &str, utama: bool, theme: &Theme) -> bool {
    let font = egui::FontId::proportional(style::T_BODY);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, theme.ink);
    let w = (g.size().x + 24.0).max(if utama { 72.0 } else { 54.0 });
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::click());
    let hover = resp.hovered();
    let tekan = resp.is_pointer_button_down_on();

    let d = if tekan { 0.95 } else { 1.0 };
    let r = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width() * d, rect.height() * d),
    );

    if utama {
        ui.painter().rect_filled(
            r,
            Rounding::same(14.0),
            if hover { theme.rim } else { theme.accent },
        );
    } else if hover {
        ui.painter()
            .rect_filled(r, Rounding::same(14.0), theme.fill2);
    } else {
        ui.painter()
            .rect_filled(r, Rounding::same(14.0), theme.surface);
    }

    let warna = if utama { theme.on_accent } else { theme.ink };
    ui.painter().galley(
        egui::pos2(
            r.center().x - g.size().x / 2.0,
            r.center().y - g.size().y / 2.0,
        ),
        g,
        warna,
    );

    resp.clicked()
}

/// Tombol ikon bulat (`.ib` di prototipe): latar transparan, muncul saat
/// hover, mengecil 0.9× saat ditekan.
///
/// `aktif` memberi keadaan menyala — latar `accent-soft` dan ikon berwarna
/// aksen, sama seperti `.ib.on`.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, aktif: bool, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hover = resp.hovered();
    let tekan = resp.is_pointer_button_down_on();

    // `.ib:active{transform:scale(.9)}`
    let d = if tekan { size * 0.90 } else { size };

    let bg = if aktif {
        theme.accent_soft
    } else if hover {
        theme.surface
    } else {
        Color32::TRANSPARENT
    };
    if bg.a() > 0 {
        ui.painter()
            .circle_filled(rect.center(), d / 2.0, bg);
    }

    let warna = if aktif { theme.accent } else { theme.ink };
    let glyph_d = (d * 0.50).round();
    icons::draw(
        ui.painter(),
        icon,
        icons::square_rect(rect.center(), glyph_d),
        warna,
        1.7,
    );

    resp.clicked()
}

/// Tombol putar utama (`.ib.play`): lingkaran putih penuh dengan ikon hitam.
///
/// Ini satu-satunya elemen putih solid di panel; prototipe memakainya sebagai
/// titik fokus baris transport, jadi ukurannya lebih besar dari tombol lain.
pub fn play_button(ui: &mut egui::Ui, icon: Icon, size: f32, _theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hover = resp.hovered();
    let tekan = resp.is_pointer_button_down_on();

    let d = if tekan {
        size * 0.94
    } else if hover {
        size * 1.06
    } else {
        size
    };

    ui.painter().circle_filled(rect.center(), d / 2.0, Color32::WHITE);
    icons::draw(
        ui.painter(),
        icon,
        icons::square_rect(rect.center(), (d * 0.44).round()),
        Color32::BLACK,
        1.8,
    );

    resp.clicked()
}

/// Headline untuk kartu surface besar — angka satu baris yang jadi alasan
/// halaman ini ada (stat Metrik sistem, sisa waktu Pomodoro, hitungan air).
#[allow(dead_code)]
pub fn card_headline(s: impl Into<String>, color: egui::Color32) -> egui::RichText {
    style::card_headline(s, color)
}

/// Tombol lebar penuh dengan ikon di kiri dan label di tengah.
#[allow(dead_code)]
pub fn wide_button(ui: &mut egui::Ui, icon: Icon, label: &str, theme: &Theme) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 40.0), egui::Sense::click());
    let hover = resp.hovered();

    let bg = if hover {
        theme.accent
    } else {
        theme.accent_soft
    };
    ui.painter().rect_filled(rect, Rounding::same(R_CARD), bg);

    // Saat hover, tombol terisi penuh warna aksen — warnanya mengikuti
    // luminans aksen, jadi tetap terbaca walau cover lagunya gelap.
    let warna = if hover { theme.on_accent } else { theme.accent };
    let glyph_rect = icons::square_rect(egui::pos2(rect.left() + 20.0, rect.center().y), 15.0);
    icons::draw(ui.painter(), icon, glyph_rect, warna, 1.7);

    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(T_BODY),
        warna,
    );

    resp.clicked()
}

/// Menampilkan waktu mm:ss dengan animasi rolling digit mekanis untuk detik yang berganti (Odometer effect ala Mochy).
#[allow(dead_code)]
pub fn odometer_time(
    ui: &mut egui::Ui,
    time_s: f32,
    size: f32,
    color: egui::Color32,
) {
    let font_id = egui::FontId::monospace(size);
    let char_w = size * 0.60;
    let char_h = size * 1.25;

    let time_i = time_s.max(0.0) as i64;
    let mins = (time_i / 60).min(99);
    let secs = time_i % 60;
    let text = format!("{:02}:{:02}", mins, secs);

    // Hitung fase pergantian detik (150ms terakhir dari detik berjalan)
    let frac_sec = time_s.fract();
    let roll_t = if frac_sec > 0.85 {
        let t = (frac_sec - 0.85) / 0.15;
        // Cubic smooth-step
        t * t * (3.0 - 2.0 * t)
    } else {
        0.0
    };

    let total_w = char_w * 5.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, char_h), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);

    for (i, c) in text.chars().enumerate() {
        let x = rect.left() + i as f32 * char_w + char_w / 2.0;
        let cy = rect.center().y;

        // Digit detik satuan (indeks 4) berputar rolling ke digit berikutnya
        if i == 4 && roll_t > 0.0 {
            let next_digit = ((secs + 1) % 10) as u8;
            let next_char = (b'0' + next_digit) as char;

            // Digit lama bergeser ke atas dan memudar
            let y_old = cy - roll_t * char_h;
            let alpha_old = ((1.0 - roll_t) * 255.0) as u8;
            painter.text(
                egui::pos2(x, y_old),
                egui::Align2::CENTER_CENTER,
                c.to_string(),
                font_id.clone(),
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha_old),
            );

            // Digit baru meluncur dari bawah dan menguat
            let y_new = cy + (1.0 - roll_t) * char_h;
            let alpha_new = (roll_t * 255.0) as u8;
            painter.text(
                egui::pos2(x, y_new),
                egui::Align2::CENTER_CENTER,
                next_char.to_string(),
                font_id.clone(),
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha_new),
            );
        } else {
            painter.text(
                egui::pos2(x, cy),
                egui::Align2::CENTER_CENTER,
                c.to_string(),
                font_id.clone(),
                color,
            );
        }
    }
}

/* ------------------------------------------------------- primitif halaman */

/// Kepala halaman notch: sabuk tipis berisi judul di kiri dan isi bebas di
/// kanan, dipisah garis rambut.
///
/// Semua halaman memakai ini supaya judul selalu berada di ketinggian yang
/// sama. Sebelumnya Music tidak punya judul, Tugas memakai huruf kapital
/// semua, dan Pomodoro memakai ukuran lain — tiga perlakuan untuk peran yang
/// sebenarnya satu. Pengguna tidak bisa membedakan "ini halaman lain" dari
/// "ini bagian lain", dan itu akar dari panel yang terasa acak.
///
/// Mengembalikan tinggi yang dipakai, supaya pemanggil bisa mengurangkan
/// sisa ruang untuk isi.
pub fn page_header(
    ui: &mut egui::Ui,
    judul: &str,
    theme: &Theme,
    kanan: impl FnOnce(&mut egui::Ui),
) -> f32 {
    const TINGGI: f32 = 20.0;

    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), TINGGI), egui::Sense::hover());

    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        judul,
        egui::FontId::proportional(T_MICRO),
        theme.faint,
    );

    // Isi kanan memakai anak UI sendiri supaya bisa memuat chip/tombol tanpa
    // memaksa setiap halaman menghitung lebar sendiri.
    let kanan_w = rect.width() * 0.55;
    let mut kanan_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(
                egui::pos2(rect.right() - kanan_w, rect.top()),
                egui::vec2(kanan_w, TINGGI),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    kanan(&mut kanan_ui);

    ui.add_space(S1);
    ui.painter().line_segment(
        [egui::pos2(rect.left(), rect.bottom() + 2.0), egui::pos2(rect.right(), rect.bottom() + 2.0)],
        egui::Stroke::new(1.0_f32, theme.stroke),
    );
    ui.add_space(S2);

    TINGGI + S1 + S2 + 3.0
}

/// Kartu metrik (`.tile` di prototipe): label kecil, angka besar berwarna
/// aksen, dan sparkline area di dasar kartu.
///
/// Sparkline digambar di dalam kartu, bukan sebagai grafik terpisah — ia
/// berfungsi sebagai latar yang menunjukkan arah perubahan, bukan sebagai
/// grafik yang dibaca nilainya.
#[allow(clippy::too_many_arguments)]
pub fn spark_tile(
    ui: &mut egui::Ui,
    lebar: f32,
    tinggi: f32,
    label: &str,
    nilai: &str,
    satuan: Option<&str>,
    data: &[f32],
    min: f32,
    max: f32,
    warna: Color32,
    theme: &Theme,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(lebar, tinggi), egui::Sense::hover());
    let radius = Rounding::same(R_CARD);
    ui.painter().rect_filled(rect, radius, theme.surface);

    // Isi kartu dipotong ke bentuknya sendiri supaya teks/sparkline tidak
    // menembus batas kartu.
    let dalam = ui.painter().with_clip_rect(rect);
    let pad_x = style::CARD_PAD;
    let pad_y = style::S2;
    let kiri = rect.left() + pad_x;
    let avail_w = (lebar - pad_x * 2.0).max(20.0);

    // Hitung ukuran label & angka+satuan lebih dulu agar sparkline latar bisa
    // ditempatkan di bawah angka tanpa bersinggungan dengan teks.
    let label_disp = ellipsis_sized(ui, label, avail_w, style::T_CAPTION);
    let label_galley = dalam.layout_no_wrap(
        label_disp,
        egui::FontId::proportional(style::T_CAPTION),
        theme.dim,
    );
    let label_y = rect.top() + pad_y;
    let nilai_y = label_y + label_galley.size().y;

    let gap_val_unit = if satuan.is_some() { 3.0 } else { 0.0 };
    let mut val_size = style::T_STAT.min(20.0);
    let mut unit_size = style::T_CAPTION;
    let (nilai_galley, satuan_galley) = loop {
        let ng = dalam.layout_no_wrap(
            nilai.to_owned(),
            egui::FontId::proportional(val_size),
            theme.ink,
        );
        let sg = satuan.map(|s| {
            dalam.layout_no_wrap(
                s.to_owned(),
                egui::FontId::proportional(unit_size),
                theme.dim,
            )
        });
        let total_w = ng.size().x + sg.as_ref().map_or(0.0, |g| gap_val_unit + g.size().x);
        if total_w <= avail_w || (val_size <= 10.5 && unit_size <= 8.5) {
            break (ng, sg);
        }
        if val_size > 11.5 {
            val_size = (val_size - 1.0).max(11.5);
        } else {
            val_size = (val_size - 0.5).max(10.5);
            unit_size = (unit_size - 0.5).max(8.5);
        }
    };
    let nilai_bottom = nilai_y + nilai_galley.size().y;

    // ---- Sparkline latar tipis di dasar kartu (digambar lebih dulu) ----
    // Inset horizontal mengikuti `pad_x` (12 px) dan bawah `S1` (4 px) agar
    // tetap berada di dalam sudut membulat `R_CARD = 20`.
    if data.len() > 1 {
        let plot_bottom = rect.bottom() - style::S1;
        let max_plot_h = (tinggi * 0.42).max(12.0);
        let min_top = (nilai_bottom + 2.0).min((plot_bottom - 8.0).max(rect.top() + pad_y));
        let plot_top = (plot_bottom - max_plot_h).max(min_top);
        if plot_bottom > plot_top + 2.0 {
            let plot = Rect::from_min_max(
                egui::pos2(rect.left() + pad_x, plot_top),
                egui::pos2(rect.right() - pad_x, plot_bottom),
            );
            let span = (max - min).max(0.001);
            let step = plot.width() / (data.len() - 1) as f32;

            let titik: Vec<egui::Pos2> = data
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let t = ((v - min) / span).clamp(0.0, 1.0);
                    egui::pos2(
                        plot.left() + i as f32 * step,
                        plot.bottom() - t * (plot.height() - 2.0) - 1.0,
                    )
                })
                .collect();

            // Isi alpha rendah + garis redup supaya angka di atasnya tetap jelas.
            let fill_col = Color32::from_rgba_unmultiplied(warna.r(), warna.g(), warna.b(), 20);
            let mut mesh = egui::Mesh::default();
            for w in titik.windows(2) {
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(w[0], fill_col);
                mesh.colored_vertex(w[1], fill_col);
                mesh.colored_vertex(egui::pos2(w[1].x, plot.bottom()), fill_col);
                mesh.colored_vertex(egui::pos2(w[0].x, plot.bottom()), fill_col);
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
            dalam.add(egui::Shape::mesh(mesh));

            let line_col = Color32::from_rgba_unmultiplied(warna.r(), warna.g(), warna.b(), 95);
            dalam.add(egui::Shape::line(titik, Stroke::new(1.2_f32, line_col)));
        }
    }

    // ---- Label, angka utama (`theme.ink`), dan satuan digambar di atas ----
    dalam.galley(egui::pos2(kiri, label_y), label_galley, theme.dim);

    let nilai_w = nilai_galley.size().x;
    let nilai_h = nilai_galley.size().y;
    dalam.galley(egui::pos2(kiri, nilai_y), nilai_galley, theme.ink);

    if let Some(sg) = satuan_galley {
        let sy = nilai_y + (nilai_h - sg.size().y - 1.5).max(0.0);
        dalam.galley(egui::pos2(kiri + nilai_w + gap_val_unit, sy), sg, theme.dim);
    }
}

/// Satuan angka besar dengan label kecil di bawahnya.
///
/// Dipakai Metrik sistem, sisa waktu Pomodoro, dan hitungan air. Satu bentuk
/// untuk satu peran: "satu angka yang jadi alasan halaman ini ada".
#[allow(dead_code)]
pub fn stat_tile(
    ui: &mut egui::Ui,
    lebar: f32,
    label: &str,
    nilai: &str,
    warna: Color32,
    theme: &Theme,
) {
    const H: f32 = 46.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(lebar, H), egui::Sense::hover());

    ui.painter().rect_filled(rect, Rounding::same(R_CARD), theme.surface);

    ui.painter().text(
        egui::pos2(rect.left() + style::CARD_PAD, rect.top() + 9.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(T_MICRO),
        theme.faint,
    );
    ui.painter().text(
        egui::pos2(rect.left() + style::CARD_PAD, rect.bottom() - 13.0),
        egui::Align2::LEFT_CENTER,
        nilai,
        egui::FontId::proportional(style::T_TITLE),
        warna,
    );
}

/// Cincin progres. `frac` 0..1, `tebal` garis cincin.
///
/// Menggantikan busur yang digambar tangan di halaman air — di sana cincinnya
/// selalu penuh karena `circle_stroke` dipanggil dengan busur 360°, sehingga
/// "progres" hanya terlihat dari titik di tengah, bukan dari cincinnya.
pub fn progress_ring(
    ui: &mut egui::Ui,
    ukuran: f32,
    frac: f32,
    warna: Color32,
    theme: &Theme,
    tengah: impl FnOnce(&mut egui::Ui),
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ukuran, ukuran), egui::Sense::hover());
    let center = rect.center();
    let r = ukuran / 2.0 - 2.5;
    let frac = frac.clamp(0.0, 1.0);

    ui.painter()
        .circle_stroke(center, r, egui::Stroke::new(2.5_f32, theme.surface));

    if frac > 0.001 {
        // Busur dari jam 12, searah jarum jam.
        let mulai = -std::f32::consts::FRAC_PI_2;
        let titik: Vec<egui::Pos2> = (0..=48)
            .map(|i| {
                let a = mulai + frac * std::f32::consts::TAU * (i as f32 / 48.0);
                egui::pos2(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(titik, egui::Stroke::new(2.5_f32, warna)));
    }

    let mut dalam = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_center_size(center, egui::vec2(ukuran - 8.0, ukuran - 8.0)))
            .layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    tengah(&mut dalam);
}

/// Teks satu baris yang memendek dengan elipsis di lebar yang diberikan.
///
/// `painter.text` tidak memotong apa pun — teks panjang menembus kartu dan
/// menimpa elemen di kanannya. Ini yang dulu terjadi pada judul lagu dan
/// nama tugas di halaman notch.
pub fn ellipsis(ui: &egui::Ui, teks: &str, lebar: f32) -> String {
    ellipsis_sized(ui, teks, lebar, T_BODY)
}

/// Sama seperti [`ellipsis`], tetapi untuk ukuran huruf tertentu.
///
/// Halaman lirik memakai 15 px, bukan `T_BODY` 14 px; memakai ukuran yang
/// salah membuat perkiraan lebar meleset dan elipsis muncul terlalu cepat
/// atau terlambat.
pub fn ellipsis_sized(ui: &egui::Ui, teks: &str, lebar: f32, size: f32) -> String {
    let font = egui::FontId::proportional(size);
    let g = ui.painter().layout_no_wrap(teks.to_owned(), font.clone(), Color32::WHITE);
    if g.size().x <= lebar {
        return teks.to_owned();
    }

    // Ukur "…" pada ukuran huruf ini; cadangan tetap 10 px dulu membuat teks
    // besar tetap melewati batas.
    let lebar_teks = |s: String| {
        ui.painter()
            .layout_no_wrap(s, font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if lebar_teks("…".to_owned()) > lebar {
        return String::new();
    }
    let mut hasil = String::new();
    for c in teks.chars() {
        let mut coba = hasil.clone();
        coba.push(c);
        if lebar_teks(format!("{}…", coba.trim_end())) > lebar {
            break;
        }
        hasil = coba;
    }
    format!("{}…", hasil.trim_end())
}

/// Judul lagu / teks satu baris yang beranimasi marquee ping-pong jika melebihi lebar kontainer.
///
/// Jika `text_w <= width`, teks digambar statis di `rect.min`.
/// Jika `text_w > width` dan `reduce_motion` aktif, teks digambar statis dengan
/// elipsis tanpa meminta repaint.
/// Jika `text_w > width` dan `reduce_motion` nonaktif, teks bergeser mulus (smooth cosine ease)
/// bolak-balik: jeda 1.8s di awal (offset = 0.0), geser ~30 px/detik ke max_scroll, jeda 1.8s
/// di akhir (offset = max_scroll), lalu geser kembali ke 0.0.
/// Offset tidak pernah melebihi `max_scroll` agar ujung judul terlihat tuntas tanpa tenggelam.
pub fn marquee_title(
    ui: &mut egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
    reduce_motion: bool,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let text_w = galley.size().x;
    let line_h = galley.size().y;

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, line_h), egui::Sense::hover());

    if text_w <= width {
        ui.painter().galley(rect.min, galley, color);
        return resp;
    }

    if reduce_motion {
        // Mode kurangi gerak: gambar statis dielipsis tanpa meminta repaint.
        let truncated = ellipsis_sized(ui, text, width, font.size);
        let static_galley = ui.painter().layout_no_wrap(truncated, font, color);
        let prev_clip = ui.painter().clip_rect();
        let clip = rect.intersect(prev_clip);
        ui.painter()
            .with_clip_rect(clip)
            .galley(rect.min, static_galley, color);
        return resp;
    }

    let max_scroll = text_w - width;
    let scroll_dur = (max_scroll / 30.0).max(0.5);
    const PAUSE: f32 = 1.8;
    let cycle_dur = (PAUSE + scroll_dur + PAUSE + scroll_dur) as f64;

    let time = ui.input(|i| i.time);
    let t = (time % cycle_dur) as f32;

    let offset = if t < PAUSE {
        // Fase jeda awal: minta repaint hanya saat jeda berakhir.
        let remain = (PAUSE - t).max(0.01);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(remain));
        0.0
    } else if t < PAUSE + scroll_dur {
        // Fase geser maju.
        let progress = (t - PAUSE) / scroll_dur;
        let ease = (1.0 - (progress * std::f32::consts::PI).cos()) * 0.5;
        ui.ctx().request_repaint();
        ease * max_scroll
    } else if t < PAUSE + scroll_dur + PAUSE {
        // Fase jeda akhir: minta repaint hanya saat jeda berakhir.
        let remain = (PAUSE + scroll_dur + PAUSE - t).max(0.01);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(remain));
        max_scroll
    } else {
        // Fase geser kembali.
        let progress = (t - (PAUSE + scroll_dur + PAUSE)) / scroll_dur;
        let ease = (1.0 - (progress * std::f32::consts::PI).cos()) * 0.5;
        ui.ctx().request_repaint();
        (1.0 - ease) * max_scroll
    };

    let offset = offset.clamp(0.0, max_scroll);

    let prev_clip = ui.painter().clip_rect();
    let clip = rect.intersect(prev_clip);
    let painter = ui.painter().with_clip_rect(clip);
    painter.galley(egui::pos2(rect.left() - offset, rect.top()), galley, color);

    resp
}

/// Berkas yang ditampung sementara di File Drop Shelf.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ShelfFile {
    pub name: String,
    pub path: std::path::PathBuf,
    pub size_bytes: u64,
}

/// Menampilkan rak berkas sementara (File Drop Shelf) dalam satu baris ringkas.
pub fn render_drop_shelf(
    ui: &mut egui::Ui,
    files: &mut Vec<ShelfFile>,
    theme: &Theme,
    accent: Color32,
    lang: noktah_core::settings::Lang,
) {
    if files.is_empty() {
        return;
    }

    // Tinggi satu baris tetap agar daftar tugas di bawahnya selalu menyisakan
    // minimal satu baris penuh (30 px) di dalam batas panel 132 px.
    const SHELF_H: f32 = 20.0;
    const CHIP_H: f32 = 16.0;
    const MAX_NAME_W: f32 = 96.0;
    const BTN_ICON: f32 = 12.0;

    let lbl_title = noktah_core::i18n::t(lang, "shelf.title");
    let lbl_clear = noktah_core::i18n::t(lang, "shelf.clear");
    let lbl_copy = noktah_core::i18n::t(lang, "shelf.copy_path");
    let lbl_open = noktah_core::i18n::t(lang, "shelf.open");
    let lbl_delete = noktah_core::i18n::t(lang, "common.delete");

    let full_w = ui.available_width();
    let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, SHELF_H), egui::Sense::hover());

    ui.painter()
        .rect_filled(bar_rect, Rounding::same(style::R_SMALL), theme.surface);
    ui.painter().rect_stroke(
        bar_rect,
        Rounding::same(style::R_SMALL),
        Stroke::new(1.0, theme.stroke),
    );

    let pad_x = S2;
    let cy = bar_rect.center().y;
    let micro_font = egui::FontId::proportional(T_MICRO);

    // Label rak + jumlah berkas di kiri (selalu terlihat).
    let title_galley = ui
        .painter()
        .layout_no_wrap(lbl_title.to_owned(), micro_font.clone(), accent);
    let count_galley = ui.painter().layout_no_wrap(
        format!(" ({})", files.len()),
        micro_font.clone(),
        theme.dim,
    );
    let left_x = bar_rect.left() + pad_x;
    ui.painter().galley(
        egui::pos2(left_x, cy - title_galley.size().y / 2.0),
        title_galley.clone(),
        accent,
    );
    let count_x = left_x + title_galley.size().x;
    ui.painter().galley(
        egui::pos2(count_x, cy - count_galley.size().y / 2.0),
        count_galley.clone(),
        theme.dim,
    );
    let left_end = count_x + count_galley.size().x + S1;

    // Aksi bersihkan semua di kanan (selalu terlihat di luar area gulir).
    let clear_galley = ui
        .painter()
        .layout_no_wrap(lbl_clear.to_owned(), micro_font.clone(), theme.dim);
    let clear_w = clear_galley.size().x + S1 * 2.0;
    let clear_rect = Rect::from_min_size(
        egui::pos2(bar_rect.right() - pad_x - clear_w, cy - CHIP_H / 2.0),
        egui::vec2(clear_w, CHIP_H),
    );
    let clear_resp = ui
        .interact(
            clear_rect,
            ui.make_persistent_id("shelf_clear_btn"),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if clear_resp.hovered() {
        ui.painter().rect_filled(
            clear_rect,
            Rounding::same(style::R_SMALL),
            Color32::from_white_alpha(18),
        );
    }
    let clear_col = if clear_resp.hovered() {
        theme.ink
    } else {
        theme.dim
    };
    ui.painter().galley(
        egui::pos2(
            clear_rect.center().x - clear_galley.size().x / 2.0,
            cy - clear_galley.size().y / 2.0,
        ),
        clear_galley,
        clear_col,
    );
    let clear_all = clear_resp.clicked();
    let right_start = clear_rect.left() - S1;

    // Deretan chip berkas di tengah, dapat digulir horizontal tanpa meluap.
    let scroll_w = (right_start - left_end).max(0.0);
    if scroll_w > 0.0 {
        let scroll_rect = Rect::from_min_max(
            egui::pos2(left_end, bar_rect.top()),
            egui::pos2(right_start, bar_rect.bottom()),
        );
        let mut scroll_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(scroll_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        scroll_ui.set_clip_rect(scroll_rect.intersect(ui.clip_rect()));
        // Roda mouse biasa ikut menggulir rak mendatar, tanpa perlu Shift.
        scroll_ui.style_mut().always_scroll_the_only_direction = true;

        let mut to_remove = None;
        egui::ScrollArea::horizontal()
            .id_salt("drop_shelf_files_scroll")
            .max_width(scroll_w)
            .max_height(SHELF_H)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut scroll_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(S1, 0.0);
                    for (idx, f) in files.iter().enumerate() {
                        let size_str = noktah_core::format::bytes(f.size_bytes);
                        let display_name = ellipsis_sized(ui, &f.name, MAX_NAME_W, T_MICRO);
                        let name_galley = ui
                            .painter()
                            .layout_no_wrap(display_name, micro_font.clone(), theme.ink);
                        let copy_galley = ui
                            .painter()
                            .layout_no_wrap(lbl_copy.to_owned(), micro_font.clone(), accent);

                        let chip_pad = S1;
                        let inner_gap = 3.0;
                        let chip_w = chip_pad
                            + name_galley.size().x
                            + inner_gap
                            + BTN_ICON
                            + inner_gap
                            + copy_galley.size().x
                            + inner_gap
                            + BTN_ICON
                            + chip_pad;
                        let (chip_rect, _) = ui
                            .allocate_exact_size(egui::vec2(chip_w, CHIP_H), egui::Sense::hover());

                        ui.painter().rect_filled(
                            chip_rect,
                            Rounding::same(style::R_SMALL),
                            Color32::from_white_alpha(20),
                        );

                        let chip_cy = chip_rect.center().y;
                        let mut x = chip_rect.left() + chip_pad;

                        // Nama berkas dielipsis; nama penuh + ukuran lewat tooltip hover.
                        let name_rect = Rect::from_min_size(
                            egui::pos2(x, chip_rect.top()),
                            egui::vec2(name_galley.size().x, CHIP_H),
                        );
                        let name_resp = ui.interact(
                            name_rect,
                            ui.id().with(("shelf_name", idx)),
                            egui::Sense::hover(),
                        );
                        ui.painter().galley(
                            egui::pos2(x, chip_cy - name_galley.size().y / 2.0),
                            name_galley.clone(),
                            theme.ink,
                        );
                        name_resp.on_hover_text(format!("{}\n{size_str}", f.name));
                        x += name_galley.size().x + inner_gap;

                        // Aksi buka berkas.
                        let open_rect = Rect::from_min_size(
                            egui::pos2(x, chip_cy - BTN_ICON / 2.0),
                            egui::vec2(BTN_ICON, BTN_ICON),
                        );
                        let open_resp = ui
                            .interact(
                                open_rect,
                                ui.id().with(("shelf_open", idx)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let open_col = if open_resp.hovered() {
                            theme.ink
                        } else {
                            theme.dim
                        };
                        glyph(ui.painter(), Icon::ArrowUpRight, open_rect, open_col, 1.4);
                        if open_resp.on_hover_text(lbl_open).clicked() {
                            crate::infrastructure::os::open_in_explorer(&f.path);
                        }
                        x += BTN_ICON + inner_gap;

                        // Aksi salin path.
                        let copy_rect = Rect::from_min_size(
                            egui::pos2(x, chip_rect.top()),
                            egui::vec2(copy_galley.size().x, CHIP_H),
                        );
                        let copy_resp = ui
                            .interact(
                                copy_rect,
                                ui.id().with(("shelf_copy", idx)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let copy_col = if copy_resp.hovered() {
                            theme.ink
                        } else {
                            accent
                        };
                        ui.painter().galley(
                            egui::pos2(x, chip_cy - copy_galley.size().y / 2.0),
                            copy_galley.clone(),
                            copy_col,
                        );
                        if copy_resp.on_hover_text(lbl_copy).clicked() {
                            ui.output_mut(|o| {
                                o.copied_text = f.path.to_string_lossy().to_string()
                            });
                        }
                        x += copy_galley.size().x + inner_gap;

                        // Aksi hapus berkas dari rak.
                        let del_rect = Rect::from_min_size(
                            egui::pos2(x, chip_cy - BTN_ICON / 2.0),
                            egui::vec2(BTN_ICON, BTN_ICON),
                        );
                        let del_resp = ui
                            .interact(
                                del_rect,
                                ui.id().with(("shelf_del", idx)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let del_col = if del_resp.hovered() {
                            Color32::from_rgb(239, 68, 68)
                        } else {
                            theme.dim
                        };
                        glyph(ui.painter(), Icon::Close, del_rect, del_col, 1.4);
                        if del_resp.on_hover_text(lbl_delete).clicked() {
                            to_remove = Some(idx);
                        }
                    }
                });
            });

        if let Some(idx) = to_remove {
            files.remove(idx);
        }
    }

    if clear_all {
        files.clear();
    }
}
