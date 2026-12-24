//! Uji penempatan mendatar notch, mesin seret, dan kontrol tab Display.

use crate::app::{Noktah, SettingsTab};
use crate::infrastructure::platform::{
    evaluate_placement, notch_content_width, offset_from_window_x, snap_notch_offset_center,
    step_notch_drag, window_x_for_offset, DragInput, Hover, NotchDragPhase, PlacementAction,
    PlacementState, NOTCH_CENTER_SNAP_LOGICAL, NOTCH_DRAG_THRESHOLD_LOGICAL,
};
use crate::presentation::layout;
use eframe::egui;
use noktah_core::i18n;
use noktah_core::settings::{GlassEffect, HomeWidget, Lang};

fn test_app(lang: Lang) -> (egui::Context, Noktah) {
    let ctx = egui::Context::default();
    let hover = Hover::new(false);
    let mut app = Noktah::new_for_test("notch-move-test".to_string(), hover, &ctx);
    app.settings.language = lang;
    app.lang = lang;
    app.settings.glass_effect = GlassEffect::Off;
    app.settings.calendar_enabled = false;
    app.settings.audio_hud_enabled = false;
    app.settings_tab = SettingsTab::Display;
    (ctx, app)
}

fn collect_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(t) => out.push(t.galley.job.text.clone()),
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                collect_texts(s, out);
            }
        }
        _ => {}
    }
}

fn base_drag_input() -> DragInput {
    DragInput {
        enabled: true,
        pill_closed: true,
        has_pending_perm: false,
        fs_suppressed: false,
        inside_pill: true,
        primary_pressed: false,
        primary_down: false,
        cursor_screen_x: 960,
        window_x: 572,
        window_width: 776,
        work_left: 0,
        work_right: 1920,
        content_logical_w: 500.0,
        dpi: 96,
        current_offset: 0.0,
    }
}

#[test]
fn posisi_selalu_di_dalam_work_area_berbagai_ukuran_origin_dpi_dan_pill() {
    let work_areas = [
        (0, 1920),
        (0, 1366),
        (0, 1024),
        (0, 683),
        (-1920, 0),
        (-1366, 0),
    ];
    let dpis = [96u32, 120, 144]; // 100%, 125%, 150%
    let pills = [180.0f32, 720.0];
    let offsets = [-1.0f32, 0.0, 1.0];

    for (work_left, work_right) in work_areas {
        let work_w = work_right - work_left;
        for dpi in dpis {
            let scale = dpi as f32 / 96.0;
            let win_w = (layout::WINDOW_W * scale).round() as i32;
            for pill_w in pills {
                let content_w = notch_content_width(pill_w);
                assert!(content_w >= layout::OPEN_W);
                assert!(content_w >= pill_w);
                let content_px = (content_w * scale).round() as i32;

                for offset in offsets {
                    let wx = window_x_for_offset(
                        offset,
                        work_left,
                        work_right,
                        win_w,
                        content_w,
                        dpi,
                    );
                    let content_center = wx as f32 + win_w as f32 * 0.5;
                    let content_left = (content_center - content_px as f32 * 0.5).round() as i32;
                    let content_right = (content_center + content_px as f32 * 0.5).round() as i32;

                    if work_w >= content_px {
                        assert!(
                            content_left >= work_left && content_right <= work_right,
                            "konten keluar work area [{work_left}, {work_right}] pada dpi={dpi}, pill={pill_w}, off={offset}: [{content_left}, {content_right}]"
                        );
                    } else {
                        // Bila konten lebih lebar dari work area, ia harus terpusat stabil.
                        let work_center = work_left as f32 + work_w as f32 * 0.5;
                        assert!(
                            (content_center - work_center).abs() <= 1.0,
                            "konten lebih lebar dari layar harus terpusat: {content_center} vs {work_center}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn bolak_balik_offset_ke_x_dan_x_ke_offset() {
    let cases = [
        (0, 1920, 96, 180.0),
        (0, 1920, 120, 720.0),
        (0, 1366, 144, 180.0),
        (-1920, 0, 96, 720.0),
        (-1366, 0, 120, 180.0),
    ];
    let offsets = [-1.0f32, -0.75, -0.3, 0.0, 0.25, 0.65, 1.0];

    for (work_left, work_right, dpi, pill_w) in cases {
        let scale = dpi as f32 / 96.0;
        let win_w = (layout::WINDOW_W * scale).round() as i32;
        let content_w = notch_content_width(pill_w);
        for off in offsets {
            let x = window_x_for_offset(off, work_left, work_right, win_w, content_w, dpi);
            let back = offset_from_window_x(x, work_left, work_right, win_w, content_w, dpi);
            assert!(
                (back - off).abs() < 0.01,
                "round-trip gagal untuk [{work_left},{work_right}] dpi={dpi} pill={pill_w}: {off} -> x={x} -> {back}"
            );
        }
    }

    // Saat ruang geser 0 (work area sempit), offset balik selalu 0.
    assert_eq!(offset_from_window_x(-47, 0, 683, 776, 720.0, 96), 0.0);
}

#[test]
fn evaluate_placement_bereaksi_pada_offset_dan_stabil_saat_diam() {
    let x_center = window_x_for_offset(0.0, 0, 1920, 776, 500.0, 96);
    let x_right = window_x_for_offset(0.5, 0, 1920, 776, 500.0, 96);
    let base = PlacementState {
        mode: 0,
        monitor: 1,
        work: (0, 0, 1920, 1040),
        monitor_dpi: 96,
        window_dpi: 96,
        window_width: 776,
        target_x: x_center,
    };
    let moved = PlacementState {
        target_x: x_right,
        ..base
    };

    assert_eq!(
        evaluate_placement(Some(base), base),
        PlacementAction {
            recenter: false,
            repaint: false,
        }
    );
    assert_eq!(
        evaluate_placement(Some(base), moved),
        PlacementAction {
            recenter: true,
            repaint: true,
        }
    );
    assert_eq!(
        evaluate_placement(Some(moved), moved),
        PlacementAction {
            recenter: false,
            repaint: false,
        }
    );
}

#[test]
fn mesin_seret_ambang_klik_biasa_simpan_sekali_snap_dan_batal() {
    // 1. Klik biasa (geser <= 5 px): tahan hover saat tekan, lepas bukan seret & tak blok klik.
    let mut input = base_drag_input();
    input.primary_pressed = true;
    input.primary_down = true;
    let (phase, out) = step_notch_drag(NotchDragPhase::Idle, input);
    assert!(matches!(phase, NotchDragPhase::Pressed { .. }));
    assert!(out.block_hover && out.hold_active);
    assert!(!out.suppress_click);
    assert!(out.commit_offset.is_none());

    // Geser tepat di ambang (5 px): masih Pressed, belum Dragging.
    input.primary_pressed = false;
    input.cursor_screen_x = 960 + NOTCH_DRAG_THRESHOLD_LOGICAL as i32;
    let (phase, out) = step_notch_drag(phase, input);
    assert!(matches!(phase, NotchDragPhase::Pressed { .. }));
    assert!(out.block_hover && out.hold_active && !out.show_drag_cursor);

    // Lepas di <= 5 px: kembali Idle, tidak menyimpan, tidak suppress hover/klik.
    input.primary_down = false;
    let (phase, out) = step_notch_drag(phase, input);
    assert_eq!(phase, NotchDragPhase::Idle);
    assert!(out.commit_offset.is_none());
    assert!(!out.suppress_hover_after);
    assert!(!out.suppress_click);

    // 2. Seret > 5 px, pakai delta kursor LAYAR (mengubah input.window_x tak memberi umpan balik).
    let mut drag_in = base_drag_input();
    drag_in.primary_pressed = true;
    drag_in.primary_down = true;
    let (phase, _) = step_notch_drag(NotchDragPhase::Idle, drag_in);

    drag_in.primary_pressed = false;
    drag_in.cursor_screen_x = 960 + 200;
    drag_in.window_x = 999; // simulasi jendela sudah berpindah; tidak boleh memengaruhi hasil
    let (phase, out) = step_notch_drag(phase, drag_in);
    assert!(matches!(phase, NotchDragPhase::Dragging { .. }));
    assert!(out.show_drag_cursor && out.suppress_click && out.block_hover && out.hold_active);
    let expected_off = offset_from_window_x(572 + 200, 0, 1920, 776, 500.0, 96);
    assert!((out.live_offset.unwrap() - expected_off).abs() < 1e-4);
    assert!(out.commit_offset.is_none());

    // Lepas (termasuk deteksi di luar jendela): commit tepat sekali + suppress hover & klik.
    drag_in.primary_down = false;
    let (phase, out) = step_notch_drag(phase, drag_in);
    assert_eq!(phase, NotchDragPhase::Idle);
    assert!((out.commit_offset.unwrap() - expected_off).abs() < 1e-4);
    assert!(out.suppress_hover_after);
    assert!(out.suppress_click);

    // Frame berikutnya: Idle, tidak commit ulang.
    let (phase, out) = step_notch_drag(phase, drag_in);
    assert_eq!(phase, NotchDragPhase::Idle);
    assert!(out.commit_offset.is_none());
    assert!(!out.suppress_click);

    // 3. Snap tengah: |offset * travel| < 12 px logis -> 0.
    let travel = (1920.0 - 500.0) * 0.5;
    let near_center = (NOTCH_CENTER_SNAP_LOGICAL - 2.0) / travel;
    assert_eq!(snap_notch_offset_center(near_center, 0, 1920, 500.0, 96), 0.0);
    assert_eq!(snap_notch_offset_center(-near_center, 0, 1920, 500.0, 96), 0.0);
    let beyond_snap = (NOTCH_CENTER_SNAP_LOGICAL + 5.0) / travel;
    assert!((snap_notch_offset_center(beyond_snap, 0, 1920, 500.0, 96) - beyond_snap).abs() < 1e-6);

    // 4. Dimatikan saat sedang diseret: batal dan kembali ke tengah tanpa commit.
    let mut dis_in = base_drag_input();
    dis_in.primary_pressed = true;
    dis_in.primary_down = true;
    let (phase, _) = step_notch_drag(NotchDragPhase::Idle, dis_in);
    dis_in.primary_pressed = false;
    dis_in.cursor_screen_x = 960 + 100;
    let (phase, _) = step_notch_drag(phase, dis_in);
    assert!(matches!(phase, NotchDragPhase::Dragging { .. }));

    dis_in.enabled = false;
    let (phase, out) = step_notch_drag(phase, dis_in);
    assert_eq!(phase, NotchDragPhase::Idle);
    assert_eq!(out.live_offset, Some(0.0));
    assert!(out.commit_offset.is_none());
    assert!(out.suppress_click);

    // Tidak bisa mulai seret saat dinonaktifkan / izin tertunda / fullscreen suppressed.
    for blocked in [
        DragInput { enabled: false, ..base_drag_input() },
        DragInput { has_pending_perm: true, ..base_drag_input() },
        DragInput { fs_suppressed: true, ..base_drag_input() },
        DragInput { pill_closed: false, ..base_drag_input() },
    ] {
        let mut bi = blocked;
        bi.primary_pressed = true;
        bi.primary_down = true;
        let (phase, out) = step_notch_drag(NotchDragPhase::Idle, bi);
        assert_eq!(phase, NotchDragPhase::Idle);
        assert!(!out.hold_active);
    }
}

#[test]
fn tab_display_memuat_kontrol_baru_id_dan_en() {
    for lang in [Lang::Id, Lang::En] {
        let (ctx, mut app) = test_app(lang);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(740.0, 1200.0));

        // Saat notch_move_enabled mati: baris posisi & tombol tengah disembunyikan, home_widget tampil.
        app.settings.notch_move_enabled = false;
        let out_off = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.draw_settings_tab_content(ui);
                });
            },
        );
        let mut texts_off = Vec::new();
        for cs in &out_off.shapes {
            collect_texts(&cs.shape, &mut texts_off);
        }
        assert!(texts_off.iter().any(|t| t == i18n::t(lang, "settings.notch_move")));
        assert!(texts_off.iter().any(|t| t == i18n::t(lang, "settings.home_widget")));
        assert!(texts_off.iter().any(|t| t == i18n::t(lang, HomeWidget::Quota.label_key())));
        assert!(!texts_off.iter().any(|t| t == i18n::t(lang, "settings.notch_position")));
        assert!(!texts_off.iter().any(|t| t == i18n::t(lang, "settings.notch_center")));

        // Saat notch_move_enabled aktif: slider posisi (-100..100%) dan tombol Ke tengah tampil.
        app.settings.notch_move_enabled = true;
        app.settings.notch_offset = 0.5;
        let out_on = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.draw_settings_tab_content(ui);
                });
            },
        );
        let mut texts_on = Vec::new();
        for cs in &out_on.shapes {
            collect_texts(&cs.shape, &mut texts_on);
        }
        assert!(texts_on.iter().any(|t| t == i18n::t(lang, "settings.notch_move")));
        assert!(texts_on.iter().any(|t| t == i18n::t(lang, "settings.notch_position")));
        assert!(texts_on.iter().any(|t| t == i18n::t(lang, "settings.notch_center")));
        assert!(texts_on.iter().any(|t| t.contains("50%")));
        assert!(texts_on.iter().any(|t| t == i18n::t(lang, "settings.home_widget")));
    }
}

/// Di tepi layar, pill yang melebar tidak boleh membuat posisi melompat:
/// tiap langkah lebar kecil hanya menggeser jendela sedikit.
#[test]
fn pill_melebar_di_tepi_bergeser_bertahap() {
    use crate::infrastructure::platform::{notch_content_width, window_x_for_offset};
    let x = |w: f32| window_x_for_offset(1.0, 0, 1366, 776, notch_content_width(w), 96);
    let mut prev = x(180.0);
    let mut w = 180.0;
    while w < 720.0 {
        w += 10.0;
        let now = x(w);
        assert!((now - prev).abs() <= 6, "lompat {prev} -> {now} pada lebar {w}");
        prev = now;
    }
    assert_eq!(prev + 388 + 360, 1366, "tepi kanan pill 720 harus menempel tepi layar");
}

#[test]
fn jeda_hover_lebih_panjang_hanya_saat_geser_aktif() {
    let ctx = eframe::egui::Context::default();
    let hover = crate::infrastructure::platform::Hover::new(false);
    let mut app = crate::app::Noktah::new_for_test("test".into(), hover, &ctx);
    app.settings.hover_delay_ms = 240;
    assert_eq!(app.hover_delay().as_millis(), 240);
    app.settings.notch_move_enabled = true;
    assert_eq!(app.hover_delay().as_millis(), 450);
    app.settings.hover_delay_ms = 900;
    assert_eq!(app.hover_delay().as_millis(), 900);
}
