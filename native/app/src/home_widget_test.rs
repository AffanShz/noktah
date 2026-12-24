//! Uji regresi widget kanan halaman Beranda (`settings.home_widget`).

#[cfg(test)]
mod tests {
    use crate::app::{Noktah, NotchPage};
    use crate::infrastructure::quota::{QuotaHandle, QuotaSnapshot, Window};
    use crate::presentation::layout;
    use crate::presentation::pages::home;
    use crate::presentation::shell::sync;
    use crate::presentation::style;
    use crate::presentation::theme::Theme;
    use eframe::egui::{self, pos2, Event, Id, PointerButton, Pos2, RawInput, Rect};
    use noktah_core::model::{PomodoroMode, PomodoroPrompt, Todo};
    use noktah_core::{CalendarEvent, HomeWidget, Lang};
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use std::sync::Arc;

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(layout::OPEN_W, layout::OPEN_H));
    const CONTENT: Rect = Rect::from_min_max(
        pos2(16.0, 8.0),
        pos2(layout::OPEN_W - 16.0, layout::CONTENT_BOTTOM),
    );
    const INSET: f32 = style::S3;
    const SEP_GAP: f32 = style::S3;
    const BTN: f32 = 24.0;
    const PLAY: f32 = 30.0;
    const GAP: f32 = 10.0;
    const TRIO_W: f32 = BTN + GAP + PLAY + GAP + BTN;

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

    fn collect_vertical_lines(shape: &egui::epaint::Shape, out: &mut Vec<(f32, f32, f32)>) {
        match shape {
            egui::epaint::Shape::LineSegment { points, .. } => {
                if (points[0].x - points[1].x).abs() < 0.01 {
                    let y0 = points[0].y.min(points[1].y);
                    let y1 = points[0].y.max(points[1].y);
                    out.push((points[0].x, y0, y1));
                }
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_vertical_lines(s, out);
                }
            }
            _ => {}
        }
    }

    fn run_home_frame(
        ctx: &egui::Context,
        app: &mut Noktah,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(Id::new("home_widget_test_page"))
                    .fixed_pos(CONTENT.min)
                    .constrain(false)
                    .show(ctx, |ui| {
                        let mut page_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(CONTENT)
                                .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        );
                        page_ui.set_clip_rect(CONTENT);
                        app.draw_page_home(&mut page_ui, CONTENT);
                    });
            },
        )
    }

    fn render_settled(ctx: &egui::Context, app: &mut Noktah) -> egui::FullOutput {
        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            out = run_home_frame(ctx, app, vec![]);
        }
        out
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
        let _ = run_home_frame(ctx, app, press);
        let _ = run_home_frame(ctx, app, release);
        let _ = run_home_frame(ctx, app, vec![]);
    }

    fn make_home_app(ctx: &egui::Context, lang: Lang, widget: HomeWidget) -> Noktah {
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, ctx);
        app.lang = lang;
        app.settings.language = lang;
        app.settings.home_widget = widget;
        app.current_page = NotchPage::Home;
        app.open.pos = 1.0;
        app.open.target = 1.0;
        app.open_h.pos = 1.0;
        app.open_h.target = 1.0;
        app.media.active = true;
        app.media.playing = true;
        app.media.title =
            "Judul Lagu Sangat Panjang Sekali Untuk Menguji Batas Transport Dan Widget".into();
        app.media.artist = "Artis Dengan Nama Panjang Sekali".into();
        app.media.duration_ms = 240_000;
        app.media.position_ms = 65_000;
        app.quota = Some(QuotaSnapshot {
            session: Some(Window {
                sisa: 0.72,
                reset_ms: 0,
            }),
            weekly: Some(Window {
                sisa: 0.45,
                reset_ms: 0,
            }),
            akun_ok: 2,
            akun_total: 2,
            error_key: None,
            at_ms: chrono::Local::now().timestamp_millis(),
        });
        app.todos = vec![
            Todo {
                id: "done-1".into(),
                text: "Sudah selesai".into(),
                done: true,
                created_at: 0,
                due_at: None,
                notified_at: None,
            },
            Todo {
                id: "open-1".into(),
                text: "Tugas pertama yang judulnya sangat panjang sekali sehingga wajib dielipsis"
                    .into(),
                done: false,
                created_at: 1,
                due_at: None,
                notified_at: None,
            },
            Todo {
                id: "open-2".into(),
                text: "Tugas kedua juga sangat panjang sekali untuk memastikan tidak keluar batas"
                    .into(),
                done: false,
                created_at: 2,
                due_at: None,
                notified_at: None,
            },
        ];
        app.pomodoro.mode = PomodoroMode::Focus;
        app.pomodoro.running = false;
        app.pomodoro.remaining_secs = 1500;
        app.pomodoro.prompt = PomodoroPrompt::None;
        app.sys.cpu = 88.0;
        app.sys.ram_used = 10_400_000_000;
        app.sys.ram_total = 16_000_000_000;
        app
    }

    fn kanan_rect() -> Rect {
        Rect::from_min_size(
            pos2(CONTENT.right() - INSET - home::KANAN_W, CONTENT.top()),
            egui::vec2(home::KANAN_W, CONTENT.height()),
        )
    }

    fn expected_sep_x() -> f32 {
        kanan_rect().left() - SEP_GAP
    }

    #[test]
    fn semua_widget_muat_di_panel_dan_separator_konsisten() {
        let all = [
            HomeWidget::Quota,
            HomeWidget::Unknown,
            HomeWidget::Tasks,
            HomeWidget::Focus,
            HomeWidget::System,
            HomeWidget::None,
        ];
        for widget in all {
            for lang in [Lang::Id, Lang::En] {
                let ctx = egui::Context::default();
                let mut app = make_home_app(&ctx, lang, widget);
                let out = render_settled(&ctx, &mut app);

                let mut texts = Vec::new();
                let mut vlines = Vec::new();
                for cs in &out.shapes {
                    collect_text_shapes(&cs.shape, &mut texts);
                    collect_vertical_lines(&cs.shape, &mut vlines);
                }

                // Semua teks wajib berada di dalam area isi x16..484 y8..132.
                for (txt, r) in &texts {
                    assert!(
                        r.left() >= CONTENT.left() - 0.5 && r.right() <= CONTENT.right() + 0.5,
                        "teks keluar horizontal ({widget:?}/{lang:?}): '{txt}' {r:?} vs {CONTENT:?}"
                    );
                    assert!(
                        r.top() >= CONTENT.top() - 0.5 && r.bottom() <= CONTENT.bottom() + 0.5,
                        "teks keluar vertikal ({widget:?}/{lang:?}): '{txt}' {r:?} vs {CONTENT:?}"
                    );
                }

                let sep_x = expected_sep_x();
                let sep_found = vlines.iter().any(|&(x, y0, y1)| {
                    (x - sep_x).abs() < 0.5 && (y1 - y0 - home::KUOTA_H).abs() < 0.5
                });

                if widget == HomeWidget::None {
                    assert!(
                        !sep_found,
                        "HomeWidget::None tidak boleh menggambar garis pemisah ({lang:?})"
                    );
                    // Transport pada None berakhir di `CONTENT.right() - INSET`, tidak menempel tepi.
                    let player_right = CONTENT.right() - INSET;
                    let trio_left = player_right - TRIO_W;
                    assert!(
                        CONTENT.right() - player_right >= INSET - 0.01,
                        "transport menempel tepi kanan ({lang:?})"
                    );
                    for (txt, r) in &texts {
                        assert!(
                            r.right() <= trio_left + 0.5,
                            "teks menimpa transport pada None ({lang:?}): '{txt}' {r:?} trio_left={trio_left}"
                        );
                    }
                } else {
                    assert!(
                        sep_found,
                        "garis pemisah harus berada di sep_x={sep_x} ({widget:?}/{lang:?}): {vlines:?}"
                    );
                    let player_right = kanan_rect().left() - SEP_GAP * 2.0;
                    let trio_left = player_right - TRIO_W;
                    // Teks lagu di kiri tidak boleh menimpa transport.
                    for (txt, r) in &texts {
                        if r.left() < sep_x {
                            assert!(
                                r.right() <= trio_left + 0.5,
                                "teks lagu menimpa transport ({widget:?}/{lang:?}): '{txt}' {r:?} trio_left={trio_left}"
                            );
                        } else {
                            // Teks widget di kanan tidak boleh menembus garis pemisah.
                            assert!(
                                r.left() >= kanan_rect().left() - 0.5,
                                "teks widget menembus garis pemisah ({widget:?}/{lang:?}): '{txt}' {r:?}"
                            );
                        }
                    }
                }

                // Unknown harus identik dengan tampilan Quota.
                if widget == HomeWidget::Unknown {
                    let s_lbl = noktah_core::i18n::t(lang, "home.quota.session");
                    let w_lbl = noktah_core::i18n::t(lang, "home.quota.weekly");
                    assert!(
                        texts.iter().any(|(t, _)| t == s_lbl)
                            && texts.iter().any(|(t, _)| t == w_lbl),
                        "Unknown harus menampilkan label kuota ({lang:?}): {texts:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn tasks_widget_elipsis_kosong_dan_klik() {
        for lang in [Lang::Id, Lang::En] {
            // 1. Tugas terbuka + judul panjang.
            let ctx = egui::Context::default();
            let mut app = make_home_app(&ctx, lang, HomeWidget::Tasks);
            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let expected_count = format!("2 {}", noktah_core::i18n::t(lang, "tasks.left"));
            assert!(
                texts.iter().any(|(t, _)| t == &expected_count),
                "count '{expected_count}' tidak ditemukan ({lang:?}): {texts:?}"
            );
            assert!(
                texts
                    .iter()
                    .any(|(t, _)| t.contains("Tugas pertama") && t.contains('…')),
                "judul tugas pertama panjang harus dielipsis ({lang:?}): {texts:?}"
            );
            assert!(
                texts
                    .iter()
                    .any(|(t, _)| t.contains("Tugas kedua") && t.contains('…')),
                "judul tugas kedua panjang harus dielipsis ({lang:?}): {texts:?}"
            );

            simulate_click(&ctx, &mut app, kanan_rect().center());
            assert_eq!(app.current_page, NotchPage::Tasks);

            // 2. Kosong total.
            let ctx = egui::Context::default();
            let mut app = make_home_app(&ctx, lang, HomeWidget::Tasks);
            app.todos.clear();
            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let empty_lbl = noktah_core::i18n::t(lang, "tasks.empty_title");
            assert!(
                texts.iter().any(|(t, _)| t == empty_lbl),
                "pesan kosong '{empty_lbl}' tidak ditemukan ({lang:?}): {texts:?}"
            );
            simulate_click(&ctx, &mut app, kanan_rect().center());
            assert_eq!(app.current_page, NotchPage::Tasks);

            // 3. Semua selesai.
            let ctx = egui::Context::default();
            let mut app = make_home_app(&ctx, lang, HomeWidget::Tasks);
            for t in &mut app.todos {
                t.done = true;
            }
            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let all_done_lbl = noktah_core::i18n::t(lang, "tasks.all_done_today");
            assert!(
                texts.iter().any(|(t, _)| t == all_done_lbl),
                "pesan semua selesai '{all_done_lbl}' tidak ditemukan ({lang:?}): {texts:?}"
            );
        }
    }

    #[test]
    fn focus_widget_toggle_prompt_dan_klik_luar() {
        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_home_app(&ctx, lang, HomeWidget::Focus);
            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }

            let start_lbl = noktah_core::i18n::t(lang, "focus.start");
            let pause_lbl = noktah_core::i18n::t(lang, "focus.pause");
            assert!(
                texts.iter().any(|(t, _)| t == "25:00"),
                "sisa waktu 25:00 harus tampil ({lang:?}): {texts:?}"
            );
            let start_rect = texts
                .iter()
                .find(|(t, _)| t == start_lbl)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("tombol '{start_lbl}' tidak ditemukan ({lang:?})"));

            // Klik tombol Mulai -> timer berjalan, tetap di Home.
            simulate_click(&ctx, &mut app, start_rect.center());
            assert!(app.pomodoro.running, "klik Mulai harus menyalakan pomodoro ({lang:?})");
            assert_eq!(app.current_page, NotchPage::Home);

            // Klik tombol Jeda -> timer berhenti, tetap di Home.
            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            let pause_rect = texts
                .iter()
                .find(|(t, _)| t == pause_lbl)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("tombol '{pause_lbl}' tidak ditemukan ({lang:?})"));
            simulate_click(&ctx, &mut app, pause_rect.center());
            assert!(!app.pomodoro.running, "klik Jeda harus menjeda pomodoro ({lang:?})");
            assert_eq!(app.current_page, NotchPage::Home);

            // Sisa 0 detik: klik Mulai mereset ke durasi fokus lalu menyalakan.
            app.pomodoro.remaining_secs = 0;
            app.pomodoro.running = false;
            app.settings.focus_minutes = 25;
            let _ = run_home_frame(&ctx, &mut app, vec![]);
            simulate_click(&ctx, &mut app, start_rect.center());
            assert!(app.pomodoro.running, "sisa 0 klik Mulai harus menyalakan timer");
            assert_eq!(app.pomodoro.remaining_secs, 25 * 60);
            assert_eq!(app.current_page, NotchPage::Home);

            // Prompt aktif (OfferBreak): klik tombol hanya membuka halaman Pomodoro.
            app.pomodoro.running = false;
            app.pomodoro.prompt = PomodoroPrompt::OfferBreak {
                suggested: PomodoroMode::ShortBreak,
            };
            let _ = run_home_frame(&ctx, &mut app, vec![]);
            simulate_click(&ctx, &mut app, start_rect.center());
            assert!(!app.pomodoro.running, "prompt aktif tidak boleh langsung start");
            assert_eq!(app.current_page, NotchPage::Pomodoro);

            // Prompt aktif (ConfirmResume): klik tombol hanya membuka halaman Pomodoro.
            app.current_page = NotchPage::Home;
            app.pomodoro.prompt = PomodoroPrompt::ConfirmResume {
                elapsed_secs: 120,
                captured_remaining: 600,
            };
            let _ = run_home_frame(&ctx, &mut app, vec![]);
            simulate_click(&ctx, &mut app, start_rect.center());
            assert!(!app.pomodoro.running, "ConfirmResume tidak boleh langsung start");
            assert_eq!(app.current_page, NotchPage::Pomodoro);

            // Klik di luar tombol (atas cincin) membuka halaman Pomodoro.
            app.current_page = NotchPage::Home;
            app.pomodoro.prompt = PomodoroPrompt::None;
            let ring_pos = pos2(kanan_rect().left() + 25.0, kanan_rect().center().y);
            simulate_click(&ctx, &mut app, ring_pos);
            assert_eq!(app.current_page, NotchPage::Pomodoro);
        }
    }

    #[test]
    fn system_widget_warna_pemakaian_sync_dan_klik() {
        let t = Theme::new(noktah_core::Accent::Blue, 1.0);
        let (_, low) = home::warna_cincin_pemakaian(&t, 0.20);
        let (_, warn) = home::warna_cincin_pemakaian(&t, 0.70);
        let (_, crit) = home::warna_cincin_pemakaian(&t, 0.95);
        assert_eq!(low, t.accent, "pemakaian rendah harus memakai aksen");
        assert_ne!(warn, t.accent, "pemakaian tinggi harus warna peringatan");
        assert!(
            crit.r() > crit.b() && crit.r() > crit.g(),
            "pemakaian kritis harus memerah: {crit:?}"
        );

        assert!(sync::home_needs_sys(1.0, NotchPage::Home, HomeWidget::System));
        assert!(!sync::home_needs_sys(0.0, NotchPage::Home, HomeWidget::System));
        assert!(!sync::home_needs_sys(1.0, NotchPage::Home, HomeWidget::Quota));
        assert!(!sync::home_needs_sys(1.0, NotchPage::Tasks, HomeWidget::System));

        for lang in [Lang::Id, Lang::En] {
            let ctx = egui::Context::default();
            let mut app = make_home_app(&ctx, lang, HomeWidget::System);
            assert!(app.sys.history.is_empty());
            app.poll_quota();
            assert_eq!(
                app.sys.history.len(),
                1,
                "poll_quota harus menyegarkan self.sys saat Beranda menampilkan System"
            );
            // Set ulang nilai sintetis setelah tick() nyata Windows membaca RAM mesin.
            app.sys.cpu = 88.0;
            app.sys.ram_used = 10_400_000_000;
            app.sys.ram_total = 16_000_000_000;

            let out = render_settled(&ctx, &mut app);
            let mut texts = Vec::new();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            for expected in ["88%", "65%", "CPU", "RAM"] {
                assert!(
                    texts.iter().any(|(t, _)| t == expected),
                    "teks '{expected}' harus tampil pada System widget ({lang:?}): {texts:?}"
                );
            }
            simulate_click(&ctx, &mut app, kanan_rect().center());
            assert_eq!(app.current_page, NotchPage::System);
        }
    }

    #[test]
    fn rapat_dan_tombol_gabung_tidak_bertabrakan() {
        let now_sec = chrono::Local::now().timestamp();
        for widget in [HomeWidget::None, HomeWidget::Tasks, HomeWidget::Quota] {
            for lang in [Lang::Id, Lang::En] {
                let ctx = egui::Context::default();
                let mut app = make_home_app(&ctx, lang, widget);
                app.media.active = false;
                app.settings.calendar_enabled = true;
                app.calendar_events = vec![CalendarEvent {
                    uid: "ev-1".into(),
                    summary: "Rapat Sinkronisasi Mingguan Tim Panjang Sekali".into(),
                    description: None,
                    location: None,
                    start_timestamp: now_sec + 600,
                    end_timestamp: Some(now_sec + 2400),
                    all_day: false,
                    recurrence_unsupported: false,
                    recurrence_id: None,
                    meeting_url: Some("https://meet.google.com/abc-defg-hij".into()),
                }];
                let out = render_settled(&ctx, &mut app);
                let mut texts = Vec::new();
                for cs in &out.shapes {
                    collect_text_shapes(&cs.shape, &mut texts);
                }
                let join_lbl = noktah_core::i18n::t(lang, "calendar.join");
                let join_rect = texts
                    .iter()
                    .find(|(t, _)| t == join_lbl)
                    .map(|(_, r)| *r)
                    .unwrap_or_else(|| {
                        panic!("tombol '{join_lbl}' harus tampil ({widget:?}/{lang:?}): {texts:?}")
                    });
                let player_right = if widget == HomeWidget::None {
                    CONTENT.right() - INSET
                } else {
                    kanan_rect().left() - SEP_GAP * 2.0
                };
                let trio_left = player_right - TRIO_W;
                assert!(
                    join_rect.left() >= CONTENT.left()
                        && join_rect.right() <= trio_left + 0.5
                        && join_rect.bottom() <= CONTENT.bottom() + 0.5,
                    "tombol Gabung bertabrakan ({widget:?}/{lang:?}): join={join_rect:?} trio_left={trio_left} content={CONTENT:?}"
                );
            }
        }
    }

    #[test]
    fn poll_quota_menyinkronkan_flag_dan_menahan_refresh_nonaktif() {
        let ctx = egui::Context::default();
        let hover = crate::infrastructure::platform::Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);

        let (_tx_out, rx_out) = mpsc::channel();
        let (tx_req, rx_req) = mpsc::channel();
        app.quota_worker = QuotaHandle {
            rx: rx_out,
            tx: tx_req,
            active: Arc::new(AtomicBool::new(false)),
        };

        // Mulai di Tasks: tetap nonaktif, refresh_quota tidak mengirim apa pun.
        app.settings.home_widget = HomeWidget::Tasks;
        app.poll_quota();
        assert!(!app.quota_worker.is_active());
        app.refresh_quota();
        assert!(rx_req.try_recv().is_err());

        // Beralih kembali ke Quota: flag aktif dan refresh diminta otomatis.
        app.settings.home_widget = HomeWidget::Quota;
        app.poll_quota();
        assert!(app.quota_worker.is_active());
        assert!(rx_req.try_recv().is_ok());

        // Beralih ke Focus: flag kembali nonaktif dan refresh ditahan.
        app.settings.home_widget = HomeWidget::Focus;
        app.poll_quota();
        assert!(!app.quota_worker.is_active());
        app.refresh_quota();
        assert!(rx_req.try_recv().is_err());

        // Unknown diperlakukan sama seperti Quota.
        app.settings.home_widget = HomeWidget::Unknown;
        app.poll_quota();
        assert!(app.quota_worker.is_active());
        assert!(rx_req.try_recv().is_ok());
    }
}
