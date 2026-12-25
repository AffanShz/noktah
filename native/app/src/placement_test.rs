//! Uji regresi placement, hover wake, pill mini/peek, permission morph, dan reduce_motion maskot.

use crate::app::{Noktah, NotchPage};
use crate::infrastructure::ipc::IpcEvent;
use crate::infrastructure::platform::{evaluate_placement, Hover, PlacementAction, PlacementState};
use crate::presentation::mascot::{EyeStyle, MascotRenderer, MascotState};
use crate::presentation::mini::{self, MiniCtx, PEEK_NO_LYRICS_W};
use crate::presentation::spring::{Spring, MORPH_CLOSE_H, MORPH_CLOSE_W, MORPH_OPEN_H, MORPH_OPEN_W};
use eframe::egui::{self, pos2, vec2, Rect};
use noktah_core::lrc::LrcLine;
use noktah_core::model::{AgentState, AgentStatus, MediaState, PermissionDecision, PermissionRequest};
use noktah_core::settings::GlassEffect;
use noktah_core::Settings;
use std::sync::mpsc::{channel, sync_channel};
use std::time::{Duration, Instant};

fn test_app() -> (egui::Context, std::sync::Arc<Hover>, Noktah) {
    let ctx = egui::Context::default();
    let hover = Hover::new(false);
    let mut app = Noktah::new_for_test("placement-test".to_string(), hover.clone(), &ctx);
    app.settings.glass_effect = GlassEffect::Off;
    app.settings.calendar_enabled = false;
    app.settings.audio_hud_enabled = false;
    app.settings.custom_tiles_enabled = false;
    app.settings.mini_wave = false;
    app.settings.mini_progress = false;
    app.open.target = 0.0;
    app.open.snap();
    app.open_h.target = 0.0;
    app.open_h.snap();
    app.pill.target = 180.0;
    app.pill.snap();
    app.minimal_mix.target = 0.0;
    app.minimal_mix.snap();
    app.dock_open.target = 0.0;
    app.dock_open.snap();
    app.scrubber_expand.target = 0.0;
    app.scrubber_expand.snap();
    app.lyrics_anim.target = 0.0;
    app.lyrics_anim.snap();
    app.trimmed = true;
    app.save_at = None;
    app.notes_save_at = None;
    app.calendar_debounce_at = None;
    (ctx, hover, app)
}

fn sample_permission_req() -> PermissionRequest {
    PermissionRequest {
        request_id: "req-1".into(),
        tool_name: "Bash".into(),
        tool_input: serde_json::json!({"command": "echo ok"}),
        suggestions: vec![],
        session_title: Some("test".into()),
    }
}

fn base_placement() -> PlacementState {
    PlacementState {
        mode: 0,
        monitor: 1001,
        work: (0, 0, 1920, 1040),
        monitor_dpi: 96,
        window_dpi: 96,
        window_width: 800,
        target_x: 560,
    }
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

fn polygon_center(shape: &egui::epaint::Shape) -> Option<egui::Pos2> {
    match shape {
        egui::epaint::Shape::Path(p) if p.points.len() >= 32 => {
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for pt in &p.points {
                min_x = min_x.min(pt.x);
                max_x = max_x.max(pt.x);
                min_y = min_y.min(pt.y);
                max_y = max_y.max(pt.y);
            }
            Some(pos2((min_x + max_x) * 0.5, (min_y + max_y) * 0.5))
        }
        egui::epaint::Shape::Vec(v) => v.iter().find_map(polygon_center),
        _ => None,
    }
}

// ============================================================
// 1. Keputusan pemusatan ulang (evaluate_placement)
// ============================================================

#[test]
fn placement_evaluasi_awal_dan_stabil_tanpa_berkedip() {
    let base = base_placement();
    assert_eq!(
        evaluate_placement(None, base),
        PlacementAction {
            recenter: true,
            repaint: true,
        }
    );
    assert_eq!(
        evaluate_placement(Some(base), base),
        PlacementAction {
            recenter: false,
            repaint: false,
        }
    );
}

#[test]
fn placement_mendeteksi_perubahan_monitor_rcwork_dpi_dan_lebar() {
    let base = base_placement();
    let cases = [
        PlacementState { mode: 1, ..base },
        PlacementState { monitor: 2002, ..base },
        PlacementState {
            work: (0, 0, 2560, 1400),
            ..base
        },
        PlacementState {
            monitor_dpi: 144,
            ..base
        },
        PlacementState {
            window_dpi: 144,
            ..base
        },
        PlacementState {
            window_width: 960,
            ..base
        },
        PlacementState {
            target_x: 900,
            ..base
        },
    ];
    for next in cases {
        assert_eq!(
            evaluate_placement(Some(base), next),
            PlacementAction {
                recenter: true,
                repaint: true,
            },
            "perubahan pada {next:?} harus memicu recenter & repaint"
        );
    }
}

// ============================================================
// 2. next_wake saat hover_since aktif
// ============================================================

#[test]
fn next_wake_menghormati_sisa_hover_delay_dan_suppress_hover() {
    let (_ctx, _hover, mut app) = test_app();
    app.settings.hover_delay_ms = 200;
    app.hovered = false;
    app.suppress_hover = false;

    // 1. Saat idle tertutup, hover_since menjadwalkan bangun <= sisa hover_delay_ms (bukan 60s).
    app.hover_since = Some(Instant::now());
    let wake = app.next_wake(0);
    assert!(
        wake >= Duration::from_millis(1) && wake <= Duration::from_millis(200),
        "wake harus dalam 1..=200ms, dapat {wake:?}"
    );

    // 2. Bahkan saat cabang lain mengembalikan 32ms (maskot idle), sisa hover 10ms tetap didahulukan.
    app.agent.active = true;
    app.settings.mini_agent = true;
    app.hover_since = Some(Instant::now() - Duration::from_millis(190));
    let wake_soon = app.next_wake(0);
    assert!(
        wake_soon >= Duration::from_millis(1) && wake_soon <= Duration::from_millis(15),
        "sisa hover ~10ms harus mendahului 32ms maskot, dapat {wake_soon:?}"
    );

    // 3. Saat hover_delay sudah lewat, tetap minimal 1ms (tidak loop 0ms).
    app.hover_since = Some(Instant::now() - Duration::from_millis(500));
    assert_eq!(app.next_wake(0), Duration::from_millis(1));

    // 4. Saat suppress_hover aktif, tidak boleh loop cepat 1ms.
    app.agent.active = false;
    app.reduce_motion = true;
    app.suppress_hover = true;
    app.hover_since = Some(Instant::now() - Duration::from_millis(500));
    let wake_suppressed = app.next_wake(0);
    assert!(
        wake_suppressed >= Duration::from_millis(500),
        "suppress_hover aktif tidak boleh loop cepat, dapat {wake_suppressed:?}"
    );
}

// ============================================================
// 3. Hit area maskot vs mode mini pill
// ============================================================

#[test]
fn mini_mascot_rect_konsisten_di_semua_mode_dan_aman_dari_sampul() {
    let mut s = Settings::default();
    s.mini_art = true;
    s.mini_wave = true;
    s.mini_controls = true;
    s.mini_lyrics = true;
    s.mini_agent = true;

    // Idle / minimal pill: badge kiri 24x24 di x = left + 20 + 12.
    let idle_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(180.0, 38.0));
    let r_idle = mini::mini_mascot_rect(idle_rect, &s, false, false, false, false, false)
        .expect("idle pill wajib punya maskot kiri");
    assert_eq!(r_idle.center(), pos2(132.0, 19.0));
    assert_eq!(r_idle.size(), vec2(24.0, 24.0));

    // Banner aktif menimpa mode musik -> maskot kembali ke badge kiri.
    let r_banner = mini::mini_mascot_rect(idle_rect, &s, true, true, true, true, false)
        .expect("banner pill wajib punya maskot kiri");
    assert_eq!(r_banner, r_idle);

    // Tidak ada maskot saat media tampil & agent tidak aktif atau mini_agent mati.
    let trio_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(180.0, 38.0));
    assert!(mini::mini_mascot_rect(trio_rect, &s, true, false, false, false, false).is_none());
    let mut s_no_agent = s.clone();
    s_no_agent.mini_agent = false;
    assert!(
        mini::mini_mascot_rect(trio_rect, &s_no_agent, true, false, true, false, false).is_none()
    );
    assert!(
        mini::mini_mascot_rect(trio_rect, &s_no_agent, true, true, true, false, false).is_none()
    );

    // Trio tengah: [art(38)][gap(6)][eq(38)][gap(6)][mascot(34)] -> total = 122.
    let r_trio = mini::mini_mascot_rect(trio_rect, &s, true, false, true, false, false)
        .expect("trio dengan agent aktif wajib punya maskot");
    let start_x = trio_rect.center().x - 122.0 * 0.5;
    let art_center = pos2(start_x + 14.0, 19.0);
    assert_eq!(r_trio.center(), pos2(start_x + 38.0 + 6.0 + 38.0 + 6.0 + 11.0, 19.0));
    assert!(!r_trio.contains(art_center), "klik sampul album tidak boleh memicu maskot");

    // Mode lirik kanan: [controls(64)+6][eq(38)+6][mascot(34)].
    let lyr_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(600.0, 38.0));
    let r_lyr = mini::mini_mascot_rect(lyr_rect, &s, true, true, true, false, false)
        .expect("mode lirik dengan agent aktif wajib punya maskot kanan");
    let expected_cx = lyr_rect.right() - 20.0 - (64.0 + 6.0) - (38.0 + 6.0) - 34.0 + 17.0;
    assert_eq!(r_lyr.center(), pos2(expected_cx, 19.0));
    let lyr_art_center = pos2(lyr_rect.left() + 20.0 + 14.0, 19.0);
    assert!(!r_lyr.contains(lyr_art_center), "klik sampul mode lirik tidak boleh memicu maskot");

    // Peek tanpa lirik: tidak ada maskot maupun kontrol.
    let peek_rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(PEEK_NO_LYRICS_W, 38.0));
    assert!(mini::mini_mascot_rect(peek_rect, &s, true, false, true, false, true).is_none());
    assert!(mini::mini_control_rects(peek_rect, &s, true, false).is_none());

    // Peek dengan lirik tetap mempertahankan kontrol.
    assert!(mini::mini_control_rects(lyr_rect, &s, true, true).is_some());
}

// ============================================================
// 4. Lebar dan render sneak peek tanpa lirik
// ============================================================

#[test]
fn sneak_peek_tanpa_lirik_memakai_lebar_pas_dan_merender_judul_artis() {
    let (ctx, _hover, mut app) = test_app();
    app.settings.mini_art = true;
    app.settings.mini_title = true;
    app.settings.mini_lyrics = true;
    app.settings.mini_controls = true;
    app.settings.mini_wave = true;
    app.settings.mini_agent = true;
    app.settings.mini_clock = true;
    app.settings.mini_cpu = true;
    app.settings.mini_ram = true;
    app.media = MediaState {
        active: true,
        playing: true,
        title: "Malam yang Panjang Sekali".into(),
        artist: "Artis Nusantara".into(),
        position_ms: 10_000,
        duration_ms: 180_000,
        ..Default::default()
    };
    app.lyrics.clear();
    app.lyrics_synced = false;
    app.peek_until = Some(Instant::now() + Duration::from_secs(2));

    let w_no_lyrics = app.compute_pill_target();
    assert_eq!(w_no_lyrics, PEEK_NO_LYRICS_W);
    assert!(w_no_lyrics < 720.0, "peek tanpa lirik tidak boleh melebar ke 720px");

    // Saat punya lirik tersinkron, perilaku peek tetap memakai mini_width(true, true).
    app.lyrics = vec![LrcLine::new(0.0, "Baris satu")];
    app.lyrics_synced = true;
    assert_eq!(app.compute_pill_target(), app.settings.mini_width(true, true));

    // Pastikan mini::draw pada mode peek tanpa lirik menampilkan teks judul/artis.
    let pill = Rect::from_min_size(pos2(0.0, 0.0), vec2(PEEK_NO_LYRICS_W, 38.0));
    let out = ctx.run(
        egui::RawInput {
            screen_rect: Some(pill),
            ..Default::default()
        },
        |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(pill);
            let mctx = MiniCtx {
                theme: &app.theme,
                settings: &app.settings,
                media: &app.media,
                show_media: true,
                lyric: None,
                prev_lyric: None,
                lyric_trans: 1.0,
                lyric_t: 0.0,
                lyric_dur: 4.0,
                has_lyrics: false,
                cpu: 0.0,
                ram: 0.0,
                art: None,
                clock: "12:00".into(),
                weather: None,
                t: 0.0,
                levels: [0.0; 4],
                alpha: 1.0,
                is_charging: false,
                battery_pct: 100,
                album_color: app.theme.accent,
                reduce_motion: true,
                agent: &app.agent,
                mascot: &app.mascot,
                banner: None,
                pending_approval_count: 0,
                focus_dnd_rem: None,
                custom_tile: None,
                peek: true,
            };
            mini::draw(&painter, pill, &mctx);
        },
    );
    let mut texts = Vec::new();
    for cs in &out.shapes {
        collect_texts(&cs.shape, &mut texts);
    }
    assert!(
        texts.iter().any(|t| t.contains("Malam")),
        "peek tanpa lirik harus menampilkan judul lagu, dapat {texts:?}"
    );
}

// ============================================================
// 5. PermissionRequest memakai MORPH_OPEN_W/H & frame pertama anim_dt = 0
// ============================================================

#[test]
fn permission_request_memakai_morph_open_tanpa_lompat_50ms() {
    let (ctx, hover, mut app) = test_app();
    app.open.target = 0.0;
    app.open.pos = 0.0;
    app.open.set_spec(MORPH_CLOSE_W);
    app.open_h.target = 0.0;
    app.open_h.pos = 0.0;
    app.open_h.set_spec(MORPH_CLOSE_H);
    app.last_frame = Instant::now() - Duration::from_secs(1);

    let (ipc_tx, ipc_rx) = channel();
    app.ipc.rx = ipc_rx;
    let (resp_tx, _resp_rx) = sync_channel::<PermissionDecision>(1);
    let req = sample_permission_req();
    ipc_tx
        .send(IpcEvent::PermissionRequest {
            request_id: req.request_id,
            tool_name: req.tool_name,
            tool_input: req.tool_input,
            suggestions: req.suggestions,
            session_title: req.session_title,
            responder: resp_tx,
        })
        .unwrap();

    let _ = ctx.run(Default::default(), |ctx| {
        app.update_frame(ctx);
    });

    assert_eq!(app.open.target, 1.0);
    assert_eq!(app.open_h.target, 1.0);
    assert_eq!(app.current_page, NotchPage::Agent);
    assert_eq!(
        app.open.pos, 0.0,
        "frame pertama PermissionRequest harus memakai anim_dt = 0 (tanpa lompatan 50ms)"
    );
    assert_eq!(app.open_h.pos, 0.0);

    // Bandingkan langkah pegas dengan referensi MORPH_OPEN_W/H vs MORPH_CLOSE_W/H.
    let mut ref_open_w = Spring::from_spec(0.0, MORPH_OPEN_W);
    ref_open_w.target = 1.0;
    ref_open_w.step(0.05);
    let mut ref_close_w = Spring::from_spec(0.0, MORPH_CLOSE_W);
    ref_close_w.target = 1.0;
    ref_close_w.step(0.05);
    app.open.step(0.05);
    assert!(
        (app.open.pos - ref_open_w.pos).abs() < 1e-4,
        "open harus memakai MORPH_OPEN_W: got {}, expected {}",
        app.open.pos,
        ref_open_w.pos
    );
    assert!((app.open.pos - ref_close_w.pos).abs() > 1e-3);

    let mut ref_open_h = Spring::from_spec(0.0, MORPH_OPEN_H);
    ref_open_h.target = 1.0;
    ref_open_h.step(0.05);
    app.open_h.step(0.05);
    assert!(
        (app.open_h.pos - ref_open_h.pos).abs() < 1e-4,
        "open_h harus memakai MORPH_OPEN_H: got {}, expected {}",
        app.open_h.pos,
        ref_open_h.pos
    );

    // Bila panel sudah menuju terbuka, PermissionRequest kedua tidak boleh mengganggu gerak.
    let (resp_tx2, _resp_rx2) = sync_channel::<PermissionDecision>(1);
    app.open.target = 1.0;
    app.open_h.target = 1.0;
    app.open.pos = 0.6;
    app.open_h.pos = 0.55;
    ipc_tx
        .send(IpcEvent::PermissionRequest {
            request_id: "req-2".into(),
            tool_name: "Read".into(),
            tool_input: serde_json::json!({}),
            suggestions: vec![],
            session_title: None,
            responder: resp_tx2,
        })
        .unwrap();
    let _ = hover;
    assert!(
        !app.poll_ipc(),
        "saat panel sudah terbuka, poll_ipc tidak boleh mereset anim_dt frame pertama"
    );
}

// ============================================================
// 6. reduce_motion pada maskot & next_wake
// ============================================================

#[test]
fn reduce_motion_mematikan_gerak_maskot_dan_menjaga_ekspresi_serta_timer_agent() {
    let (ctx, _hover, mut app) = test_app();
    app.reduce_motion = true;
    app.agent.active = true;
    app.settings.mini_agent = true;

    // 1. State update + palette saat reduce_motion: bounce/squish/dizzy mati, ekspresi tetap.
    let mut mascot = MascotState::new();
    mascot.reduce_motion = true;
    mascot.dizzy_timer = 2.5;
    mascot.squish.pos = 0.7;
    mascot.bounce_y = -6.0;
    let appr = AgentStatus::AwaitingApproval(sample_permission_req());
    let (col, _, eye) = mascot.get_palette(&appr, true);
    assert_eq!(eye, EyeStyle::Wide, "ekspresi AwaitingApproval harus tetap Wide meski dizzy_timer > 0");
    assert_eq!(col, egui::Color32::from_rgb(245, 158, 11));

    mascot.trigger_squish(1.0);
    assert_eq!(mascot.squish.pos, 1.0);
    assert_eq!(mascot.dizzy_timer, 0.0);

    mascot.update(0.016, 2.5, Some(pos2(120.0, 40.0)), pos2(50.0, 50.0), &appr, true);
    assert_eq!(mascot.bounce_y, 0.0);
    assert!(mascot.particles.is_empty());

    // 2. Render draw_card dengan t != 0 dan status Error/ToolRunning tidak bergetar/bergeser.
    let card_rect = Rect::from_center_size(pos2(100.0, 100.0), vec2(40.0, 40.0));
    let err_status = AgentStatus::Error {
        message: "boom".into(),
        timestamp: 0,
    };
    let out = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0))),
            ..Default::default()
        },
        |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            MascotRenderer::draw_card(&p, card_rect, &mascot, &err_status, true, 1.23);
        },
    );
    let body_center = out
        .shapes
        .iter()
        .find_map(|cs| polygon_center(&cs.shape))
        .expect("tubuh maskot harus digambar");
    assert!(
        (body_center.x - card_rect.center().x).abs() < 0.05
            && (body_center.y - card_rect.center().y).abs() < 0.05,
        "pusat maskot tidak boleh bergeser saat reduce_motion: {body_center:?} vs {:?}",
        card_rect.center()
    );

    // 3. next_wake pada reduce_motion tidak kembali 16/32ms hanya untuk gerak maskot.
    app.agent = AgentState {
        active: true,
        status: AgentStatus::AwaitingApproval(sample_permission_req()),
        ..Default::default()
    };
    assert!(
        app.next_wake(0) >= Duration::from_millis(500),
        "AwaitingApproval + reduce_motion tidak boleh bangun 16ms"
    );

    app.agent.status = AgentStatus::Idle;
    assert!(
        app.next_wake(0) >= Duration::from_millis(500),
        "Idle maskot + reduce_motion tidak boleh bangun 32ms"
    );

    app.mascot.dizzy_timer = 2.0;
    assert!(
        app.next_wake(0) >= Duration::from_millis(500),
        "dizzy_timer + reduce_motion tidak boleh bangun 16ms"
    );

    // Timer teks ToolRunning tetap berjalan (500ms, bukan 32ms).
    app.agent.status = AgentStatus::ToolRunning {
        tool: "cargo".into(),
        input: serde_json::json!({}),
        start_time: 0,
    };
    assert_eq!(app.next_wake(0), Duration::from_millis(500));
}
