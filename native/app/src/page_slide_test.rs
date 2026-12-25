//! Geser antarhalaman mengikuti urutan ikon di navbar.

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, NotchPage};
    use crate::presentation::layout;
    use crate::presentation::spring::Spring;
    use eframe::egui::{self, pos2, vec2, Event, PointerButton, Pos2, Rect};

    const DT: f32 = 1.0 / 60.0;

    fn app(ctx: &egui::Context) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut a = Noktah::new_for_test("test".into(), hover, ctx);
        for s in [&mut a.open, &mut a.open_h, &mut a.dock_open] {
            s.target = 1.0;
            s.snap();
        }
        a
    }

    fn base() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(layout::OPEN_W, layout::OPEN_H))
    }

    /// Satu frame: pegas maju seperti di `frame.rs`, lalu panel digambar.
    fn frame(ctx: &egui::Context, a: &mut Noktah, events: Vec<Event>) {
        a.page_slide.step(DT);
        a.nav_bar_pos.step(DT);
        let outer = Rect::from_min_size(base().min, vec2(layout::OPEN_W, layout::OPEN_H + 46.0));
        let input = egui::RawInput {
            screen_rect: Some(outer),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.draw_panel(ctx, base(), outer, 1.0));
    }

    fn klik(ctx: &egui::Context, a: &mut Noktah, p: Pos2) {
        for pressed in [true, false] {
            let ev = vec![
                Event::PointerMoved(p),
                Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            frame(ctx, a, ev);
        }
    }

    fn selesai(ctx: &egui::Context, a: &mut Noktah) -> usize {
        for i in 0..120 {
            frame(ctx, a, vec![]);
            if a.page_leaving.is_none() {
                return i;
            }
        }
        panic!("geseran tidak pernah selesai: {:?}", a.page_slide);
    }

    #[test]
    fn arah_geser_mengikuti_urutan_navbar_dan_selesai_cepat() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        let pages = a.active_nav_pages();
        a.current_page = pages[1];
        frame(&ctx, &mut a, vec![]);
        assert!(a.page_leaving.is_none(), "tampil pertama tidak bergeser");
        for (dari, ke, arah) in [(1usize, 3usize, 1.0f32), (3, 0, -1.0), (0, 1, 1.0)] {
            assert_eq!(a.current_page, pages[dari]);
            a.current_page = pages[ke];
            frame(&ctx, &mut a, vec![]);
            assert_eq!(a.page_leaving, Some((pages[dari], arah)));
            assert_eq!(a.page_slide.pos.signum(), arah, "datang dari sisi yang salah");
            let n = selesai(&ctx, &mut a);
            assert!(n < 45, "geseran terlalu lama: {n} frame");
            assert!((a.nav_bar_pos.pos - ke as f32).abs() < 0.05);
        }
    }

    #[test]
    fn chevron_dari_halaman_terakhir_tetap_bergeser_searah_tombol() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        let pages = a.active_nav_pages();
        let akhir = *pages.last().unwrap();
        a.current_page = akhir;
        frame(&ctx, &mut a, vec![]);
        frame(&ctx, &mut a, vec![]);
        klik(&ctx, &mut a, pos2(layout::OPEN_W - 25.0, layout::OPEN_H + 23.0));
        frame(&ctx, &mut a, vec![]);
        assert_eq!(a.current_page, pages[0]);
        assert_eq!(a.page_leaving, Some((akhir, 1.0)));
    }

    #[test]
    fn berganti_di_tengah_geseran_tidak_melompat() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        let pages = a.active_nav_pages();
        a.current_page = pages[0];
        frame(&ctx, &mut a, vec![]);
        a.current_page = pages[1];
        for _ in 0..6 {
            frame(&ctx, &mut a, vec![]);
        }
        let sebelum = a.page_slide.pos;
        assert!(sebelum > 0.05 && sebelum < 0.95, "harus di tengah: {sebelum}");
        // Berbalik: halaman 1 kini keluar dan harus mulai dari tempatnya semula.
        a.current_page = pages[0];
        frame(&ctx, &mut a, vec![]);
        let (keluar, arah) = a.page_leaving.unwrap();
        assert_eq!((keluar, arah), (pages[1], -1.0));
        let sesudah = a.page_slide.pos - arah;
        assert!((sesudah - sebelum).abs() < 0.15, "melompat: {sebelum} -> {sesudah}");
        selesai(&ctx, &mut a);
        assert_eq!(a.current_page, pages[0]);
    }

    #[test]
    fn reduce_motion_dan_panel_yang_baru_membuka_berganti_langsung() {
        for (reduce, open) in [(true, 1.0), (false, 0.3)] {
            let ctx = egui::Context::default();
            let mut a = app(&ctx);
            let pages = a.active_nav_pages();
            a.current_page = pages[0];
            frame(&ctx, &mut a, vec![]);
            a.reduce_motion = reduce;
            a.open.pos = open;
            a.current_page = pages[2];
            frame(&ctx, &mut a, vec![]);
            assert!(a.page_leaving.is_none());
            assert_eq!(a.page_slide.pos, 0.0);
            assert_eq!(a.nav_bar_pos.pos, 2.0);
        }
    }

    #[test]
    fn halaman_yang_keluar_tidak_menerima_klik_dan_popup_ditutup() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        a.media.active = true;
        a.settings.lyrics_enabled = true;
        a.current_page = NotchPage::Music;
        frame(&ctx, &mut a, vec![]);
        a.music_menu_open = true;
        a.current_page = NotchPage::Home;
        frame(&ctx, &mut a, vec![]);
        assert!(!a.music_menu_open, "popup harus ditutup saat berganti halaman");
        // Tahan geseran (pegas tanpa gaya), lalu klik tombol lirik Musik yang
        // masih terlihat 20% dari tempatnya.
        a.page_slide = Spring::with(-0.8, 0.0, 0.0);
        a.page_slide.target = 0.0;
        let sebelum = (a.settings.lyrics_full, a.settings.lyrics_enabled);
        let x = 16.0 + 14.0 + 0.2 * layout::OPEN_W;
        klik(&ctx, &mut a, pos2(x, layout::CONTENT_BOTTOM - 18.0));
        assert!(a.page_leaving.is_some(), "geseran harus masih berjalan");
        assert_eq!((a.settings.lyrics_full, a.settings.lyrics_enabled), sebelum);
    }

    fn minta_izin(a: &mut Noktah) -> std::sync::mpsc::Receiver<noktah_core::model::PermissionDecision> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let request = noktah_core::model::PermissionRequest {
            request_id: "r1".into(),
            tool_name: "Bash".into(),
            tool_input: serde_json::json!({"command": "echo halo"}),
            suggestions: vec![],
            session_title: None,
        };
        a.agent.active = true;
        a.agent.status = noktah_core::model::AgentStatus::AwaitingApproval(request.clone());
        a.pending_permissions
            .push_back(crate::app::QueuedPermission { request, responder: tx });
        rx
    }

    fn alt(key: egui::Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        }]
    }

    /// Satu frame dengan Alt ditahan; `RawInput.modifiers` yang dibaca `i.modifiers`.
    fn frame_alt(ctx: &egui::Context, a: &mut Noktah, key: egui::Key) {
        let outer = Rect::from_min_size(base().min, vec2(layout::OPEN_W, layout::OPEN_H + 46.0));
        let input = egui::RawInput {
            screen_rect: Some(outer),
            events: alt(key),
            modifiers: egui::Modifiers::ALT,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.draw_panel(ctx, base(), outer, 1.0));
    }

    #[test]
    fn izin_tidak_terjawab_dari_halaman_agent_yang_bergeser_keluar() {
        for (key, jawaban) in [(egui::Key::Y, "allow"), (egui::Key::D, "deny")] {
            let ctx = egui::Context::default();
            let mut a = app(&ctx);
            a.current_page = NotchPage::Agent;
            let rx = minta_izin(&mut a);
            frame(&ctx, &mut a, vec![]);
            a.current_page = NotchPage::Home;
            frame(&ctx, &mut a, vec![]);
            assert!(matches!(a.page_leaving, Some((NotchPage::Agent, _))));
            frame_alt(&ctx, &mut a, key);
            assert!(rx.try_recv().is_err(), "izin terjawab dari halaman yang keluar");
            assert_eq!(a.pending_permissions.len(), 1);

            // Kembali ke Agent: tombol yang sama tetap bekerja.
            a.current_page = NotchPage::Agent;
            selesai_atau_diam(&ctx, &mut a);
            frame_alt(&ctx, &mut a, key);
            assert_eq!(rx.try_recv().expect("izin harus terjawab").behavior, jawaban);
        }
    }

    fn selesai_atau_diam(ctx: &egui::Context, a: &mut Noktah) {
        frame(ctx, a, vec![]);
        if a.page_leaving.is_some() {
            selesai(ctx, a);
        }
    }

    #[test]
    fn izin_tetap_tampil_saat_halaman_agent_dimatikan_di_navbar() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        a.settings.nav_agent = false;
        a.current_page = NotchPage::Home;
        frame(&ctx, &mut a, vec![]);
        let rx = minta_izin(&mut a);
        a.current_page = NotchPage::Agent;
        selesai_atau_diam(&ctx, &mut a);
        assert_eq!(a.current_page, NotchPage::Agent, "izin harus tetap terlihat");
        frame_alt(&ctx, &mut a, egui::Key::Y);
        assert_eq!(rx.try_recv().expect("izin harus bisa dijawab").behavior, "allow");
        // Tanpa izin menunggu, halaman yang dimatikan tidak boleh tampil.
        a.current_page = NotchPage::Agent;
        frame(&ctx, &mut a, vec![]);
        assert_ne!(a.current_page, NotchPage::Agent);
    }

    #[test]
    fn berganti_beruntun_tidak_pernah_mengosongkan_panel() {
        for jeda in [1usize, 2, 4, 8, 12] {
            let ctx = egui::Context::default();
            let mut a = app(&ctx);
            let pages = a.active_nav_pages();
            a.current_page = pages[0];
            frame(&ctx, &mut a, vec![]);
            // Maju beruntun lalu berbalik, termasuk melompat.
            for ke in [1usize, 2, 3, 4, 3, 2, 6, 0, 5] {
                a.current_page = pages[ke];
                for _ in 0..jeda {
                    frame(&ctx, &mut a, vec![]);
                    let x = a.page_slide.pos;
                    let terlihat = a.page_leaving.map_or(1.0, |(_, arah)| {
                        (1.0 - x.abs()).max(0.0) + (1.0 - (x - arah).abs()).max(0.0)
                    });
                    assert!(terlihat > 0.45, "panel hampir kosong: jeda={jeda} ke={ke} x={x}");
                }
            }
            selesai_atau_diam(&ctx, &mut a);
        }
    }

    #[test]
    fn posisi_gulir_halaman_bertahan_saat_keluar_dan_kembali() {
        let ctx = egui::Context::default();
        let mut a = app(&ctx);
        a.settings.lyrics_enabled = true;
        a.lyrics_anim.target = 1.0;
        a.lyrics_anim.snap();
        a.media.active = true;
        a.lyrics_synced = true;
        a.lyrics = (0..30)
            .map(|i| noktah_core::lrc::LrcLine::new(i as f64 * 5.0, &format!("Baris {i}")))
            .collect();
        a.media.position_ms = 60_000;
        a.current_page = NotchPage::Music;
        for _ in 0..90 {
            frame(&ctx, &mut a, vec![]);
        }
        let sebelum = a.lyric_scroll_pos;
        assert!(sebelum > 100.0, "lirik harus sudah tergulir: {sebelum}");
        // Mode gulir manual: posisi dibaca dari ScrollArea, bukan dari lagu.
        a.lyric_manual_at = std::time::Instant::now();
        frame(&ctx, &mut a, vec![]);
        a.current_page = NotchPage::Home;
        for _ in 0..5 {
            frame(&ctx, &mut a, vec![]);
            assert!(
                (a.lyric_scroll_pos - sebelum).abs() < 2.0,
                "gulir melompat saat keluar: {sebelum} -> {}",
                a.lyric_scroll_pos
            );
        }
        a.current_page = NotchPage::Music;
        selesai_atau_diam(&ctx, &mut a);
        assert!((a.lyric_scroll_pos - sebelum).abs() < 2.0, "gulir hilang setelah kembali");
    }
}
