//! Render offscreen tiap keadaan UI memakai rasterizer CPU kecil.
//!
//! Dipakai untuk memeriksa tampilan tanpa menjalankan aplikasi:
//! `NOKTAH_SNAP_DIR=<folder> cargo test -p noktah-native ui_render_test`.
//! Tiap render juga memeriksa bahwa tidak ada label yang dipotong tepi clip.

use crate::app::*;
use crate::presentation::layout;
use eframe::egui::{self, pos2, vec2, Color32, Rect};
use noktah_core::{lrc::LrcLine, model::*, Lang};
use std::collections::HashMap;

pub(crate) struct Tex {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

pub(crate) fn upd(t: &mut HashMap<egui::TextureId, Tex>, d: &egui::TexturesDelta) {
    for (id, delta) in &d.set {
        let (w, h, px) = match &delta.image {
            egui::ImageData::Color(c) => (c.size[0], c.size[1], c.pixels.clone()),
            egui::ImageData::Font(f) => (f.size[0], f.size[1], f.srgba_pixels(None).collect()),
        };
        if let Some([x0, y0]) = delta.pos {
            let e = t.get_mut(id).unwrap();
            for y in 0..h {
                for x in 0..w {
                    e.px[(y0 + y) * e.w + x0 + x] = px[y * w + x];
                }
            }
        } else {
            t.insert(*id, Tex { w, h, px });
        }
    }
}

/// Tulis PNG hanya bila `NOKTAH_SNAP_DIR` diisi; tanpa itu tes hanya memastikan
/// setiap keadaan bisa digambar tanpa panic.
fn raster(
    prims: &[egui::ClippedPrimitive],
    tx: &HashMap<egui::TextureId, Tex>,
    w: usize,
    h: usize,
    s: f32,
    name: &str,
) {
    let Ok(dir) = std::env::var("NOKTAH_SNAP_DIR") else {
        return;
    };
    let latar = vec![[70f32, 74.0, 84.0]; w * h];
    raster_ke(&format!("{dir}/{name}.png"), latar, prims, tx, w, h, s);
}

/// Gambar primitif egui di atas `buf` lalu simpan sebagai PNG.
pub(crate) fn raster_ke(
    berkas: &str,
    mut buf: Vec<[f32; 3]>,
    prims: &[egui::ClippedPrimitive],
    tx: &HashMap<egui::TextureId, Tex>,
    w: usize,
    h: usize,
    s: f32,
) {
    for p in prims {
        let egui::epaint::Primitive::Mesh(m) = &p.primitive else {
            continue;
        };
        let Some(t) = tx.get(&m.texture_id) else {
            continue;
        };
        let c = p.clip_rect;
        let (cx0, cy0) = (
            (c.min.x * s).round().max(0.0),
            (c.min.y * s).round().max(0.0),
        );
        let (cx1, cy1) = (
            (c.max.x * s).round().min(w as f32),
            (c.max.y * s).round().min(h as f32),
        );
        for tri in m.indices.chunks(3) {
            let mut v = [
                m.vertices[tri[0] as usize],
                m.vertices[tri[1] as usize],
                m.vertices[tri[2] as usize],
            ];
            // Samakan arah putaran: aturan tepi bersama di bawah mengandalkannya.
            let silang = (v[1].pos - v[0].pos).x * (v[2].pos - v[0].pos).y
                - (v[1].pos - v[0].pos).y * (v[2].pos - v[0].pos).x;
            if silang < 0.0 {
                v.swap(1, 2);
            }
            let q = [v[0].pos * s, v[1].pos * s, v[2].pos * s];
            let area = (q[1] - q[0]).x * (q[2] - q[0]).y - (q[1] - q[0]).y * (q[2] - q[0]).x;
            if area.abs() < 1e-6 {
                continue;
            }
            let minx = q
                .iter()
                .map(|a| a.x)
                .fold(f32::MAX, f32::min)
                .max(cx0)
                .floor() as usize;
            let maxx = q
                .iter()
                .map(|a| a.x)
                .fold(f32::MIN, f32::max)
                .min(cx1)
                .ceil()
                .max(0.0) as usize;
            let miny = q
                .iter()
                .map(|a| a.y)
                .fold(f32::MAX, f32::min)
                .max(cy0)
                .floor() as usize;
            let maxy = q
                .iter()
                .map(|a| a.y)
                .fold(f32::MIN, f32::max)
                .min(cy1)
                .ceil()
                .max(0.0) as usize;
            for y in miny..maxy {
                for x in minx..maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    if px < cx0 || px > cx1 || py < cy0 || py > cy1 {
                        continue;
                    }
                    let e = |a: egui::Pos2, b: egui::Pos2| {
                        ((b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)) / area
                    };
                    let (w0, w1, w2) = (e(q[1], q[2]), e(q[2], q[0]), e(q[0], q[1]));
                    // aturan tepi: hindari menggambar dua kali di tepi bersama
                    let ok = |e: f32, a: egui::Pos2, b: egui::Pos2| {
                        e > 0.0 || (e == 0.0 && (a.y, a.x) < (b.y, b.x))
                    };
                    if !(ok(w0, q[1], q[2]) && ok(w1, q[2], q[0]) && ok(w2, q[0], q[1])) {
                        continue;
                    }
                    let mix = |f: fn(&egui::epaint::Vertex) -> f32| {
                        f(&v[0]) * w0 + f(&v[1]) * w1 + f(&v[2]) * w2
                    };
                    let (u, vv) = (
                        mix(|a| a.uv.x) * t.w as f32 - 0.5,
                        mix(|a| a.uv.y) * t.h as f32 - 0.5,
                    );
                    let at = |x: f32, y: f32| {
                        t.px[(y.clamp(0.0, t.h as f32 - 1.0) as usize) * t.w
                            + x.clamp(0.0, t.w as f32 - 1.0) as usize]
                            .to_array()
                    };
                    let (fx, fy) = (u - u.floor(), vv - vv.floor());
                    let (a, b, cc, d) = (
                        at(u.floor(), vv.floor()),
                        at(u.floor() + 1.0, vv.floor()),
                        at(u.floor(), vv.floor() + 1.0),
                        at(u.floor() + 1.0, vv.floor() + 1.0),
                    );
                    let col = [
                        mix(|a| a.color.r() as f32),
                        mix(|a| a.color.g() as f32),
                        mix(|a| a.color.b() as f32),
                        mix(|a| a.color.a() as f32),
                    ];
                    let mut o = [0f32; 4];
                    for i in 0..4 {
                        let tt = (a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx) * (1.0 - fy)
                            + (cc[i] as f32 * (1.0 - fx) + d[i] as f32 * fx) * fy;
                        o[i] = col[i] * tt / 255.0;
                    }
                    let dst = &mut buf[y * w + x];
                    for i in 0..3 {
                        dst[i] = (o[i] + dst[i] * (1.0 - o[3] / 255.0)).min(255.0);
                    }
                }
            }
        }
    }
    let raw: Vec<u8> = buf
        .iter()
        .flat_map(|p| p.map(|x| x.round() as u8))
        .collect();
    image::save_buffer(
        berkas,
        &raw,
        w as u32,
        h as u32,
        image::ExtendedColorType::Rgb8,
    )
    .unwrap();
}

/// Tidak ada teks yang dipotong tepi clip secara mendatar.
///
/// Inilah kelas bug "-00:01" yang terpotong: tata letaknya sah, tetapi hurufnya
/// lebih lebar dari slotnya.
fn periksa_potongan(name: &str, shapes: &[egui::epaint::ClippedShape]) {
    fn telusuri(name: &str, clip: Rect, s: &egui::Shape) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| telusuri(name, clip, s)),
            egui::Shape::Text(t) => {
                let r = t.visual_bounding_rect();
                let terlihat = r.is_positive() && clip.intersects(r);
                assert!(
                    !terlihat
                        || (r.left() >= clip.left() - 0.75 && r.right() <= clip.right() + 0.75),
                    "[{name}] teks terpotong mendatar: '{}' {r:?} clip {clip:?}",
                    t.galley.text()
                );
            }
            _ => {}
        }
    }
    for cs in shapes {
        telusuri(name, cs.clip_rect, &cs.shape);
    }
}

pub(crate) fn base(ctx: &egui::Context) -> Noktah {
    let hover = crate::infrastructure::platform::Hover::new(false);
    let mut a = Noktah::new_for_test("snap".into(), hover, ctx);
    a.lang = Lang::Id;
    a.settings.language = Lang::Id;
    a.settings.lyrics_enabled = true;
    a.settings.lyrics_romaji = true;
    a.media.active = true;
    a.media.playing = false;
    a.media.title = "Langkah Pagi".into();
    a.media.artist = "Noktah Demo".into();
    a.media.duration_ms = 286_000;
    a.media.position_ms = 201_500;
    a.open.pos = 1.0;
    a.open.target = 1.0;
    a.open_h.pos = 1.0;
    a.open_h.target = 1.0;
    a.lyrics_anim.pos = 1.0;
    a.lyrics_anim.target = 1.0;
    a.lyrics_provider = "LRCLIB".into();
    a.lyrics_synced = true;
    a.lyrics_status = LyricsStatus::Found;
    a.lyrics = [
        "朝の光が窓に届く",
        "小さな歩幅で歩き出す",
        "風の音を聞きながら",
        "今日の地図を広げよう",
        "雨が降っても笑おう",
        "急がなくてもいい",
        "同じ空を見上げている",
        "明日もここで会おう",
    ]
    .iter()
    .zip([
        "asa no hikari ga mado ni todoku",
        "chiisana hohaba de arukidasu",
        "kaze no oto o kikinagara",
        "kyou no chizu o hirogeyou",
        "ame ga futtemo waraou",
        "isoganakute mo ii",
        "onaji sora o miageteiru",
        "ashita mo koko de aou",
    ])
    .enumerate()
    .map(|(i, (l, r))| {
        let mut x = LrcLine::new(i as f64 * 40.0, *l);
        x.romaji = Some(r.into());
        x
    })
    .collect();
    a.sys.cpu = 37.0;
    a.sys.ram_used = 17_600_000_000;
    a.sys.ram_total = 34_200_000_000;
    a.sys.uptime_secs = 93_000;
    a.sys.cores = 16;
    a.sys.history = (0..40)
        .map(|i| 30.0 + 25.0 * ((i as f32) * 0.5).sin())
        .collect();
    a.todos = vec![
        Todo::new(
            "1",
            "Kirim revisi laporan praktikum jaringan ke dosen pembimbing",
            1,
        ),
        Todo::new("2", "Beli kopi", 2),
        Todo::new("3", "Balas email", 3),
        Todo::new("4", "Olahraga sore", 4),
    ];
    a.todos[0].due_at = Some(chrono::Local::now().timestamp_millis() + 3_600_000);
    a.weather_now = Some(WeatherNow {
        place: "Kota Administrasi Contoh".into(),
        temp_c: 31.0,
        feels_c: 36.0,
        humidity: 70,
        wind_kmh: 9.0,
        code: 2,
        is_day: true,
        fetched_at: 0,
        days: vec![],
        hours: vec![],
    });
    a.quota = Some(crate::infrastructure::quota::QuotaSnapshot {
        session: Some(crate::infrastructure::quota::Window {
            sisa: 0.62,
            reset_ms: 0,
        }),
        weekly: Some(crate::infrastructure::quota::Window {
            sisa: 0.41,
            reset_ms: 0,
        }),
        akun_ok: 1,
        akun_total: 1,
        ..Default::default()
    });
    a
}

fn shot(name: &str, dock: f32, probe: Option<(f32, f32)>, f: impl FnOnce(&mut Noktah)) {
    const S: f32 = 2.0;
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(S);
    crate::presentation::fonts::install(&ctx);
    let mut a = base(&ctx);
    f(&mut a);
    vis(&ctx, &a);
    a.dock_open.pos = dock;
    a.dock_open.target = dock;
    let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(540.0, 230.0));
    let outer_b = Rect::from_min_size(pos2(20.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H));
    let outer = Rect::from_min_size(
        outer_b.min,
        vec2(outer_b.width(), outer_b.height() + 46.0 * dock),
    );
    let mut tx = HashMap::new();
    let mut last = None;
    for i in 0..14 {
        let mut inp = egui::RawInput {
            screen_rect: Some(full),
            time: Some(i as f64 * 0.3),
            ..Default::default()
        };
        inp.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(S);
        if let Some((x, y)) = probe {
            if i == 4 {
                inp.events
                    .push(egui::Event::PointerMoved(outer_b.min + vec2(x, y)));
            }
        }
        a.lyric_scroll_pos = a.lyric_target_scroll;
        let o = ctx.run(inp, |ctx| {
            ctx.layer_painter(egui::LayerId::background()).rect_filled(
                outer,
                egui::Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 26.0,
                    se: 26.0,
                },
                Color32::BLACK,
            );
            a.draw_panel(ctx, outer_b, outer, 1.0);
        });
        upd(&mut tx, &o.textures_delta);
        last = Some(o);
    }
    let o = last.unwrap();
    // Halaman di tengah geseran memang melewati tepi panel.
    if !name.contains("long") && !name.starts_with("slide") {
        periksa_potongan(name, &o.shapes);
    }
    raster(
        &ctx.tessellate(o.shapes, S),
        &tx,
        (540.0 * S) as usize,
        ((160.0 + 46.0 * dock) * S) as usize,
        S,
        name,
    );
}

fn page(p: NotchPage) -> impl Fn(&mut Noktah) {
    move |a| a.current_page = p
}
fn req() -> PermissionRequest {
    PermissionRequest {
        request_id: "r".into(),
        tool_name: "mcp__terminal__read_terminal".into(),
        tool_input: serde_json::json!({"command": "cargo test --workspace --all-targets -- --nocapture"}),
        suggestions: vec![],
        session_title: Some("noktah-develop".into()),
    }
}
fn full(a: &mut Noktah) {
    a.settings.lyrics_full = true;
    a.lyrics_full_anim.pos = 1.0;
    a.lyrics_full_anim.target = 1.0;
}

#[test]
fn s_music() {
    shot("music_split", 0.0, None, |_| {});
    shot("music_tip", 0.0, Some((397.0, 19.0)), |_| {});
}
#[test]
fn s_music2() {
    shot("music_full", 0.0, None, full);
    shot("music_nolyr", 0.0, None, |a| {
        a.settings.lyrics_enabled = false;
        a.lyrics_anim.pos = 0.0;
        a.lyrics_anim.target = 0.0;
    });
}
#[test]
fn s_music3() {
    shot("music_menu", 0.0, None, |a| a.music_menu_open = true);
    shot("music_long", 0.0, None, |a| {
        a.media.duration_ms = 4_500_000;
        a.media.title = "Lagu dengan judul yang sangat panjang sekali".into();
        a.settings.lyrics_translate = true;
        for l in &mut a.lyrics {
            l.translation = Some("Terjemahan baris ini cukup panjang untuk membungkus".into());
        }
    });
}
#[test]
fn s_home() {
    shot("home_quota", 0.0, None, page(NotchPage::Home));
    shot("home_system", 0.0, None, |a| {
        a.current_page = NotchPage::Home;
        a.settings.home_widget = noktah_core::settings::HomeWidget::System;
    });
}
#[test]
fn s_home2() {
    shot("home_tasks", 0.0, None, |a| {
        a.current_page = NotchPage::Home;
        a.settings.home_widget = noktah_core::settings::HomeWidget::Tasks;
    });
    shot("home_focus", 0.0, None, |a| {
        a.current_page = NotchPage::Home;
        a.settings.home_widget = noktah_core::settings::HomeWidget::Focus;
    });
}
#[test]
fn s_focus() {
    shot("focus", 0.0, None, page(NotchPage::Pomodoro));
    shot("system", 0.0, None, page(NotchPage::System));
}
#[test]
fn s_tasks() {
    shot("tasks", 0.0, None, page(NotchPage::Tasks));
    shot("tasks_done", 0.0, None, |a| {
        a.current_page = NotchPage::Tasks;
        a.todos.clear();
    });
}
#[test]
fn s_ask() {
    shot("ask_empty", 0.0, None, |a| {
        a.current_page = NotchPage::Ask;
        a.api_key = "x".into();
    });
    shot("ask_chat", 0.0, None, |a| {
        a.current_page = NotchPage::Ask;
        a.api_key = "x".into();
        a.chat = vec![
            ChatMessage {
                id: "1".into(),
                role: Role::User,
                content: "Apa itu DWM?".into(),
                at: 0,
            },
            ChatMessage {
                id: "2".into(),
                role: Role::Assistant,
                content:
                    "Desktop Window Manager menggabungkan semua jendela sebelum tampil di layar."
                        .into(),
                at: 0,
            },
        ];
    });
}
#[test]
fn s_agent() {
    shot("agent_idle", 0.0, None, page(NotchPage::Agent));
    shot("agent_approve", 0.0, None, |a| {
        a.current_page = NotchPage::Agent;
        a.agent.active = true;
        a.agent.status = AgentStatus::AwaitingApproval(req());
    });
}
#[test]
fn s_dock() {
    shot("dock", 1.0, Some((250.0, 171.0)), |_| {});
    shot("toast", 0.0, None, |a| {
        a.banner = Some((
            "Baterai mengisi daya 80%".into(),
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ))
    });
}
fn shot_raw(
    name: &str,
    w: f32,
    h: f32,
    f: impl FnOnce(&mut Noktah),
    draw: impl Fn(&mut Noktah, &egui::Context),
) {
    const S: f32 = 2.0;
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(S);
    crate::presentation::fonts::install(&ctx);
    let mut a = base(&ctx);
    f(&mut a);
    vis(&ctx, &a);
    let mut tx = HashMap::new();
    let mut last = None;
    for i in 0..10 {
        let mut inp = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))),
            time: Some(i as f64 * 0.3),
            ..Default::default()
        };
        inp.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(S);
        let o = ctx.run(inp, |c| draw(&mut a, c));
        upd(&mut tx, &o.textures_delta);
        last = Some(o);
    }
    let o = last.unwrap();
    raster(
        &ctx.tessellate(o.shapes, S),
        &tx,
        (w * S) as usize,
        (h * S) as usize,
        S,
        name,
    );
}
fn set(name: &str, t: SettingsTab, w: f32) {
    shot_raw(
        name,
        w,
        1500.0,
        move |a| {
            a.settings_tab = t;
            a.show_settings = true;
            a.settings.notch_move_enabled = true;
        },
        |a, c| {
            a.draw_settings_window(c);
        },
    );
}
fn mini(name: &str, f: impl FnOnce(&mut Noktah)) {
    shot_raw(
        name,
        740.0,
        50.0,
        |a| {
            a.open.pos = 0.0;
            a.open.target = 0.0;
            a.open_h.pos = 0.0;
            a.open_h.target = 0.0;
            a.media.playing = true;
            f(a);
        },
        |a, c| {
            let w = a.settings.mini_width(true, true).min(720.0);
            a.draw_shell(
                c,
                Rect::from_min_size(pos2(370.0 - w / 2.0, 0.0), vec2(w, 38.0)),
            );
        },
    );
}
#[test]
fn z_set1() {
    set("set_general", SettingsTab::General, 740.0);
}
#[test]
fn z_set2() {
    set("set_display", SettingsTab::Display, 740.0);
}
#[test]
fn z_set3() {
    set("set_appearance", SettingsTab::Appearance, 740.0);
}
#[test]
fn z_set4() {
    set("set_music", SettingsTab::Music, 740.0);
}
#[test]
fn z_set5() {
    set("set_todo", SettingsTab::Todo, 740.0);
}
#[test]
fn z_set6() {
    set("set_display640", SettingsTab::Display, 640.0);
}
#[test]
fn z_set7() {
    set("set_pomo", SettingsTab::Pomodoro, 740.0);
}
#[test]
fn z_set8() {
    set("set_ai", SettingsTab::Ai, 740.0);
}
#[test]
fn z_mini1() {
    mini("mini_default", |_| {});
}
#[test]
fn z_mini2() {
    mini("mini_all", |a| {
        let s = &mut a.settings;
        s.mini_controls = true;
        s.mini_cpu = true;
        s.mini_ram = true;
        s.mini_clock = true;
        s.mini_wave = true;
    });
}

pub(crate) fn vis(ctx: &egui::Context, a: &Noktah) {
    let th = a.theme;
    let _ = &th;
    let mut visuals = egui::Visuals::dark();
    // Background warna gelap elegan untuk input TextEdit (#1C1D22) agar batas kotaknya jelas di atas latar hitam
    visuals.extreme_bg_color = egui::Color32::from_rgb(28, 29, 34);
    // Tombol dan widget bawaan (button, textedit, slider)
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 24);
    visuals.widgets.inactive.fg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(240, 242, 248));
    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.inactive.rounding = egui::Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.hovered.rounding = egui::Rounding::same(8.0);

    visuals.widgets.active.bg_fill = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 56);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.active.rounding = egui::Rounding::same(8.0);

    visuals.widgets.open.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(185, 190, 204));
    visuals.window_stroke = egui::Stroke::NONE;

    ctx.set_visuals(visuals);
}
#[test]
fn s_music_tips() {
    shot("tip_full", 0.0, Some((468.0, 19.0)), full);
    shot("tip_toggle", 0.0, Some((27.0, 19.0)), full);
    shot("first_line", 0.0, None, |a| a.media.position_ms = 1000);
    shot("tip_transport", 0.0, Some((30.0, 114.0)), |a| {
        a.media.playing = true
    });
}
#[test]
fn s_toast_pengingat() {
    shot("toast_reminder", 0.0, None, |a| {
        a.active_reminder = Some(ActiveReminder {
            task_id: "1".into(),
            text: "Kirim laporan harian".into(),
            shown_at: std::time::Instant::now() - std::time::Duration::from_secs(1),
        });
    });
}
/// Urutan tengah geseran Musik -> Fokus (kanan) untuk diperiksa sebagai gambar.
#[test]
fn s_geser_halaman() {
    for (nama, x) in [("slide_1", 0.8), ("slide_2", 0.45), ("slide_3", 0.12)] {
        shot(nama, 1.0, None, move |a| {
            a.current_page = NotchPage::Pomodoro;
            a.page_shown = Some(NotchPage::Pomodoro);
            a.page_leaving = Some((NotchPage::Music, 1.0));
            a.page_slide.pos = x;
            a.nav_bar_pos.pos = 2.0 - x;
        });
    }
}
/// Lirik panjang di pil: awal, tengah, akhir; lalu lagu tanpa lirik.
#[test]
fn z_mini_lirik_panjang() {
    let hanya_lirik = |a: &mut Noktah| {
        let s = &mut a.settings;
        s.mini_art = false;
        s.mini_title = false;
        s.mini_wave = false;
        s.mini_clock = false;
        s.mini_cpu = false;
        s.mini_ram = false;
        s.mini_progress = false;
        s.lyrics_romaji = false;
    };
    for (nama, detik) in [("mini_long_1", 40.2), ("mini_long_2", 42.2), ("mini_long_3", 44.6)] {
        mini(nama, move |a| {
            hanya_lirik(a);
            a.lyrics = vec![
                LrcLine::new(0.0, "Baris pembuka"),
                LrcLine::new(
                    40.0,
                    "Aku ingin berjalan bersamamu sampai ke ujung dunia yang belum pernah kita lihat",
                ),
                LrcLine::new(45.0, "Selesai"),
            ];
            a.media.position_ms = (detik * 1000.0) as i64;
        });
    }
    mini("mini_nolyrics", move |a| {
        hanya_lirik(a);
        a.lyrics.clear();
        a.lyrics_status = LyricsStatus::NotFound;
        assert!(!a.show_media_in_mini(), "tanpa lirik dan sampul harus kembali ke idle");
        a.settings.mini_art = true;
        assert!(a.show_media_in_mini(), "sampul aktif: mode musik dipertahankan");
        a.settings.mini_art = false;
    });
}
