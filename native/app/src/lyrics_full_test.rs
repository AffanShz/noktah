//! Uji regresi mode lirik penuh (`lyrics_full`) di halaman Musik.

#[cfg(test)]
mod tests {
    use crate::app::{LyricsStatus, Noktah, NotchPage};
    use crate::infrastructure::lyrics_client::LyricsHandle;
    use crate::infrastructure::music::{Cmd, MusicHandle};
    use crate::presentation::layout;
    use crate::presentation::pages::music::LYRIC_HEADER_H;
    use crate::presentation::style;
    use eframe::egui::{self, pos2, Event, Id, PointerButton, Pos2, RawInput, Rect};
    use noktah_core::lrc::LrcLine;
    use noktah_core::Lang;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(layout::OPEN_W, layout::OPEN_H));
    const CONTENT: Rect =
        Rect::from_min_max(pos2(16.0, 8.0), pos2(layout::OPEN_W - 16.0, layout::CONTENT_BOTTOM));

    fn collect_text_shapes(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                out.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_text_shapes(s, out);
                }
            }
            _ => {}
        }
    }

    fn collect_all_texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes(&cs.shape, &mut texts);
        }
        texts
    }

    fn run_page_frame(ctx: &egui::Context, app: &mut Noktah, events: Vec<Event>) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(Id::new("lyrics_full_test_page"))
                    .fixed_pos(CONTENT.min)
                    .constrain(false)
                    .show(ctx, |ui| {
                        let mut page_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(CONTENT)
                                .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        );
                        page_ui.set_clip_rect(CONTENT);
                        app.draw_page_music(&mut page_ui, CONTENT);
                    });
            },
        )
    }

    fn simulate_click(ctx: &egui::Context, app: &mut Noktah, pos: Pos2) {
        let press = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let release = vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_page_frame(ctx, app, press);
        let _ = run_page_frame(ctx, app, release);
        let _ = run_page_frame(ctx, app, vec![]);
    }

    fn make_app(
        ctx: &egui::Context,
        lang: Lang,
    ) -> (
        Noktah,
        std::sync::mpsc::Receiver<Cmd>,
        std::sync::mpsc::Receiver<crate::infrastructure::lyrics_client::Request>,
    ) {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        let (music_cmd_tx, music_cmd_rx) = channel();
        let (_, music_upd_rx) = channel();
        app.music = MusicHandle {
            rx: music_upd_rx,
            tx: music_cmd_tx,
        };
        let (lyr_req_tx, lyr_req_rx) = channel();
        let (_, lyr_res_rx) = channel();
        app.lyrics_client = LyricsHandle {
            rx: lyr_res_rx,
            tx: lyr_req_tx,
            latest_gen: Arc::new(AtomicU64::new(0)),
        };

        app.lang = lang;
        app.settings.language = lang;
        app.current_page = NotchPage::Music;
        app.settings.lyrics_enabled = true;
        app.settings.lyrics_full = false;
        app.media.active = true;
        app.media.playing = true;
        app.media.title = "Judul Lagu Uji Unik".into();
        app.media.artist = "Artis Uji Unik".into();
        app.media.duration_ms = 180_000;
        app.media.position_ms = 16_000;
        app.open.pos = 1.0;
        app.open.target = 1.0;
        app.open_h.pos = 1.0;
        app.open_h.target = 1.0;
        app.lyrics_anim.pos = 1.0;
        app.lyrics_anim.target = 1.0;
        app.lyrics_full_anim.pos = 0.0;
        app.lyrics_full_anim.target = 0.0;
        app.lyrics_provider = "LRCLIB".into();
        app.lyrics_synced = true;
        app.lyrics_status = LyricsStatus::Found;
        app.lyrics = (0..8)
            .map(|i| {
                LrcLine::new(
                    i as f64 * 4.0,
                    &format!(
                        "Baris lirik nomor {i} yang cukup panjang untuk membungkus berbeda antara mode split dan penuh"
                    ),
                )
            })
            .collect();
        (app, music_cmd_rx, lyr_req_rx)
    }

    fn set_full_settled(app: &mut Noktah, full: bool) {
        app.settings.lyrics_full = full;
        let v = if full { 1.0 } else { 0.0 };
        app.lyrics_full_anim.pos = v;
        app.lyrics_full_anim.target = v;
    }

    fn transport_lyrics_center() -> Pos2 {
        let body_h = CONTENT.height();
        pos2(CONTENT.left() + 14.0, CONTENT.top() + body_h - 18.0)
    }

    fn header_lyrics_center() -> Pos2 {
        pos2(CONTENT.left() + 11.0, CONTENT.top() + LYRIC_HEADER_H * 0.5)
    }

    #[test]
    fn toggle_bolak_balik_dari_split_ke_penuh_dan_kembali() {
        let ctx = egui::Context::default();
        let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);

        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let _ = run_page_frame(&ctx, &mut app, vec![]);

        // Dari mode split -> klik tombol lirik di baris transport.
        simulate_click(&ctx, &mut app, transport_lyrics_center());
        assert!(app.settings.lyrics_enabled, "tombol lirik tidak boleh mematikan lirik");
        assert!(app.settings.lyrics_full, "klik dari split harus menyalakan lyrics_full");

        // Simulasikan pegas sudah selesai menuju penuh.
        set_full_settled(&mut app, true);
        let _ = run_page_frame(&ctx, &mut app, vec![]);

        // Dari mode penuh -> klik tombol toggle di header lirik untuk kembali.
        simulate_click(&ctx, &mut app, header_lyrics_center());
        assert!(app.settings.lyrics_enabled, "kembali ke split harus tetap menyalakan lirik");
        assert!(!app.settings.lyrics_full, "klik dari penuh harus mematikan lyrics_full");
    }

    #[test]
    fn dari_lyrics_enabled_false_menyalakan_keduanya_dan_memicu_fetch() {
        let ctx = egui::Context::default();
        let (mut app, _music_rx, lyr_rx) = make_app(&ctx, Lang::Id);
        app.settings.lyrics_enabled = false;
        app.settings.lyrics_full = false;
        app.lyrics.clear();
        app.lyrics_for.clear();
        app.lyrics_status = LyricsStatus::Idle;
        app.lyrics_anim.pos = 0.0;
        app.lyrics_anim.target = 0.0;

        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let out = run_page_frame(&ctx, &mut app, vec![]);
        let texts = collect_all_texts(&out);
        let pos = transport_lyrics_center();
        simulate_click(&ctx, &mut app, pos);

        assert!(
            app.settings.lyrics_enabled,
            "harus menyalakan lyrics_enabled (pos={pos:?}, texts={texts:?})"
        );
        assert!(app.settings.lyrics_full, "harus menyalakan lyrics_full");
        assert_eq!(
            app.lyrics_status,
            LyricsStatus::Searching,
            "harus memulai pencarian lirik"
        );
        let req = lyr_rx
            .try_recv()
            .expect("harus mengirim request pengambilan lirik ke worker");
        assert_eq!(
            req.track_id,
            format!("{}|{}", app.media.title, app.media.artist)
        );
    }

    #[test]
    fn mode_penuh_lebih_lebar_tanpa_pemutar_dan_transport_tidak_bisa_diklik() {
        let ctx = egui::Context::default();
        let (mut app, music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);

        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let out_split = run_page_frame(&ctx, &mut app, vec![]);
        let texts_split = collect_all_texts(&out_split);
        assert!(
            texts_split.iter().any(|(t, _)| t.contains("Judul Lagu Uji")),
            "mode split harus menggambar judul lagu: {texts_split:?}"
        );
        let max_lyric_w_split = texts_split
            .iter()
            .filter(|(t, _)| t.contains("Baris lirik nomor"))
            .map(|(_, r)| r.width())
            .fold(0.0_f32, f32::max);

        // Masuk ke mode penuh.
        set_full_settled(&mut app, true);
        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let out_full = run_page_frame(&ctx, &mut app, vec![]);
        let texts_full = collect_all_texts(&out_full);

        assert!(
            !texts_full.iter().any(|(t, _)| t.contains("Judul Lagu Uji")),
            "mode penuh tidak boleh menggambar judul lagu: {texts_full:?}"
        );
        assert!(
            !texts_full.iter().any(|(t, _)| t.contains("Artis Uji Unik")),
            "mode penuh tidak boleh menggambar artis: {texts_full:?}"
        );
        let max_lyric_w_full = texts_full
            .iter()
            .filter(|(t, _)| t.contains("Baris lirik nomor"))
            .map(|(_, r)| r.width())
            .fold(0.0_f32, f32::max);
        assert!(
            max_lyric_w_full > max_lyric_w_split + 40.0,
            "baris lirik mode penuh harus jauh lebih lebar: split={max_lyric_w_split} full={max_lyric_w_full}"
        );

        // Klik di bekas posisi Prev, Play, Next, dan tombol lirik transport.
        let body_h = CONTENT.height();
        let ty = CONTENT.top() + body_h - 18.0;
        for cx in [14.0_f32, 66.0, 122.0, 178.0] {
            let p = pos2(CONTENT.left() + cx, ty);
            simulate_click(&ctx, &mut app, p);
        }
        let mut saw_seek = false;
        while let Ok(cmd) = music_rx.try_recv() {
            match cmd {
                Cmd::Seek(_) => saw_seek = true,
                Cmd::PlayPause => panic!(
                    "klik di bekas area transport saat mode penuh tidak boleh mengirim PlayPause"
                ),
                Cmd::Next => panic!(
                    "klik di bekas area transport saat mode penuh tidak boleh mengirim Next"
                ),
                Cmd::Prev => panic!(
                    "klik di bekas area transport saat mode penuh tidak boleh mengirim Prev"
                ),
            }
        }
        assert!(
            saw_seek,
            "klik pada baris lirik di bawah area penuh tetap harus mengirim Cmd::Seek"
        );
        assert!(
            app.settings.lyrics_full,
            "klik di bekas tombol lirik transport saat mode penuh tidak boleh membalik lyrics_full"
        );

        // Dengan lirik kosong, klik di bekas tombol transport tidak mengirim perintah apa pun.
        app.lyrics.clear();
        app.lyrics_status = LyricsStatus::NotFound;
        let _ = run_page_frame(&ctx, &mut app, vec![]);
        for cx in [14.0_f32, 66.0, 122.0, 178.0] {
            simulate_click(&ctx, &mut app, pos2(CONTENT.left() + cx, ty));
        }
        assert!(
            music_rx.try_recv().is_err(),
            "mode penuh tanpa lirik tidak boleh mengirim perintah media di area transport"
        );
        assert!(app.settings.lyrics_full);
    }

    #[test]
    fn transisi_tengah_dan_overshoot_tidak_panic_dan_muat_dalam_batas() {
        for pos in [0.0_f32, 0.3, 0.7, 1.0, -0.2, 1.4] {
            let ctx = egui::Context::default();
            let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
            app.reduce_motion = false;
            app.settings.lyrics_full = pos >= 0.5;
            app.lyrics_full_anim.pos = pos;
            app.lyrics_full_anim.target = if pos >= 0.5 { 1.0 } else { 0.0 };

            let _ = run_page_frame(&ctx, &mut app, vec![]);
            let out = run_page_frame(&ctx, &mut app, vec![]);
            let texts = collect_all_texts(&out);
            for (t, r) in &texts {
                // Di tengah transisi teks sudah disusun untuk lebar tujuan dan
                // kelebihannya ditutup clip; itu diperiksa terpisah di bawah.
                let diam = pos <= 0.0 || pos >= 1.0;
                if t.contains("Baris lirik nomor") {
                    if !diam {
                        continue;
                    }
                    assert!(
                        r.left() >= CONTENT.left() - 1.0 && r.right() <= CONTENT.right() + 1.0,
                        "teks lirik keluar batas horizontal (pos={pos}): '{t}' {r:?} vs {CONTENT:?}"
                    );
                } else {
                    assert!(
                        r.bottom() <= CONTENT.bottom() + 1.5,
                        "teks keluar batas bawah (pos={pos}): '{t}' {r:?} vs {CONTENT:?}"
                    );
                }
            }
            for cs in &out.shapes {
                let mut isi = Vec::new();
                collect_text_shapes(&cs.shape, &mut isi);
                if isi.iter().any(|(t, _)| t.contains("Baris lirik nomor")) {
                    assert!(
                        cs.clip_rect.left() >= CONTENT.left() - 1.0
                            && cs.clip_rect.right() <= CONTENT.right() + 1.0,
                        "clip lirik keluar panel (pos={pos}): {:?}",
                        cs.clip_rect
                    );
                }
            }
        }
    }

    #[test]
    fn kontrol_pemutar_yang_memudar_tidak_menerima_klik() {
        let ctx = egui::Context::default();
        let (mut app, music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
        app.reduce_motion = false;
        app.settings.lyrics_full = true;
        app.lyrics_full_anim.pos = 0.7;
        app.lyrics_full_anim.target = 1.0;
        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let y = transport_lyrics_center().y;
        for x in [transport_lyrics_center().x, CONTENT.left() + 40.0] {
            simulate_click(&ctx, &mut app, pos2(x, y));
        }
        assert!(app.settings.lyrics_full, "tombol memudar tidak boleh membalik mode");
        assert!(music_rx.try_recv().is_err(), "transport memudar tidak boleh mengirim perintah");
    }

    #[test]
    fn header_toggle_tidak_bertabrakan_dengan_chip_dan_empty_states_tetap_ada_tombol_kembali() {
        // Semua chip aktif sekaligus (R, T, Pin, Offset).
        let ctx = egui::Context::default();
        let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::En);
        app.lyrics = vec![LrcLine::new(0.0, "君の名前を呼ぶたびに")];
        app.toggle_pin_lyric(&app.lyrics[0].clone());
        set_full_settled(&mut app, true);

        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let out = run_page_frame(&ctx, &mut app, vec![]);
        let texts = collect_all_texts(&out);
        let toggle_rect = Rect::from_center_size(header_lyrics_center(), egui::vec2(22.0, 22.0));
        for (t, r) in &texts {
            if r.top() < CONTENT.top() + LYRIC_HEADER_H {
                assert!(
                    !toggle_rect.intersects(*r),
                    "tombol kembali header bertabrakan dengan chip '{t}': toggle={toggle_rect:?} chip={r:?}"
                );
            }
        }

        // Empty / Searching / NotFound / No Track.
        for (status, has_media, key) in [
            (LyricsStatus::Searching, true, "music.searching"),
            (LyricsStatus::NotFound, true, "music.no_lyrics"),
            (LyricsStatus::Idle, false, "music.lyrics_idle"),
        ] {
            let ctx = egui::Context::default();
            let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
            app.lyrics.clear();
            app.lyrics_status = status;
            app.media.active = has_media;
            set_full_settled(&mut app, true);

            let _ = run_page_frame(&ctx, &mut app, vec![]);
            let out = run_page_frame(&ctx, &mut app, vec![]);
            let texts = collect_all_texts(&out);
            let expected = noktah_core::i18n::t(Lang::Id, key);
            assert!(
                texts.iter().any(|(t, _)| t == expected),
                "pesan '{expected}' harus tampil di mode penuh ({status:?})"
            );
            simulate_click(&ctx, &mut app, header_lyrics_center());
            assert!(
                !app.settings.lyrics_full,
                "tombol kembali di mode penuh kosong ({status:?}) harus mengembalikan ke split"
            );
        }
    }

    #[test]
    fn mode_penuh_lirik_memakai_tinggi_penuh_tanpa_menyentuh_tombol_dan_chip() {
        let ctx = egui::Context::default();
        let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
        app.reduce_motion = true;
        app.lyrics = (0..8)
            .map(|i| {
                LrcLine::new(
                    i as f64 * 4.0,
                    &format!("君の名前を呼ぶたびに胸が熱くなるこの夜の向こう側へ {i}"),
                )
            })
            .collect();
        set_full_settled(&mut app, true);
        for _ in 0..4 {
            let _ = run_page_frame(&ctx, &mut app, vec![]);
        }
        let out = run_page_frame(&ctx, &mut app, vec![]);
        let tombol = Rect::from_center_size(header_lyrics_center(), egui::vec2(22.0, 22.0));
        let texts = collect_all_texts(&out);
        let chip_kiri = texts
            .iter()
            .filter(|(t, _)| t == "R" || t == "T" || t == "±0")
            .map(|(_, r)| r.left())
            .fold(f32::MAX, f32::min);
        assert!(chip_kiri < CONTENT.right(), "chip R/T harus tampil: {texts:?}");
        let mut n = 0;
        for cs in &out.shapes {
            let mut isi = Vec::new();
            collect_text_shapes(&cs.shape, &mut isi);
            for (_, r) in isi.iter().filter(|(t, _)| t.contains("君の名前")) {
                n += 1;
                assert!(r.left() >= tombol.right(), "lirik menimpa tombol kembali: {r:?}");
                assert!(r.right() <= chip_kiri, "lirik menimpa chip: {r:?} vs {chip_kiri}");
                assert!(
                    (cs.clip_rect.top() - CONTENT.top()).abs() < 0.5,
                    "lirik harus memakai tinggi penuh: {:?}",
                    cs.clip_rect
                );
            }
        }
        assert!(n >= 2, "minimal dua baris lirik terlihat, dapat {n}");
    }

    #[test]
    fn klik_titik_sematan_menyematkan_baris_bukan_melompat() {
        let ctx = egui::Context::default();
        let (mut app, music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
        app.reduce_motion = true;
        app.media.position_ms = 0;
        app.lyrics = vec![LrcLine::new(0.0, "Baris pendek"), LrcLine::new(9.0, "Baris kedua")];
        for _ in 0..3 {
            let _ = run_page_frame(&ctx, &mut app, vec![]);
        }
        // Titik 14 px di pojok kanan atas baris pertama.
        let titik = pos2(CONTENT.right() - 9.0, CONTENT.top() + LYRIC_HEADER_H + 9.0);
        simulate_click(&ctx, &mut app, titik);
        let n = app.current_track_prefs().map_or(0, |p| p.pinned.len());
        assert_eq!(n, 1, "klik titik harus menyematkan baris");
        assert!(music_rx.try_recv().is_err(), "klik titik tidak boleh melompat");
    }

    #[test]
    fn pudar_tepi_tidak_menyentuh_baris_pertama_dan_monoton() {
        use crate::presentation::pages::music::lyric_edge_fade;
        // Belum digulir: tepi atas tidak memudar.
        assert_eq!(lyric_edge_fade(30.0, 30.0, 132.0, 0.0, 22.0), 1.0);
        // Sudah digulir: nol di tepi, naik terus, penuh di tengah.
        assert_eq!(lyric_edge_fade(30.0, 30.0, 132.0, 22.0, 22.0), 0.0);
        let mut lalu = 0.0;
        for i in 0..=22 {
            let f = lyric_edge_fade(30.0 + i as f32, 30.0, 132.0, 22.0, 22.0);
            assert!(f >= lalu && (0.0..=1.0).contains(&f));
            lalu = f;
        }
        assert_eq!(lyric_edge_fade(81.0, 30.0, 132.0, 22.0, 22.0), 1.0);
        assert_eq!(lyric_edge_fade(132.0, 30.0, 132.0, 22.0, 22.0), 0.0);
    }

    #[test]
    fn popup_dan_drawer_muat_dalam_panel_di_mode_penuh() {
        for (menu_open, pins_open, popup_name) in [
            (true, false, "music_controls_popup"),
            (false, true, "music_pins_drawer"),
        ] {
            let ctx = egui::Context::default();
            let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::Id);
            for i in 0..5 {
                let line = LrcLine::new(i as f64 * 4.0, &format!("Baris sematan panjang nomor {i}"));
                app.toggle_pin_lyric(&line);
            }
            set_full_settled(&mut app, true);
            app.music_menu_open = menu_open;
            app.music_pins_open = pins_open;

            let popup_id = Id::new(popup_name);
            let mut rect_f2 = None;
            let mut rect_f4 = None;
            for frame in 0..4 {
                let _ = run_page_frame(&ctx, &mut app, vec![]);
                let r = ctx.memory(|m| m.area_rect(popup_id));
                if frame == 1 {
                    rect_f2 = r;
                } else if frame == 3 {
                    rect_f4 = r;
                }
            }
            let rect = rect_f4.unwrap_or_else(|| panic!("{popup_name} harus ada"));
            let first = rect_f2.unwrap_or_else(|| panic!("{popup_name} frame 2 harus ada"));
            assert!((first.min - rect.min).length() < 0.01, "{popup_name} bergeser");
            assert!(
                rect.left() >= CONTENT.left() + 0.375
                    && rect.right() + 0.375 <= CONTENT.right() + 0.01
                    && rect.top() >= CONTENT.top() + 0.375
                    && rect.bottom() + 0.375 <= CONTENT.bottom() + 0.01,
                "{popup_name} keluar batas di mode penuh: {rect:?} vs {CONTENT:?}"
            );
        }
    }

    #[test]
    fn target_scroll_memperbarui_pusat_baris_setelah_lebar_berubah() {
        let ctx = egui::Context::default();
        let (mut app, _music_rx, _lyr_rx) = make_app(&ctx, Lang::En);
        app.reduce_motion = true;
        // Baris aktif = baris ke-5 (posisi 20s).
        app.media.position_ms = 20_000;
        app.lyrics = (0..10)
            .map(|i| {
                LrcLine::new(
                    i as f64 * 4.0,
                    &format!("Line {i} singing along across the notch width right now"),
                )
            })
            .collect();
        let sample = app.lyrics[0].text.clone();
        let big_size = crate::presentation::pages::music::lyric_size_big_for(
            app.settings.clamped_lyric_font_size(),
        );
        let wrap_h = |w: f32| {
            ctx.fonts(|f| {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = w;
                job.append(
                    &sample,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(big_size),
                        color: egui::Color32::WHITE,
                        ..Default::default()
                    },
                );
                f.layout_job(job).size().y
            })
        };
        let _ = run_page_frame(&ctx, &mut app, vec![]);
        let h_split = wrap_h(264.0 - style::S2);
        let h_full = wrap_h(CONTENT.width() - style::S3 - (style::S3 + 20.0));
        assert!(
            h_split > h_full,
            "data uji harus membungkus lebih tinggi di split dibanding penuh: split={h_split} full={h_full}"
        );

        for _ in 0..3 {
            let _ = run_page_frame(&ctx, &mut app, vec![]);
        }
        let target_split = app.lyric_target_scroll;

        // Pindah ke mode penuh: teks yang sebelumnya wrap 2 baris jadi 1 baris sehingga target berkurang.
        set_full_settled(&mut app, true);
        for _ in 0..3 {
            let _ = run_page_frame(&ctx, &mut app, vec![]);
        }
        let target_full = app.lyric_target_scroll;

        assert!(
            target_split > 0.0 && target_full >= 0.0,
            "target scroll harus valid: split={target_split} full={target_full}"
        );
        assert!(
            target_full < target_split,
            "baris lebih lebar di mode penuh harus mengurangi tinggi gulir di atas baris aktif: split={target_split} full={target_full}"
        );
        assert!(
            (app.lyric_scroll_pos - target_full).abs() < 0.5,
            "scroll_pos harus selaras dengan target_full setelah reduce_motion: pos={} target={target_full}",
            app.lyric_scroll_pos
        );
    }
}
