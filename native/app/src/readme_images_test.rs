//! Gambar README, dirender dari kode aplikasi dengan data contoh.
//!
//! Perbarui setiap tampilan berubah:
//! `NOKTAH_README_DIR=../../docs cargo test -p noktah-native readme_images_test`
//! (jalur relatif dihitung dari `native/app`). Tanpa variabel itu tes hanya
//! memastikan setiap adegan bisa digambar.

use crate::app::*;
use crate::presentation::layout;
use crate::ui_render_test::{base, raster_ke, upd, vis};
use eframe::egui::{self, pos2, vec2, Color32, Rect};
use noktah_core::model::*;
use std::collections::HashMap;

const S: f32 = 2.0;

/// Latar mirip wallpaper: gradasi tenang supaya tepi notch hitam terlihat di
/// GitHub mode terang maupun gelap.
fn wallpaper(w: usize, h: usize) -> Vec<[f32; 3]> {
    let (atas, bawah) = ([126f32, 158.0, 160.0], [214f32, 203.0, 180.0]);
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let t = (y * 0.75 + x * 0.25).clamp(0.0, 1.0);
            std::array::from_fn(|k| atas[k] + (bawah[k] - atas[k]) * t)
        })
        .collect()
}

/// Sampul contoh: matahari di atas bukit, digambar dari rumus.
fn sampul(ctx: &egui::Context) -> egui::TextureHandle {
    const N: usize = 96;
    let px = (0..N * N)
        .map(|i| {
            let (x, y) = ((i % N) as f32 / N as f32, (i / N) as f32 / N as f32);
            let bukit = 0.68 + 0.08 * (x * 7.0).sin();
            let bukit_depan = 0.82 + 0.05 * (x * 5.0 + 2.0).cos();
            if y > bukit_depan {
                Color32::from_rgb(18, 74, 78)
            } else if y > bukit {
                Color32::from_rgb(34, 122, 122)
            } else if (x - 0.62).hypot(y - 0.42) < 0.17 {
                Color32::from_rgb(255, 214, 140)
            } else {
                let t = y / 0.7;
                let c = |a: f32, b: f32| (a + (b - a) * t) as u8;
                Color32::from_rgb(c(94.0, 244.0), c(196.0, 178.0), c(190.0, 140.0))
            }
        })
        .collect();
    ctx.load_texture(
        "sampul",
        egui::ColorImage { size: [N, N], pixels: px },
        egui::TextureOptions::LINEAR,
    )
}

fn render(
    nama: &str,
    ukuran: egui::Vec2,
    atur: impl FnOnce(&mut Noktah),
    gambar: impl Fn(&mut Noktah, &egui::Context),
) {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(S);
    crate::presentation::fonts::install(&ctx);
    let mut a = base(&ctx);
    a.media.playing = true;
    a.levels = [0.55, 0.9, 0.7, 0.4];
    a.renderer = "GPU contoh".into();
    a.sys.history = (0..40)
        .map(|i| 34.0 + 12.0 * (i as f32 * 0.45).sin() + 6.0 * (i as f32 * 1.3).cos())
        .collect();
    if let Some(w) = &mut a.weather_now {
        w.place = "Jakarta".into();
    }
    for (i, arti) in [
        "Cahaya pagi sampai ke jendela",
        "Mulai berjalan dengan langkah kecil",
        "Sambil mendengar suara angin",
        "Ayo bentangkan peta hari ini",
        "Walau hujan, mari tersenyum",
        "Tidak perlu terburu-buru",
        "Menatap langit yang sama",
        "Besok bertemu lagi di sini",
    ]
    .into_iter()
    .enumerate()
    {
        a.lyrics[i].translation = Some(arti.into());
    }
    a.art = Some(sampul(&ctx));
    atur(&mut a);
    vis(&ctx, &a);

    let mut tx = HashMap::new();
    let mut akhir = None;
    for i in 0..14 {
        let mut inp = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), ukuran)),
            time: Some(i as f64 * 0.3),
            ..Default::default()
        };
        inp.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(S);
        a.lyric_scroll_pos = a.lyric_target_scroll;
        let o = ctx.run(inp, |c| gambar(&mut a, c));
        upd(&mut tx, &o.textures_delta);
        akhir = Some(o);
    }
    let prims = ctx.tessellate(akhir.unwrap().shapes, S);
    let Ok(dir) = std::env::var("NOKTAH_README_DIR") else {
        return;
    };
    let (w, h) = ((ukuran.x * S) as usize, (ukuran.y * S) as usize);
    raster_ke(&format!("{dir}/{nama}.png"), wallpaper(w, h), &prims, &tx, w, h, S);
}

/// Panel terbuka. `dock` 1.0 = navbar tampil.
fn panel(nama: &str, dock: f32, atur: impl FnOnce(&mut Noktah)) {
    let luar = vec2(layout::OPEN_W, layout::OPEN_H + 46.0 * dock);
    render(
        nama,
        vec2(layout::OPEN_W + 40.0, luar.y + 16.0),
        |a| {
            a.dock_open.pos = dock;
            a.dock_open.target = dock;
            atur(a);
        },
        move |a, c| {
            let dasar = Rect::from_min_size(pos2(20.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H));
            let outer = Rect::from_min_size(dasar.min, luar);
            a.draw_shell(c, outer);
            a.draw_panel(c, dasar, outer, 1.0);
        },
    );
}

/// Notch tertutup, selebar yang dipakai aplikasi untuk setelan itu.
fn pil(nama: &str, atur: impl FnOnce(&mut Noktah)) {
    render(
        nama,
        vec2(layout::OPEN_W + 40.0, 54.0),
        |a| {
            for s in [&mut a.open, &mut a.open_h] {
                s.target = 0.0;
                s.snap();
            }
            atur(a);
        },
        |a, c| {
            let w = a.compute_pill_target();
            let x = (layout::OPEN_W + 40.0 - w) * 0.5;
            a.draw_shell(c, Rect::from_min_size(pos2(x, 0.0), vec2(w, 38.0)));
        },
    );
}

#[test]
fn halaman() {
    panel("home", 1.0, |a| a.current_page = NotchPage::Home);
    panel("music", 0.0, |a| a.current_page = NotchPage::Music);
    panel("music-lyrics", 0.0, |a| {
        a.current_page = NotchPage::Music;
        a.settings.lyrics_translate = true;
        a.settings.lyrics_full = true;
        a.lyrics_full_anim.target = 1.0;
        a.lyrics_full_anim.snap();
    });
    panel("system", 0.0, |a| a.current_page = NotchPage::System);
}

#[test]
fn halaman_kerja() {
    let tugas = |a: &mut Noktah| {
        a.todos = vec![
            Todo::new("1", "Kirim revisi laporan praktikum", 1),
            Todo::new("2", "Balas email klien", 2),
            Todo::new("3", "Olahraga sore", 3),
        ];
        a.todos[0].due_at = Some(chrono::Local::now().timestamp_millis() + 3_600_000);
    };
    panel("tasks", 0.0, |a| {
        a.current_page = NotchPage::Tasks;
        tugas(a);
    });
    panel("focus", 0.0, |a| {
        a.current_page = NotchPage::Pomodoro;
        tugas(a);
        a.pomodoro.running = true;
        a.pomodoro.remaining_secs = 18 * 60 + 42;
        a.pomodoro.sessions_today = 2;
        a.pomodoro.focus_secs_today = 50 * 60;
        a.pomodoro.linked_task_id = Some("1".into());
        a.pomodoro.linked_task_title = Some("Kirim revisi laporan praktikum".into());
    });
}

#[test]
fn halaman_ai() {
    panel("ask", 0.0, |a| {
        a.current_page = NotchPage::Ask;
        a.api_key = "contoh".into();
    });
    panel("agent", 0.0, |a| {
        let izin = PermissionRequest {
            request_id: "r".into(),
            tool_name: "Bash".into(),
            tool_input: serde_json::json!({"command": "cargo test --workspace"}),
            suggestions: vec![],
            session_title: Some("proyek-web".into()),
        };
        a.current_page = NotchPage::Agent;
        a.agent.active = true;
        a.agent.status = AgentStatus::AwaitingApproval(izin.clone());
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        a.pending_permissions.push_back(QueuedPermission { request: izin, responder: tx });
    });
}

#[test]
fn setelan() {
    render(
        "settings",
        vec2(740.0, 520.0),
        |a| {
            a.settings_tab = SettingsTab::Display;
            a.show_settings = true;
            a.settings.notch_move_enabled = true;
        },
        |a, c| {
            a.draw_settings_window(c);
        },
    );
}

#[test]
fn baris_minimized() {
    use noktah_core::settings::MiniPreset;
    let preset = |a: &mut Noktah, p: MiniPreset| {
        a.settings.apply_preset(p);
        a.settings.mini_cpu = false;
        a.settings.mini_ram = false;
        a.settings.lyrics_romaji = false;
        a.settings.lyrics_translate = true;
    };
    pil("pill-playing", |a| {
        preset(a, MiniPreset::ModeLirik);
        a.agent.active = true;
        a.agent.status = AgentStatus::PromptSubmitted { prompt: "Halo".into(), timestamp: 0 };
    });
    pil("pill-idle", |a| {
        a.media.active = false;
        a.media.playing = false;
    });
}
