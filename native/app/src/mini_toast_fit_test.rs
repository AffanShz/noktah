//! Uji regresi untuk perapian pil mini, toast panel, dan tooltip dock.

use crate::app::{ActiveReminder, Noktah, NotchPage};
use crate::infrastructure::platform::Hover;
use crate::presentation::layout;
use crate::presentation::mini::{self, MiniCtx};
use crate::presentation::style;
use eframe::egui::{self, pos2, vec2, Color32, Event, Id, RawInput, Rect};
use noktah_core::model::{AgentState, MediaState};
use noktah_core::settings::GlassEffect;
use noktah_core::Settings;
use std::time::{Duration, Instant};

fn make_app(ctx: &egui::Context) -> Noktah {
    let hover = Hover::new(false);
    let mut app = Noktah::new_for_test("mini-toast-fit".to_string(), hover, ctx);
    app.settings.glass_effect = GlassEffect::Off;
    app.settings.calendar_enabled = false;
    app.settings.audio_hud_enabled = false;
    app.settings.custom_tiles_enabled = false;
    app.settings.mini_progress = false;
    app.settings.mini_art = true;
    app.settings.mini_title = true;
    app.settings.mini_lyrics = true;
    app.settings.mini_controls = true;
    app.settings.mini_wave = true;
    app.settings.mini_agent = true;
    app.settings.mini_clock = true;
    app.settings.mini_cpu = true;
    app.settings.mini_ram = true;
    app.open.target = 1.0;
    app.open.snap();
    app.open_h.target = 1.0;
    app.open_h.snap();
    app.dock_open.target = 0.0;
    app.dock_open.snap();
    app.minimal_mix.target = 0.0;
    app.minimal_mix.snap();
    app.reduce_motion = true;
    app.trimmed = true;
    app.save_at = None;
    app.notes_save_at = None;
    app.calendar_debounce_at = None;
    app.media = MediaState {
        active: true,
        playing: true,
        title: "Judul Lagu Sangat Panjang Sekali".into(),
        artist: "Noktah Demo".into(),
        position_ms: 30_000,
        duration_ms: 180_000,
        ..Default::default()
    };
    app
}

fn collect_texts(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect, f32)>) {
    match shape {
        egui::epaint::Shape::Text(t) => {
            let size = t
                .galley
                .job
                .sections
                .first()
                .map(|s| s.format.font_id.size)
                .unwrap_or(0.0);
            out.push((t.galley.job.text.clone(), t.visual_bounding_rect(), size));
        }
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                collect_texts(s, out);
            }
        }
        _ => {}
    }
}

fn collect_rects(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, Color32, egui::Stroke)>) {
    match shape {
        egui::epaint::Shape::Rect(r) => {
            out.push((r.rect, r.fill, r.stroke));
        }
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                collect_rects(s, out);
            }
        }
        _ => {}
    }
}

fn collect_lines_and_paths(shape: &egui::epaint::Shape, out: &mut Vec<Rect>) {
    match shape {
        egui::epaint::Shape::LineSegment { points, .. } => {
            out.push(Rect::from_two_pos(points[0], points[1]));
        }
        egui::epaint::Shape::Path(p) => {
            let mut bb = Rect::NOTHING;
            for pt in &p.points {
                bb.extend_with(*pt);
            }
            if bb.is_positive() {
                out.push(bb);
            }
        }
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                collect_lines_and_paths(s, out);
            }
        }
        _ => {}
    }
}

fn draw_mini_frame(
    ctx: &egui::Context,
    app: &Noktah,
    pill: Rect,
    playing: bool,
    cpu: f32,
    ram: f32,
    agent_active: bool,
) -> egui::FullOutput {
    let mut media = app.media.clone();
    media.playing = playing;
    let agent = AgentState {
        active: agent_active,
        ..Default::default()
    };
    ctx.run(
        RawInput {
            screen_rect: Some(pill),
            ..Default::default()
        },
        |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(pill);
            let mctx = MiniCtx {
                theme: &app.theme,
                settings: &app.settings,
                media: &media,
                show_media: true,
                lyric: Some("Sebuah baris lirik pendek"),
                prev_lyric: None,
                lyric_trans: 1.0,
                lyric_t: 0.0,
                lyric_dur: 4.0,
                has_lyrics: true,
                cpu,
                ram,
                art: None,
                clock: "12:34".into(),
                weather: None,
                t: 0.0,
                levels: [0.0; 4],
                alpha: 1.0,
                is_charging: false,
                battery_pct: 100,
                album_color: app.theme.accent,
                reduce_motion: true,
                agent: &agent,
                mascot: &app.mascot,
                banner: None,
                pending_approval_count: 0,
                focus_dnd_rem: None,
                custom_tile: None,
                peek: false,
            };
            mini::draw(&painter, pill, &mctx);
        },
    )
}

#[test]
fn pil_mini_kontrol_pakai_ikon_tanpa_glyph_unicode_dan_hit_rect_cocok() {
    for playing in [true, false] {
        let ctx = egui::Context::default();
        let app = make_app(&ctx);
        let pill = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, layout::PILL_H));
        let out = draw_mini_frame(&ctx, &app, pill, playing, 23.0, 67.0, true);

        let mut texts = Vec::new();
        let mut strokes = Vec::new();
        for cs in &out.shapes {
            collect_texts(&cs.shape, &mut texts);
            collect_lines_and_paths(&cs.shape, &mut strokes);
        }

        for (txt, _, _) in &texts {
            for forbidden in ["❚❚", "▶", "⏭"] {
                assert!(
                    !txt.contains(forbidden),
                    "pil mini tidak boleh memakai glyph Unicode '{forbidden}', dapat '{txt}'"
                );
            }
        }

        let (play_r, next_r) = mini::mini_control_rects(pill, &app.settings, true, true)
            .expect("kontrol mini harus punya hit rect");
        // Pastikan kedua tombol berpusat di dalam slot 64 px paling kanan (margin kiri = kanan = 5 px).
        let slot_left = pill.right() - 20.0 - 64.0;
        let slot_right = pill.right() - 20.0;
        assert!(
            ((play_r.left() - slot_left) - (slot_right - next_r.right())).abs() < 0.5,
            "tombol kontrol harus simetris di dalam slot 64 px: play={play_r:?} next={next_r:?} slot=[{slot_left},{slot_right}]"
        );
        // Pastikan goresan ikon benar-benar digambar di dalam kedua hit rect.
        assert!(
            strokes.iter().any(|b| play_r.contains(b.center())),
            "ikon Play/Pause harus digambar di dalam hit rect {play_r:?}"
        );
        assert!(
            strokes.iter().any(|b| next_r.contains(b.center())),
            "ikon Next harus digambar di dalam hit rect {next_r:?}"
        );
    }
}

#[test]
fn pil_mini_cpu_tampil_sebelum_ram_dan_artis_dielipsis() {
    let ctx = egui::Context::default();
    let app = make_app(&ctx);
    let pill = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, layout::PILL_H));
    let out = draw_mini_frame(&ctx, &app, pill, true, 23.0, 67.0, true);

    let mut texts = Vec::new();
    for cs in &out.shapes {
        collect_texts(&cs.shape, &mut texts);
    }

    let cpu_rect = texts
        .iter()
        .find(|(t, _, _)| t == "23%")
        .map(|(_, r, _)| *r)
        .expect("teks CPU 23% harus tampil");
    let ram_rect = texts
        .iter()
        .find(|(t, _, _)| t == "67%")
        .map(|(_, r, _)| *r)
        .expect("teks RAM 67% harus tampil");
    assert!(
        cpu_rect.right() < ram_rect.left(),
        "urutan kiri→kanan harus CPU lalu RAM: cpu={cpu_rect:?} ram={ram_rect:?}"
    );

    // Artis panjang setelah judul panjang harus di-elipsis, tidak terpotong di tengah huruf.
    let artist_text = texts
        .iter()
        .find(|(t, _, _)| t.starts_with("RADW"))
        .map(|(t, r, _)| (t.clone(), *r));
    if let Some((txt, r)) = artist_text {
        assert!(
            txt == "Noktah Demo" || txt.ends_with("..."),
            "artis harus utuh atau ber-elipsis, dapat '{txt}'"
        );
        let col_end = pill.left() + 20.0 + 38.0 + 175.0;
        assert!(
            r.right() <= col_end + 0.5,
            "artis tidak boleh keluar kolom judul: {r:?} vs col_end={col_end}"
        );
    }
}

#[test]
fn pil_mini_slot_kanan_terpusat_di_slot_masing_masing() {
    let ctx = egui::Context::default();
    let app = make_app(&ctx);
    let pill = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, layout::PILL_H));
    let out = draw_mini_frame(&ctx, &app, pill, true, 23.0, 67.0, true);

    let mut texts = Vec::new();
    let mut rects = Vec::new();
    for cs in &out.shapes {
        collect_texts(&cs.shape, &mut texts);
        collect_rects(&cs.shape, &mut rects);
    }

    // Slot dari kanan ke kiri:
    // controls(64), wave(38), mascot(34), clock(64), ram(54), cpu(54) dengan gap 6 px.
    let mut cursor_r = pill.right() - 20.0;
    let ctrl_slot = (cursor_r - 64.0, cursor_r);
    cursor_r -= 64.0 + 6.0;
    let wave_slot = (cursor_r - 38.0, cursor_r);
    cursor_r -= 38.0 + 6.0;
    let mascot_slot = (cursor_r - 34.0, cursor_r);
    cursor_r -= 34.0 + 6.0;
    let clock_slot = (cursor_r - 64.0, cursor_r);
    cursor_r -= 64.0 + 6.0;
    let ram_slot = (cursor_r - 54.0, cursor_r);
    cursor_r -= 54.0 + 6.0;
    let cpu_slot = (cursor_r - 54.0, cursor_r);

    // 1. Chip jam terpusat di slot 64 px.
    let clock_txt = texts
        .iter()
        .find(|(t, _, _)| t == "12:34")
        .map(|(_, r, _)| *r)
        .expect("teks jam 12:34 harus tampil");
    let clock_cx = (clock_slot.0 + clock_slot.1) * 0.5;
    assert!(
        (clock_txt.center().x - clock_cx).abs() < 1.5,
        "jam harus terpusat di slot: got {}, expected {clock_cx}",
        clock_txt.center().x
    );

    // 2. Maskot kanan terpusat di slot 34 px.
    let mascot_r = mini::mini_mascot_rect(pill, &app.settings, true, true, true, false, false)
        .expect("maskot kanan harus ada");
    let mascot_cx = (mascot_slot.0 + mascot_slot.1) * 0.5;
    assert!(
        (mascot_r.center().x - mascot_cx).abs() < 0.1,
        "maskot harus terpusat di slot 34 px: got {}, expected {mascot_cx}",
        mascot_r.center().x
    );

    // 3. Equalizer 4 batang terpusat di slot 38 px.
    let eq_bars: Vec<Rect> = rects
        .iter()
        .filter(|(r, c, _)| {
            (r.width() - 3.0).abs() < 0.1 && *c == app.theme.accent && r.left() >= wave_slot.0 && r.right() <= wave_slot.1
        })
        .map(|(r, _, _)| *r)
        .collect();
    assert_eq!(eq_bars.len(), 4, "harus ada 4 batang equalizer di slot wave");
    let eq_min_x = eq_bars.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
    let eq_max_x = eq_bars.iter().map(|r| r.right()).fold(f32::NEG_INFINITY, f32::max);
    let wave_cx = (wave_slot.0 + wave_slot.1) * 0.5;
    assert!(
        ((eq_min_x + eq_max_x) * 0.5 - wave_cx).abs() < 0.2,
        "equalizer harus terpusat di slot 38 px"
    );

    // 4. Teks CPU & RAM berada di dalam slot masing-masing dan margin kiri-kanan isi simetris.
    let cpu_txt = texts.iter().find(|(t, _, _)| t == "23%").unwrap().1;
    let ram_txt = texts.iter().find(|(t, _, _)| t == "67%").unwrap().1;
    assert!(cpu_txt.left() >= cpu_slot.0 && cpu_txt.right() <= cpu_slot.1);
    assert!(ram_txt.left() >= ram_slot.0 && ram_txt.right() <= ram_slot.1);
    // Konten CPU = ikon(11) + gap(3.5) + teks; pusat grup harus di tengah slot 54 px.
    let cpu_group_left = cpu_txt.left() - 14.5;
    let cpu_cx = (cpu_slot.0 + cpu_slot.1) * 0.5;
    assert!(
        ((cpu_group_left + cpu_txt.right()) * 0.5 - cpu_cx).abs() < 2.0,
        "grup ikon+persen CPU harus terpusat di slot 54 px: left={cpu_group_left} right={} cx={cpu_cx}",
        cpu_txt.right()
    );
    let _ = ctrl_slot;
}

#[test]
fn mini_width_cadangan_gap_cocok_dan_slot_lirik_minimal_240() {
    let mut s = Settings::default();
    s.mini_lyrics = true;
    for art in [false, true] {
        for title in [false, true] {
            for controls in [false, true] {
                for wave in [false, true] {
                    for agent in [false, true] {
                        for clock in [false, true] {
                            for cpu in [false, true] {
                                for ram in [false, true] {
                                    s.mini_art = art;
                                    s.mini_title = title;
                                    s.mini_controls = controls;
                                    s.mini_wave = wave;
                                    s.mini_agent = agent;
                                    s.mini_clock = clock;
                                    s.mini_cpu = cpu;
                                    s.mini_ram = ram;

                                    let w = s.mini_width(true, true);
                                    assert!(w <= layout::PILL_MAX, "lebar tidak boleh melebihi 720");

                                    let left_w = (if art { 38.0 } else { 0.0 })
                                        + (if title { 175.0 } else { 0.0 });
                                    let left_gap = if left_w > 0.0 { 8.0 } else { 0.0 };

                                    let mut right_items_w = 0.0;
                                    if controls { right_items_w += 64.0 + 6.0; }
                                    if wave { right_items_w += 38.0 + 6.0; }
                                    if agent { right_items_w += 34.0 + 6.0; }
                                    if clock { right_items_w += 64.0 + 6.0; }
                                    if cpu { right_items_w += 54.0 + 6.0; }
                                    if ram { right_items_w += 54.0 + 6.0; }
                                    let right_used = if right_items_w > 0.0 {
                                        right_items_w - 6.0 + 8.0
                                    } else {
                                        0.0
                                    };
                                    let slot_w = w - 40.0 - left_w - left_gap - right_used;
                                    if w < layout::PILL_MAX {
                                        assert!(
                                            slot_w >= 239.9,
                                            "slot lirik menyusut jadi {slot_w} (<240) pada w={w} (art={art},title={title},ctrl={controls},wave={wave},agent={agent},clk={clock},cpu={cpu},ram={ram})"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn toast_panel_tidak_beririsan_dengan_transport_musik_dan_dock() {
    let base_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H));
    let outer_rect = layout::outer_shell_rect(base_rect, 1.0);
    // Baris transport musik berada di paruh bawah area konten (y 8..132),
    // strip dock di 132..148, dan menu dock terbuka di 148..194.
    let music_transport_band = Rect::from_min_max(pos2(16.0, 82.0), pos2(208.0, 132.0));
    let dock_strip = layout::dock_band(base_rect);
    let dock_menu = layout::dock_menu_band(base_rect, 1.0);

    // 1. Toast informasi biasa (non-pengingat).
    {
        let ctx = egui::Context::default();
        let mut app = make_app(&ctx);
        app.current_page = NotchPage::Music;
        app.dock_open.target = 1.0;
        app.dock_open.snap();
        app.banner = Some(("Tersimpan".into(), Instant::now() - Duration::from_secs(1)));

        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            out = ctx.run(
                RawInput {
                    screen_rect: Some(outer_rect),
                    predicted_dt: 0.1,
                    ..Default::default()
                },
                |ctx| app.draw_panel(ctx, base_rect, outer_rect, 1.0),
            );
        }

        let mut rects = Vec::new();
        for cs in &out.shapes {
            collect_rects(&cs.shape, &mut rects);
        }
        let toast_r = rects
            .iter()
            .find(|(r, fill, _)| {
                fill.a() >= 245
                    && (r.height() - 20.0).abs() < 0.5
                    && r.top() < 40.0
            })
            .map(|(r, _, _)| *r)
            .unwrap_or_else(|| panic!("toast informasi ringkas (h=20, latar pekat) harus digambar di tepi atas; rects={rects:?}"));
        assert!(
            rects.iter().any(|(r, _, s)| *r == toast_r && s.width > 0.0),
            "toast informasi harus punya garis tepi"
        );

        assert!(outer_rect.contains_rect(toast_r), "toast info keluar outer_rect: {toast_r:?}");
        assert!(toast_r.bottom() <= 40.0, "toast info menyentuh y>40: {toast_r:?}");
        assert!(toast_r.width() < 200.0, "toast info singkat harus ringkas selebar teks: {toast_r:?}");
        assert!(!toast_r.intersects(music_transport_band));
        assert!(!toast_r.intersects(dock_strip));
        assert!(!toast_r.intersects(dock_menu));
    }

    // 2. Toast pengingat (dengan tombol tunda/selesai).
    {
        let ctx = egui::Context::default();
        let mut app = make_app(&ctx);
        app.current_page = NotchPage::Music;
        app.dock_open.target = 1.0;
        app.dock_open.snap();
        app.active_reminder = Some(ActiveReminder {
            task_id: "t-1".into(),
            text: "Kirim laporan harian".into(),
            shown_at: Instant::now() - Duration::from_secs(1),
        });

        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            out = ctx.run(
                RawInput {
                    screen_rect: Some(outer_rect),
                    predicted_dt: 0.1,
                    ..Default::default()
                },
                |ctx| app.draw_panel(ctx, base_rect, outer_rect, 1.0),
            );
        }

        let mut rects = Vec::new();
        for cs in &out.shapes {
            collect_rects(&cs.shape, &mut rects);
        }
        let toast_r = rects
            .iter()
            .find(|(r, fill, _)| {
                fill.a() >= 245
                    && (r.height() - 28.0).abs() < 0.5
                    && r.width() > 300.0
            })
            .map(|(r, _, _)| *r)
            .unwrap_or_else(|| panic!("toast pengingat (h=28, latar pekat) harus digambar di tepi atas; rects={rects:?}"));
        assert!(
            rects.iter().any(|(r, _, s)| *r == toast_r && s.width > 0.0),
            "toast pengingat harus punya garis tepi"
        );

        assert!(outer_rect.contains_rect(toast_r), "toast pengingat keluar outer_rect: {toast_r:?}");
        assert!(toast_r.bottom() <= 40.0, "toast pengingat menyentuh y>40: {toast_r:?}");
        assert!(!toast_r.intersects(music_transport_band));
        assert!(!toast_r.intersects(dock_strip));
        assert!(!toast_r.intersects(dock_menu));
    }
}

#[test]
fn tooltip_dock_hanya_saat_terbuka_penuh_mikro_dan_tidak_menimpa_konten() {
    let base_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H));
    let content_limit = base_rect.bottom() - layout::DOCK_STRIP_H; // 132.0

    let run_dock = |dock_val: f32| -> (Vec<(String, Rect, f32)>, Vec<(Rect, Color32, egui::Stroke)>, Rect) {
        let ctx = egui::Context::default();
        let mut app = make_app(&ctx);
        app.current_page = NotchPage::Tasks;
        app.dock_open.target = dock_val;
        app.dock_open.pos = dock_val;
        let shell_rect = layout::outer_shell_rect(base_rect, dock_val);
        let menu_band = layout::dock_menu_band(base_rect, dock_val);
        let tab_count = app.active_nav_pages().len();
        let group_w = layout::DOCK_TAB_W * tab_count as f32;
        let hover_pos = pos2(
            shell_rect.center().x - group_w * 0.5 + layout::DOCK_TAB_W * 0.5,
            menu_band.center().y,
        );
        if let Ok(mut p) = app.hover.pos.lock() {
            *p = (hover_pos.x, hover_pos.y);
        }

        // Beberapa frame agar egui memproses PointerMoved, hover, dan fade-in Area.
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = ctx.run(
                RawInput {
                    screen_rect: Some(shell_rect),
                    predicted_dt: 0.1,
                    events: vec![Event::PointerMoved(hover_pos)],
                    ..Default::default()
                },
                |ctx| {
                    egui::Area::new(Id::new("dock-tip-test"))
                        .fixed_pos(shell_rect.min)
                        .constrain(false)
                        .show(ctx, |ui| {
                            app.draw_notch_pages(ui, base_rect, shell_rect);
                        });
                },
            );
        }
        let mut texts = Vec::new();
        let mut rects = Vec::new();
        for cs in &out.shapes {
            collect_texts(&cs.shape, &mut texts);
            collect_rects(&cs.shape, &mut rects);
        }
        (texts, rects, shell_rect)
    };

    // 1. Saat dock_open = 0.75 (<= 0.9), tooltip belum boleh tampil.
    let (texts_mid, _, _) = run_dock(0.75);
    assert!(
        !texts_mid.iter().any(|(t, r, _)| t == "Beranda" && r.top() >= content_limit - 10.0),
        "tooltip dock tidak boleh muncul saat dock_open <= 0.9: {texts_mid:?}"
    );

    // 2. Saat dock_open = 1.0 (> 0.9), tooltip muncul dengan ukuran T_MICRO di >= content_limit.
    let (texts_open, rects_open, shell_rect) = run_dock(1.0);
    let (tip_txt, tip_txt_rect, font_size) = texts_open
        .iter()
        .find(|(t, r, _)| t == "Beranda" && r.top() >= content_limit - 1.0)
        .cloned()
        .expect("tooltip 'Beranda' harus tampil saat dock_open = 1.0");
    assert_eq!(tip_txt, "Beranda");
    assert!(
        (font_size - style::T_MICRO).abs() < 0.01,
        "font tooltip harus T_MICRO ({}), dapat {font_size}",
        style::T_MICRO
    );

    let tip_bg = rects_open
        .iter()
        .find(|(r, fill, _)| {
            fill.a() >= 230
                && r.height() < 24.0
                && r.width() > tip_txt_rect.width()
                && r.contains(tip_txt_rect.center())
        })
        .map(|(r, _, _)| *r)
        .unwrap_or_else(|| panic!("kotak latar tooltip dock harus digambar; tip_txt={tip_txt_rect:?}; rects={rects_open:?}"));

    assert!(
        tip_bg.top() >= content_limit - 0.01,
        "tooltip dock tidak boleh menimpa konten (top {} < {content_limit})",
        tip_bg.top()
    );
    let menu_band = layout::dock_menu_band(base_rect, 1.0);
    let group_top = menu_band.center().y - 15.0;
    assert!(
        tip_bg.bottom() <= group_top + 0.01,
        "tooltip dock tidak boleh menimpa kapsul dock (bottom {} > {group_top})",
        tip_bg.bottom()
    );
    assert!(shell_rect.contains_rect(tip_bg), "tooltip keluar dari shell_rect");
}
