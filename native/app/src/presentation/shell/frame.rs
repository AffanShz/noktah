//! Siklus hidup per-frame dan penjadwalan aplikasi Noktah (`eframe::App`).
//!
//! Mengatur:
//! - Pembaruan fisika animasi spring setiap frame (morph panel, pill, minimal line)
//! - Deteksi hover intent (kursor berhenti sejenak di atas notch)
//! - Sinkronisasi region jendela Windows dan mode klik-tembus
//! - Pemanggilan pipeline polling worker dan pemutakhiran timer (daya, Pomodoro)
//! - Penjadwalan repaint pintar (`next_wake`) agar hemat daya saat diam

use crate::app::{Noktah, NotchPage};
use crate::presentation::layout;
use crate::presentation::spring::*;
use crate::presentation::theme::Theme;
use chrono::Timelike;
use eframe::egui;
use noktah_core::model::PomodoroMode;
use noktah_core::reminders;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlurCaptureAction {
    None,
    CaptureFresh,
    ReprocessCached,
}

impl Noktah {
    /// Menghentikan timer dan meminta konfirmasi pengguna setelah jeda sleep/resume.
    pub fn handle_pomodoro_sleep_resume(&mut self, gap_secs: u64) {
        if self.pomodoro.running && gap_secs > 0 {
            self.pomodoro.enter_sleep_confirm(gap_secs);
            self.save_pomodoro();
        }
    }

    /// Menentukan aksi capture/reprocess blur latar belakang notch.
    /// Saat notch benar-benar tertutup (`open.target <= 0.5 && open.pos <= 0.05`),
    /// selalu mengembalikan `None` agar memory trim saat idle tidak langsung memicu
    /// tangkap layar ulang di frame berikutnya.
    pub(crate) fn blur_capture_action(&self) -> BlurCaptureAction {
        if !self.settings.glass_effect.uses_blur() || self.glass_in_flight {
            return BlurCaptureAction::None;
        }
        if self.open.target > 0.5 && (self.open.pos < 0.1 || !self.glass_has_capture) {
            BlurCaptureAction::CaptureFresh
        } else if self.glass_dirty
            && (self.open.target > 0.5 || self.open.pos > 0.05)
            && self.glass_has_capture
        {
            BlurCaptureAction::ReprocessCached
        } else {
            BlurCaptureAction::None
        }
    }

    /// Lebar target pill saat panel tertutup atau dalam masa transisi.
    pub(crate) fn compute_pill_target(&self) -> f32 {
        let peek = self.peek_until.map(|t| Instant::now() < t).unwrap_or(false);
        let banner_active = self.effective_banner().is_some();
        let media_in_mini = self.show_media_in_mini();

        if banner_active {
            340.0
        } else if peek && media_in_mini {
            if self.settings.mini_lyrics && self.has_lyrics() {
                self.settings.mini_width(true, true)
            } else {
                crate::presentation::mini::PEEK_NO_LYRICS_W
            }
        } else if media_in_mini {
            self.settings.mini_width(true, self.has_lyrics())
        } else if self.agent.active && self.settings.mini_agent {
            260.0
        } else if self.settings.custom_tiles_enabled && self.custom_tiles.pinned_mini().is_some() {
            220.0
        } else {
            180.0
        }
    }

    /// Pegas posisi baris lirik sedang bergerak DI HALAMAN yang menggambarnya?
    ///
    /// `lyric_anim_pos` hanya dimajukan `draw_page_music`. Di halaman lain atau
    /// saat panel tertutup, posisinya tidak dibaca siapa pun — jadi ia TIDAK
    /// boleh dihitung "bergerak". Kalau dihitung, ia terdampar di posisi antara
    /// (`settled()` tak pernah benar) dan aplikasi meminta frame 60 fps terus
    /// tanpa ada yang bergerak. Dua pemakai di berkas ini harus memakai definisi
    /// yang sama supaya tidak bisa melenceng.
    ///
    /// Ambangnya `open_h.pos > 0.5`, bukan ambang gambar `panel_alpha > 0.01`
    /// (`panel_alpha` baru positif di `open_h.pos > 0.2065`). Pita di antaranya
    /// hanya membuat pegas dimajukan tanpa dihitung bergerak — arahnya aman,
    /// karena `draw_page_music` meminta repaint sendiri saat pegas belum diam.
    pub(crate) fn lyric_line_animating(&self) -> bool {
        self.open_h.pos > 0.5
            && self.current_page == NotchPage::Music
            && !self.lyric_anim_pos.settled()
    }

    pub(crate) fn mascot_visible(&self) -> bool {
        let open_agent = self.open.pos > 0.2 && self.current_page == NotchPage::Agent;
        let mini_mascot = self.open.pos <= 0.2
            && self.settings.mini_agent
            && self.minimal_mix.pos < 0.95;
        open_agent || mini_mascot
    }

    pub(crate) fn cursor_in_notch_proximity(&self) -> bool {
        let (mx, my) = self.hover.get();
        self.hover
            .shape()
            .expand(24.0)
            .contains(egui::pos2(mx, my))
    }

    pub(crate) fn collapsed_idle_mascot(&self) -> bool {
        self.open.pos <= 0.2
            && !self.agent.active
            && matches!(self.agent.status, noktah_core::model::AgentStatus::Idle)
    }

    pub(crate) fn mascot_gaze_settled(&self) -> bool {
        const EPS: f32 = 0.005;
        (self.mascot.eye_yaw - self.mascot.current_yaw).abs() <= EPS
            && (self.mascot.eye_pitch - self.mascot.current_pitch).abs() <= EPS
    }

    /// Apakah musik dihitung sedang berputar untuk baris minimized (dengan
    /// toleransi 350 ms saat pergantian lagu agar pill tidak berkedip ke idle).
    pub(crate) fn mini_media_playing(&self) -> bool {
        if !self.media.active {
            return false;
        }
        if self.media.playing {
            return true;
        }
        self.media_paused_since
            .map(|at| at.elapsed() < Duration::from_millis(350))
            .unwrap_or(false)
    }

    /// Apakah baris minimized sedang menampilkan mode musik (bukan mode idle).
    ///
    /// Tanpa lirik, mode musik hanya menggambar sampul dan equalizer. Bila
    /// keduanya dimatikan, yang tersisa cuma pill kosong dengan maskot kecil,
    /// jadi pill kembali ke tampilan idle (Noki, jam atau status agent).
    pub(crate) fn show_media_in_mini(&self) -> bool {
        let s = &self.settings;
        if !s.show_media_in_mini(self.media.active, self.mini_media_playing()) {
            return false;
        }
        let ada_lirik = s.mini_lyrics && self.has_lyrics();
        let intip = self.peek_until.is_some_and(|t| Instant::now() < t);
        ada_lirik || s.mini_art || s.mini_wave || intip
    }

    /// Selisih waktu sampai repaint berikutnya yang berguna.
    ///
    /// Selama bentuk masih bergerak, hasilnya nol: frame berikutnya diminta
    /// secepat vsync, bukan lewat timer.
    pub(crate) fn next_wake(&self, now_ms: i64) -> Duration {
        let hover_wake = if !self.suppress_hover && !self.hovered {
            self.hover_since.map(|since| {
                let jeda = self.hover_delay();
                jeda.saturating_sub(since.elapsed())
                    .max(Duration::from_millis(1))
            })
        } else {
            None
        };
        let wake = self.next_wake_base(now_ms);
        match hover_wake {
            Some(hw) => wake.min(hw),
            None => wake,
        }
    }

    /// Jeda sebelum hover membuka panel. Saat geser notch aktif jedanya minimal
    /// `HOVER_DELAY_GESER_MS`, supaya pengguna sempat menekan lalu menyeret pill.
    pub(crate) fn hover_delay(&self) -> Duration {
        const HOVER_DELAY_GESER_MS: u32 = 450;
        let ms = if self.settings.notch_move_enabled {
            self.settings.hover_delay_ms.max(HOVER_DELAY_GESER_MS)
        } else {
            self.settings.hover_delay_ms
        };
        Duration::from_millis(ms as u64)
    }

    fn next_wake_base(&self, now_ms: i64) -> Duration {
        if !matches!(
            self.notch_drag,
            crate::infrastructure::platform::NotchDragPhase::Idle
        ) {
            return Duration::ZERO;
        }
        if !self.open.settled()
            || !self.open_h.settled()
            || !self.pill.settled()
            || !self.minimal_mix.settled()
            || !self.scrubber_expand.settled()
            || !self.dock_open.settled()
            || !self.lyrics_anim.settled()
            || !self.lyrics_full_anim.settled()
            || !self.page_slide.settled()
            || !self.nav_bar_pos.settled()
            || self.lyric_line_animating()
        {
            return Duration::ZERO;
        }
        // Transisi antar-lagu sedang menahan garis tipis: bangun sesering
        // mungkin supaya begitu lirik datang, bentuknya langsung membesar.
        if self.transisi_at.is_some() {
            return Duration::from_millis(50);
        }
        // Banner aktif: bangun 30 fps untuk animasi halus
        let active_reminder_showing = self
            .active_reminder
            .as_ref()
            .map(|r| r.shown_at.elapsed().as_secs_f32() < 4.0)
            .unwrap_or(false);
        let active_calendar_reminder_showing = self
            .active_calendar_reminder
            .as_ref()
            .map(|(_, _, at)| at.elapsed().as_secs_f32() < 4.0)
            .unwrap_or(false);
        let banner_showing = self
            .banner
            .as_ref()
            .map(|(_, at)| at.elapsed().as_secs_f32() < 4.0)
            .unwrap_or(false);
        if active_reminder_showing || active_calendar_reminder_showing || banner_showing {
            return Duration::from_millis(32);
        }
        if (!active_reminder_showing
            && !self.reminder_queue.is_empty()
            && self.pending_dnd_summary.is_empty()
            && !self.is_focus_dnd_active())
            || (!active_reminder_showing
                && !active_calendar_reminder_showing
                && !self.calendar_reminder_queue.is_empty()
                && self.settings.calendar_enabled
                && self.settings.calendar_reminder_minutes > 0
                && !self.is_focus_dnd_active())
        {
            return Duration::from_millis(16);
        }
        // Jika baru saja masuk status pause dan setelan idle-saat-jeda aktif,
        // jadwalkan bangun tepat setelah jendela toleransi 350 ms berakhir.
        if self.settings.mini_idle_on_pause && self.media.active && !self.media.playing {
            if let Some(at) = self.media_paused_since {
                let elapsed = at.elapsed();
                if elapsed < Duration::from_millis(350) {
                    return Duration::from_millis(360)
                        .saturating_sub(elapsed)
                        .max(Duration::from_millis(16));
                }
            }
        }
        // Maskot idle atau agent aktif butuh ~30 fps untuk breathing & gaze tracking,
        // namun hanya saat maskot terlihat atau saat menunggu persetujuan izin.
        // Saat reduce_motion aktif, lewati jadwal 16/32 ms untuk gerak maskot;
        // timer teks ToolRunning tetap disegarkan tiap 500 ms.
        if let noktah_core::model::AgentStatus::AwaitingApproval(_) = self.agent.status {
            if !self.reduce_motion {
                return Duration::from_millis(16); // 60fps untuk bouncy mascot hop
            }
        }
        if self.mascot_visible() && (!self.show_media_in_mini() || self.agent.active) {
            if let noktah_core::model::AgentStatus::ToolRunning { .. } = self.agent.status {
                return if self.reduce_motion {
                    Duration::from_millis(500) // timer teks agent tetap jalan
                } else {
                    Duration::from_millis(32) // 30fps untuk animasi komet & timer
                };
            }
            if !self.reduce_motion {
                if self.collapsed_idle_mascot() {
                    if self.cursor_in_notch_proximity() || !self.mascot_gaze_settled() {
                        return Duration::from_millis(32);
                    }
                } else {
                    // Lirik panjang yang sedang berjalan tidak boleh tersendat karena
                    // maskot tertidur.
                    let lirik_jalan = self.media.playing
                        && self.settings.mini_lyrics
                        && self.has_lyrics();
                    if self.mascot.is_sleeping && !lirik_jalan {
                        return Duration::from_millis(500);
                    }
                    return Duration::from_millis(32); // 30fps untuk breathing & gaze tracking mascot
                }
            }
        }
        if !self.reduce_motion
            && (self.mascot_visible() || self.agent.active)
            && (self.mascot.dizzy_timer > 0.0 || !self.mascot.squish.settled())
        {
            return Duration::from_millis(16);
        }
        if self.open.pos > 0.5 {
            // Pendar vokal lirik saat baru aktif (Mochy-Music AnimatedWordV2)
            if self.current_page == NotchPage::Music
                && self.lyric_line_active_at.elapsed() < Duration::from_millis(800)
            {
                return Duration::from_millis(16);
            }
            if self.media.active && self.media.playing {
                return Duration::from_millis(80);
            }
            if self.current_page == NotchPage::System
                && self.system_tiles_mode
                && !self.custom_tiles.is_empty()
            {
                if let Some(rem_ms) = self.custom_tiles.next_expiry_in_ms(now_ms) {
                    return Duration::from_millis(rem_ms.clamp(16, 500));
                }
            }
            return Duration::from_millis(500);
        }

        // Pill yang sedang memutar musik dan menampilkan equalizer ATAU aura
        // progres: denyut keduanya butuh ~30 fps. Tanpa syarat ini, pill yang
        // sedang putar lagu tapi equalizernya dimatikan jatuh ke cabang
        // "pergantian menit" dan denyutnya membeku.
        if self.media.active && self.media.playing && (self.settings.mini_wave || self.settings.mini_progress) {
            return Duration::from_millis(32);
        }

        // Pill yang sedang menggulir lirik butuh ~60 fps saat playing; selebihnya cukup
        // bangun di pergantian menit.
        if self.media.active
            && self.media.playing
            && self.settings.mini_lyrics
            && self.has_lyrics()
        {
            return Duration::from_millis(16);
        }

        // Saat tertutup: bangun di pergantian menit, atau tepat saat pengingat
        // berikutnya jatuh tempo.
        let ke_menit = 60 - chrono::Local::now().second() as u64;
        let mut tunggu = Duration::from_secs(ke_menit.max(1));
        if self.pomodoro.running {
            tunggu = tunggu.min(Duration::from_millis(500));
        }

        if !self.is_focus_dnd_active() {
            if let Some(next) = reminders::next_due(&self.todos, now_ms) {
                if next.in_ms > 0 {
                    let d = Duration::from_millis(next.in_ms as u64);
                    if d < tunggu {
                        tunggu = d;
                    }
                } else if !self.pending_dnd_summary.contains(&next.task.id) {
                    tunggu = Duration::from_millis(16);
                }
            }
            if self.settings.calendar_enabled && self.settings.calendar_reminder_minutes > 0 {
                if let Some(wait_ms) = noktah_core::next_calendar_reminder_wait_ms(
                    &self.calendar_events,
                    &self.calendar_reminders,
                    now_ms / 1_000,
                    self.settings.calendar_reminder_minutes,
                ) {
                    let d = Duration::from_millis(wait_ms.max(16));
                    if d < tunggu {
                        tunggu = d;
                    }
                }
            }
        }

        if let Some(rem_ms) = self.custom_tiles.next_expiry_in_ms(now_ms) {
            let d = Duration::from_millis(rem_ms.max(16));
            if d < tunggu {
                tunggu = d;
            }
        }

        // Bangun tepat saat debounce simpan setelan / catatan / kalender .ics selesai (400 ms).
        for debounce_at in [self.save_at, self.notes_save_at, self.calendar_debounce_at]
            .into_iter()
            .flatten()
        {
            let elapsed = debounce_at.elapsed();
            let rem = Duration::from_millis(400)
                .saturating_sub(elapsed)
                .max(Duration::from_millis(16));
            if rem < tunggu {
                tunggu = rem;
            }
        }

        // Bangun lebih awal jika belum di-trim saat pertama kali masuk kondisi tertutup stabil
        if !self.trimmed && self.open.pos < 0.01 && !self.show_settings {
            tunggu = tunggu.min(Duration::from_millis(3200));
        }

        if self.shutdown_pending {
            tunggu = tunggu.min(Duration::from_millis(50));
        }

        tunggu
    }
}

impl eframe::App for Noktah {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.queue_pending_saves();
        let _ = crate::infrastructure::bg_io::flush_pending(Duration::from_millis(1200));
        let _ = crate::infrastructure::logger::flush_pending(Duration::from_millis(800));
        crate::infrastructure::os::cleanup_tray();
    }
}

impl Noktah {
    pub(crate) fn handle_tasks_shortcuts(&mut self, ctx: &egui::Context, now_ms: i64) {
        use crate::app::TasksView;

        let (prev, next, snooze, done, toggle_hist) = ctx.input(|i| {
            if i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command {
                return (false, false, None, false, false);
            }
            let prev = i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::K);
            let next = i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::J);
            let snooze = if i.key_pressed(egui::Key::Num1) {
                Some(5)
            } else if i.key_pressed(egui::Key::Num2) {
                Some(10)
            } else if i.key_pressed(egui::Key::Num3) {
                Some(30)
            } else {
                None
            };
            let done = i.key_pressed(egui::Key::D);
            let toggle_hist = i.key_pressed(egui::Key::H);
            (prev, next, snooze, done, toggle_hist)
        });

        if toggle_hist {
            self.tasks_view = if self.tasks_view == TasksView::History {
                TasksView::Tasks
            } else {
                TasksView::History
            };
            return;
        }

        if self.tasks_view != TasksView::Tasks {
            return;
        }

        if (prev || next) && !self.todos.is_empty() {
            let cur = self
                .selected_task_id
                .as_deref()
                .and_then(|id| self.todos.iter().position(|t| t.id == id));
            let target = match cur {
                Some(idx) if prev => idx.saturating_sub(1),
                Some(idx) => (idx + 1).min(self.todos.len() - 1),
                None if prev => self.todos.len() - 1,
                None => 0,
            };
            self.selected_task_id = Some(self.todos[target].id.clone());
        }

        if let Some(id) = self.selected_task_id.clone() {
            if let Some(minutes) = snooze {
                self.snooze_reminder(&id, minutes, now_ms);
            } else if done {
                self.complete_reminder(&id);
            }
        }
    }

    pub(crate) fn update_frame(&mut self, ctx: &egui::Context) {
        if self.frames == 0 {
            let mut visuals = egui::Visuals::dark();
            // Background warna gelap elegan untuk input TextEdit (#1C1D22) agar batas kotaknya jelas di atas latar hitam
            visuals.extreme_bg_color = egui::Color32::from_rgb(28, 29, 34);
            // Tombol dan widget bawaan (button, textedit, slider)
            visuals.widgets.inactive.bg_fill =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 24);
            visuals.widgets.inactive.fg_stroke =
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(240, 242, 248));
            visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.inactive.rounding = egui::Rounding::same(8.0);

            visuals.widgets.hovered.bg_fill =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42);
            visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
            visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.hovered.rounding = egui::Rounding::same(8.0);

            visuals.widgets.active.bg_fill =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 56);
            visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
            visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.active.rounding = egui::Rounding::same(8.0);

            visuals.widgets.open.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.noninteractive.fg_stroke =
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(185, 190, 204));
            visuals.window_stroke = egui::Stroke::NONE;

            ctx.set_visuals(visuals);
            crate::presentation::fonts::install_bundled(ctx);
        }

        if let Some(loaded) = self
            .cjk_fonts_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.cjk_fonts_rx = None;
            crate::presentation::fonts::apply_cjk_fallbacks(ctx, loaded);
        }

        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 1.0 / 20.0);
        self.last_frame = now;
        self.frames += 1;

        let quit_requested = match &self.quit_flag {
            Some(flag) => flag.swap(false, Ordering::AcqRel),
            None => crate::infrastructure::os::take_quit_requested(),
        } || ctx.input(|i| i.viewport().close_requested());
        if quit_requested && !self.shutdown_pending {
            self.begin_shutdown(None);
        }
        if self.shutdown_pending {
            self.poll_bg_io(ctx);
            self.handle_shutdown_timeout(now);
            if self.shutdown_pending {
                ctx.request_repaint_after(Duration::from_millis(25));
                return;
            }
            if self.allow_force_quit_until.is_none()
                && !matches!(
                    self.update_status,
                    crate::infrastructure::updater::UpdateStatus::Error(_)
                )
            {
                return;
            }
        }

        // Periksa status daya / baterai dan pergantian hari setiap 4 detik
        if self.frames <= 1 || self.last_power_check.elapsed() >= Duration::from_secs(4) {
            self.last_power_check = now;
            let (charging, pct) = crate::infrastructure::os::power_status();
            self.is_charging = charging;
            self.battery_pct = pct;
            self.check_daily_reset();
        }

        // Jalankan ticking Pomodoro berdasarkan detik yang benar-benar berlalu (tahan tidur idle 60s)
        let pomo_elapsed = self.last_pomodoro_tick.elapsed();
        if pomo_elapsed >= Duration::from_secs(1) {
            let secs = pomo_elapsed.as_secs();
            let wall_now = chrono::Local::now().timestamp();
            let wall_elapsed = wall_now
                .saturating_sub(self.last_pomodoro_wall_sec)
                .max(0) as u64;
            self.last_pomodoro_tick += Duration::from_secs(secs);
            self.last_pomodoro_wall_sec = wall_now;
            let resumed = crate::infrastructure::platform::take_system_resume_flag();
            if self.pomodoro.running
                && (resumed
                    || wall_elapsed > secs.saturating_add(noktah_core::SLEEP_GAP_THRESHOLD_SECS))
            {
                self.handle_pomodoro_sleep_resume(wall_elapsed.max(secs));
            } else if self.pomodoro.running && self.pomodoro.advance(secs) {
                let msg = match self.pomodoro.mode {
                    PomodoroMode::Focus => self.tr("focus.done_work"),
                    _ => self.tr("focus.done_break"),
                };
                self.banner = Some((msg.to_string(), Instant::now()));
                self.save_pomodoro();
            }
        }

        // --- morph ------------------------------------------------------
        let screen = ctx.screen_rect();

        // Garis tipis dipakai saat setelan "notch minimal" menyala, ATAU saat
        // lagu sedang berganti. Yang kedua bersifat sementara: menyusut dulu,
        // lalu membesar lagi begitu lirik lagu baru siap.
        let transisi = self.transisi_at.is_some();
        let minimal_target = if self.settings.minimal_notch || transisi {
            1.0
        } else {
            0.0
        };
        self.minimal_mix.target = minimal_target;
        self.minimal_mix.set_spec(if minimal_target > 0.5 {
            MORPH_MINIMAL_IN
        } else {
            MORPH_MINIMAL_OUT
        });
        self.mascot.reduce_motion = self.reduce_motion;
        if self.reduce_motion {
            self.minimal_mix.snap();
        } else {
            self.minimal_mix.step(dt);
        }
        let mix = self.minimal_mix.pos;

        // Uji hover memakai bentuk frame sebelumnya. Ini disengaja: kalau uji
        // hover memakai bentuk yang baru saja digerakkan oleh hover itu
        // sendiri, hasilnya bisa berayun di tepi (masuk → membesar → kursor
        // kini di dalam → keluar → mengecil → …).
        let (open_w, open_h) = self.target_open_size();
        let target_r = self.target_radius();
        let previous_base = layout::notch_rect(
            self.open.pos,
            self.open_h.pos,
            self.pill.pos,
            mix,
            screen,
            open_w,
            open_h,
        );
        let previous_outer = layout::outer_shell_rect(previous_base, self.dock_open.pos);
        let (cx, cy) = self.hover.get();
        let cursor = egui::pos2(cx, cy);
        let is_fs =
            self.settings.fullscreen_autohide && self.hover.fullscreen.load(Ordering::Relaxed);
        let peek_intent = (-2.0..=10.0).contains(&cy)
            && cx >= previous_base.left() - 24.0
            && cx <= previous_base.right() + 24.0;
        let fs_suppressed = is_fs
            && self.open.target == 0.0
            && !peek_intent
            && self.pending_permissions.is_empty();
        let inside = !fs_suppressed && previous_outer.contains(cursor);

        // Satu zona dock mencakup pita tetap di panel dasar dan seluruh menu
        // yang telah tumbuh di bawahnya. Ini membuat perjalanan kursor dari
        // strip ke tab tetap mempertahankan spring dan linger yang sama.
        if layout::dock_hover_zone(previous_base, self.dock_open.pos).contains(cursor) {
            self.dock_hover_since.get_or_insert(now);
            self.dock_linger = now;
        } else {
            self.dock_hover_since = None;
        }

        // Mesin seret mendatar pill tertutup: membaca kursor layar fisik agar
        // pergerakan jendela tidak menimbulkan umpan balik/getar.
        let pill_closed = self.open.target == 0.0 && self.open.pos < 0.05;
        let egui_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let egui_down = ctx.input(|i| i.pointer.primary_down());
        let primary_down = if cfg!(windows) {
            crate::infrastructure::platform::is_left_mouse_down()
        } else {
            egui_down
        };
        let drag_active_before = !matches!(
            self.notch_drag,
            crate::infrastructure::platform::NotchDragPhase::Idle
        );
        let need_drag_step = drag_active_before
            || (self.settings.notch_move_enabled
                && pill_closed
                && self.pending_permissions.is_empty()
                && !fs_suppressed
                && inside
                && egui_pressed);
        let drag_out = if need_drag_step {
            let drag_pill_w = self.pill.pos.clamp(0.0, layout::PILL_MAX);
            let content_w = crate::infrastructure::platform::notch_content_width(drag_pill_w);
            let metrics = crate::infrastructure::platform::window_drag_metrics(&self.hover);
            let (fallback_cx, fallback_wx) = match self.notch_drag {
                crate::infrastructure::platform::NotchDragPhase::Pressed {
                    start_cursor_x,
                    start_window_x,
                }
                | crate::infrastructure::platform::NotchDragPhase::Dragging {
                    start_cursor_x,
                    start_window_x,
                    ..
                } => (start_cursor_x, start_window_x),
                crate::infrastructure::platform::NotchDragPhase::Idle => (0, 0),
            };
            let drag_input = crate::infrastructure::platform::DragInput {
                enabled: self.settings.notch_move_enabled,
                pill_closed,
                has_pending_perm: !self.pending_permissions.is_empty(),
                fs_suppressed,
                inside_pill: inside,
                primary_pressed: egui_pressed,
                primary_down,
                cursor_screen_x: metrics.map(|m| m.cursor_screen_x).unwrap_or(fallback_cx),
                window_x: metrics.map(|m| m.window_x).unwrap_or(fallback_wx),
                window_width: metrics
                    .map(|m| m.window_width)
                    .unwrap_or(layout::WINDOW_W.round() as i32),
                work_left: metrics.map(|m| m.work_left).unwrap_or(0),
                work_right: metrics
                    .map(|m| m.work_right)
                    .unwrap_or(layout::WINDOW_W.round() as i32),
                content_logical_w: content_w,
                dpi: metrics.map(|m| m.dpi).unwrap_or(96),
                current_offset: self.settings.effective_notch_offset(),
            };
            let (next_phase, out) =
                crate::infrastructure::platform::step_notch_drag(self.notch_drag, drag_input);
            self.notch_drag = next_phase;
            out
        } else {
            crate::infrastructure::platform::DragOutput::default()
        };
        // Pelepasan tombol dibaca langsung dari Win32, bisa satu frame lebih awal
        // dari event egui. Tahan supresi sampai egui juga melihat pelepasannya,
        // supaya seret tidak berakhir sebagai klik pada maskot atau tombol musik.
        let egui_released = ctx.input(|i| i.pointer.primary_released());
        self.drag_suppress_click = drag_out.suppress_click
            || (self.drag_suppress_click && (egui_down || egui_released));
        crate::infrastructure::platform::set_drag_monitor_lock(&self.hover, drag_out.hold_active);
        if let Some(off) = drag_out.commit_offset {
            self.settings.notch_offset = off;
            self.touch_settings();
        }
        if drag_out.show_drag_cursor {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        // Hover intent: panel tidak membuka begitu kursor menyentuh. Ia
        // menunggu kursor diam selama `hover_delay_ms` — jalan kaki yang
        // sekadar lewat di atas notch tidak lagi membukanya.
        if !inside && !drag_out.hold_active {
            self.suppress_hover = false;
        }
        if drag_out.suppress_hover_after {
            self.suppress_hover = true;
            self.hover_since = None;
        }
        let can_hover = !self.suppress_hover;

        let mut berubah = false;
        if inside && !self.hovered && can_hover && !drag_out.block_hover {
            let since = *self.hover_since.get_or_insert(Instant::now());
            let jeda = self.hover_delay();
            if since.elapsed() >= jeda {
                self.hover_since = None;
                berubah = true;
            }
        } else {
            if !inside {
                self.hover_since = None;
            }
            if !inside && self.hovered && !drag_out.hold_active {
                berubah = true;
            }
        }

        // Tarik event IPC lebih awal agar PermissionRequest atau tile --pin-mini
        // langsung mengupdate target bentuk dan pending permissions di frame yang sama
        let permission_opened = self.poll_ipc();
        if !self.pending_permissions.is_empty()
            && !matches!(
                self.notch_drag,
                crate::infrastructure::platform::NotchDragPhase::Idle
            )
        {
            self.notch_drag = crate::infrastructure::platform::NotchDragPhase::Idle;
            self.hover.dragging.store(false, Ordering::Relaxed);
            crate::infrastructure::platform::set_drag_monitor_lock(&self.hover, false);
        }

        // Guard anti-stuck: jika cursor di luar dan tidak ada antrean approval,
        // panel wajib menutup kembali ke minimize.
        if !inside && self.pending_permissions.is_empty() && self.open.target > 0.0 {
            self.open.target = 0.0;
            self.open_h.target = 0.0;
            self.hovered = false;
            self.hover_since = None;
            self.open_h.set_spec(MORPH_CLOSE_H);
            self.open.set_spec(MORPH_CLOSE_W);
            berubah = false;
        }

        if berubah {
            self.hovered = inside;
            let should_open = inside || !self.pending_permissions.is_empty();
            let target = if should_open { 1.0 } else { 0.0 };
            self.open.target = target;
            self.open_h.target = target;
            // Buka: lebar dulu, tinggi menyusul (terasa melar).
            // Tutup: tinggi dulu, lebar menyusul (terasa mengempis).
            if should_open {
                if inside && self.open.pos < 0.05 && self.pending_permissions.is_empty() {
                    if let Some(p) = self.resolve_default_page() {
                        self.current_page = p;
                    }
                }
                self.open.set_spec(MORPH_OPEN_W);
                self.open_h.set_spec(MORPH_OPEN_H);
            } else {
                self.open_h.set_spec(MORPH_CLOSE_H);
                self.open.set_spec(MORPH_CLOSE_W);
            }
        }
        if !self.pending_permissions.is_empty() {
            self.open.target = 1.0;
            self.open_h.target = 1.0;
        }
        self.hover
            .expanded
            .store(self.open.target > 0.5, Ordering::Relaxed);

        if self.open.pos > 0.5 {
            if self.pending_permissions.is_empty()
                && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.close_panel();
            } else {
                let alt_idx = ctx.input(|i| {
                    if !i.modifiers.alt {
                        return None;
                    }
                    const KEYS: [egui::Key; 7] = [
                        egui::Key::Num1,
                        egui::Key::Num2,
                        egui::Key::Num3,
                        egui::Key::Num4,
                        egui::Key::Num5,
                        egui::Key::Num6,
                        egui::Key::Num7,
                    ];
                    KEYS.iter().position(|k| i.key_pressed(*k))
                });
                if let Some(idx) = alt_idx {
                    let active_pages = self.active_nav_pages();
                    if let Some(target_page) = active_pages.get(idx).copied() {
                        self.current_page = target_page;
                    }
                } else if self.pending_permissions.is_empty()
                    && self.current_page == NotchPage::Tasks
                    && !ctx.wants_keyboard_input()
                {
                    let now_ms = chrono::Local::now().timestamp_millis();
                    self.handle_tasks_shortcuts(ctx, now_ms);
                }
            }
        }

        // Saat idle, aplikasi tidur sampai 500 ms. Tanpa ini, frame pertama
        // animasi sudah melompat 50 ms ke depan — bentuknya "meletus" alih-alih
        // mulai dari diam.
        let anim_dt = if berubah || permission_opened { 0.0 } else { dt };

        // Lebar pill ikut dianimasikan: isinya berubah saat lagu mulai/berhenti,
        // dan lompatan 193 → 489 px itu yang paling terasa kasar.
        //
        // Sneak peek: selama masa intip setelah lagu berganti, pill ditahan
        // pada lebar "sedang memutar dengan judul" — judul + artis lagu baru
        // terbaca, lalu menyusut sendiri.
        let peek = self.peek_until.map(|t| Instant::now() < t).unwrap_or(false);
        let banner_active = self.effective_banner().is_some();

        let now_utc_ms = chrono::Utc::now().timestamp_millis();
        if self.custom_tiles.prune_expired(now_utc_ms) && self.custom_tiles.is_empty() {
            self.system_tiles_mode = false;
        }

        self.pill.target = self.compute_pill_target();

        // Dock terbuka selama kursor berada di daerahnya, dengan jeda 250 ms
        // setelah kursor terakhir terlihat. Jeda itu yang membuat kursor bisa
        // berpindah dari strip ke ikon tanpa dock menutup di tengah jalan.
        //
        // Saat panel tertutup, dock tidak relevan — targetnya 0.
        let panel_open = self.open_h.pos > 0.5;
        let dock_hover =
            self.dock_hover_since.is_some() || self.dock_linger.elapsed() < layout::DOCK_LINGER;
        self.dock_open.target = if panel_open && dock_hover { 1.0 } else { 0.0 };
        self.lyrics_anim.target = if self.settings.lyrics_enabled
            && self.can_show_lyrics_panel(open_w)
        {
            1.0
        } else {
            0.0
        };

        self.lyrics_full_anim.target =
            if self.settings.lyrics_full && self.lyrics_anim.target > 0.5 {
                1.0
            } else {
                0.0
            };

        // Pegas posisi baris lirik HANYA dimajukan `draw_page_music` — sengaja
        // hanya di satu tempat, supaya tidak mungkin maju dua kali dalam satu
        // frame. Karena itu ia tidak boleh dihitung "bergerak" di halaman lain:
        // lihat `lyric_line_animating`.
        let music_lirik_bergerak = self.lyric_line_animating();

        if self.reduce_motion {
            // Langsung ke tujuan, tanpa pegas.
            self.open.snap();
            self.open_h.snap();
            self.pill.snap();
            self.scrubber_expand.snap();
            self.dock_open.snap();
            self.lyrics_anim.snap();
            self.lyrics_full_anim.snap();
            self.page_slide.snap();
            self.nav_bar_pos.snap();
            self.mascot.squish.snap();
        } else {
            self.open.step(anim_dt);
            self.open_h.step(anim_dt);
            self.pill.step(anim_dt);
            self.scrubber_expand.step(anim_dt);
            self.dock_open.step(anim_dt);
            self.lyrics_anim.step(anim_dt);
            self.lyrics_full_anim.step(anim_dt);
            self.page_slide.step(anim_dt);
            self.nav_bar_pos.step(anim_dt);
        }

        // Bentuk yang BENAR-BENAR digambar frame ini. Region jendela dan uji
        // klik memakai angka ini, bukan bentuk tujuan — kalau memakai tujuan,
        // panel terpotong di tengah animasi.
        let mut current_base = layout::notch_rect(
            self.open.pos,
            self.open_h.pos,
            self.pill.pos,
            mix,
            screen,
            open_w,
            open_h,
        );

        // Fullscreen Auto-Hide: geser notch ke luar layar jika aplikasi layar penuh aktif
        // kecuali kursor menyentuh <= 10 px tepi atas layar (peek intent) atau ada izin tertunda
        if fs_suppressed {
            current_base = current_base.translate(egui::vec2(0.0, -70.0));
        }

        let current_outer = layout::outer_shell_rect(current_base, self.dock_open.pos);
        self.hover
            .minimal_mix
            .store(mix.to_bits(), Ordering::Relaxed);
        self.hover
            .pill_w
            .store(self.pill.pos.to_bits(), Ordering::Relaxed);
        let mode_val = match self.settings.monitor_mode {
            noktah_core::MonitorMode::Primary => 0,
            noktah_core::MonitorMode::Cursor => 1,
            noktah_core::MonitorMode::Index(idx) => 2 + idx,
        };
        self.hover.monitor_mode.store(mode_val, Ordering::Relaxed);
        // Pakai lebar yang SEDANG dianimasikan, bukan tujuannya: di tepi layar
        // jendela harus bergeser seiring pill melebar, bukan melompat duluan.
        let pill_target_w = self.pill.pos.clamp(0.0, layout::PILL_MAX);
        self.hover
            .pill_target_w
            .store(pill_target_w.to_bits(), Ordering::Relaxed);
        let effective_offset = drag_out
            .live_offset
            .unwrap_or_else(|| self.settings.effective_notch_offset());
        self.hover
            .notch_offset
            .store(effective_offset.to_bits(), Ordering::Relaxed);
        // Selama UI memindahkan jendela sendiri, pemantau tidak ikut campur.
        let ui_pegang_posisi = drag_out.hold_active
            || drag_out.live_offset.is_some()
            || (effective_offset != 0.0 && !self.pill.settled());
        self.hover.dragging.store(ui_pegang_posisi, Ordering::Relaxed);
        if ui_pegang_posisi {
            crate::infrastructure::platform::apply_window_offset(
                &self.hover,
                effective_offset,
                pill_target_w,
            );
        }
        self.hover.ears.store(self.settings.ears, Ordering::Relaxed);
        self.hover.open_w.store(open_w.to_bits(), Ordering::Relaxed);
        self.hover.open_h.store(open_h.to_bits(), Ordering::Relaxed);
        self.hover
            .dock_open
            .store(self.dock_open.pos.to_bits(), Ordering::Relaxed);
        if let Ok(mut cur) = self.hover.cur.lock() {
            *cur = (
                current_outer.left(),
                current_outer.top(),
                current_outer.right(),
                current_outer.bottom(),
            );
        }
        self.hover.cur_r.store(
            layout::radius(self.open_h.pos, mix, target_r).to_bits(),
            Ordering::Relaxed,
        );
        // Region dan klik-tembus dipasang dari sini, bukan dari thread
        // pemantau: bentuk yang menerima klik harus identik dengan bentuk yang
        // baru digambar.
        #[cfg(windows)]
        {
            let scale = self.hover.scale.load(Ordering::Relaxed) as f32 / 96.0;
            let scale = if scale > 0.0 { scale } else { 1.0 };
            crate::infrastructure::platform::sync_region(&self.hover, current_outer, scale);
            // `inside` dihitung dari bentuk frame SEBELUMNYA; pakai bentuk
            // yang baru saja digambar supaya klik pertama tidak tembus.
            let (mx, my) = self.hover.get();
            crate::infrastructure::platform::set_click_through(
                &self.hover,
                !drag_out.hold_active && !current_outer.contains(egui::pos2(mx, my)),
            );
        }

        // Minta frame berikutnya secepat mungkin selama masih ada yang
        // bergerak. `request_repaint_after(16ms)` hanya menambah timer 16 ms di
        // atas waktu frame yang sudah dipakai — hasilnya 20–33 ms per frame,
        // yaitu 30–50 fps, bukan 60. `request_repaint()` menyerahkan irama ke
        // vsync dan itu yang dipakai di sini.
        let animating = !self.open.settled()
            || !self.open_h.settled()
            || !self.pill.settled()
            || !self.minimal_mix.settled()
            || !self.scrubber_expand.settled()
            || !self.dock_open.settled()
            || !self.lyrics_anim.settled()
            || !self.lyrics_full_anim.settled()
            || !self.page_slide.settled()
            || !self.nav_bar_pos.settled()
            || !self.mascot.squish.settled()
            || !matches!(
                self.notch_drag,
                crate::infrastructure::platform::NotchDragPhase::Idle
            )
            || music_lirik_bergerak
            // Sneak peek menahan pill melebar; setelah lewat, pill menyusut
            // lagi — itu masih gerak, jadi jangan tidur sebelum selesai.
            || peek
            || banner_active
            || (self.mini_lyric_at.elapsed().as_secs_f32() < 0.35 && self.media.active);
        // Pemantau kursor memotong region jendela. Kalau ia tetap menunggu
        // 40 ms, tepi panel yang sedang membesar terpotong 2–3 frame. Selama
        // morph berjalan, ia dipacu lebih rapat.
        self.hover.animating.store(animating, Ordering::Relaxed);

        // Perbarui tema aktif (opsi aksen dinamis dari album art ala Mochy-Music)
        let base_theme = Theme::from_settings(&self.settings);
        let use_album_accent = if self.open.pos < 0.35 {
            self.show_media_in_mini()
        } else {
            self.media.active
        };
        self.theme = if self.settings.dynamic_accent && use_album_accent && self.album_accent.is_some() {
            base_theme.with_accent(self.album_accent.unwrap())
        } else {
            base_theme
        };

        // --- data -------------------------------------------------------
        let sys_needed = (self.open.pos > 0.2 && self.current_page == NotchPage::System)
            || (self.open.pos <= 0.5
                && self.minimal_mix.pos < 0.95
                && (self.settings.mini_cpu || self.settings.mini_ram));
        if sys_needed && now.duration_since(self.stats_at) > Duration::from_secs(1) {
            self.sys.tick();
            self.stats_at = now;
        }

        // Visualizer hanya perlu hidup saat equalizer benar-benar terlihat DAN
        // ada lagu yang diputar. Tanpa syarat "sedang diputar", thread ini
        // membaca audio sistem 35 kali per detik selamanya — terukur ~40% satu
        // core saat aplikasi diam, karena tiap pembacaan meminta repaint.
        let equalizer_tampil = self.media.active
            && self.media.playing
            && self.open.pos < 0.35
            && self.minimal_mix.pos < 0.5
            && self.settings.mini_wave;
        self.bands.set_active(equalizer_tampil);

        while let Ok(bands) = self.bands.rx.try_recv() {
            self.levels = bands;
        }

        let now_ms = chrono::Local::now().timestamp_millis();
        self.poll_media(ctx);
        if self.media.active && !self.media.playing {
            self.media_paused_since.get_or_insert(now);
        } else {
            self.media_paused_since = None;
        }
        self.poll_ai();
        self.poll_weather();
        self.poll_quota();
        self.poll_updater();
        self.poll_calendar();
        self.poll_audio_device();
        self.poll_file_drop(ctx);
        self.poll_bg_io(ctx);

        // Pembaruan fisika & ekspresi mascot Noki
        if self.mascot_visible()
            || self.agent.active
            || self.mascot.dizzy_timer > 0.0
            || !self.mascot.squish.settled()
        {
            let (mx, my) = self.hover.get();
            let cursor = egui::pos2(mx, my);
            let is_minimized = self.open.pos < 0.2;
            let mascot_center = if is_minimized {
                egui::pos2(current_base.left() + 32.0, current_base.center().y)
            } else {
                current_base.center()
            };
            if self.collapsed_idle_mascot() && !self.cursor_in_notch_proximity() {
                // Di luar zona proximity saat notch tertutup & idle: bekukan gaze
                // (jangan oper `None` ke `MascotState::update` karena itu memicu
                // osilasi sin/cos) dan jangan reset timer tidur / `is_sleeping`.
                if self.mascot.reduce_motion {
                    self.mascot.squish.target = 1.0;
                    self.mascot.squish.snap();
                    self.mascot.bounce_y = 0.0;
                    self.mascot.dizzy_timer = 0.0;
                    self.mascot.click_count = 0;
                    self.mascot.particles.clear();
                    self.mascot.is_happy = false;
                    self.mascot.is_surprised = false;
                    self.mascot.blink = 1.0;
                    self.mascot.eye_yaw = 0.0;
                    self.mascot.eye_pitch = 0.0;
                    self.mascot.current_yaw = 0.0;
                    self.mascot.current_pitch = 0.0;
                } else {
                    let dt_clamped = dt.clamp(0.001, 0.05);
                    self.mascot.squish.step(dt_clamped);
                    if self.mascot.dizzy_timer > 0.0 {
                        self.mascot.dizzy_timer = (self.mascot.dizzy_timer - dt_clamped).max(0.0);
                    }
                    self.mascot.is_happy = false;
                    self.mascot.is_surprised = false;
                    self.mascot.bounce_y = 0.0;
                    self.mascot.blink = if self.mascot.is_sleeping { 0.05 } else { 1.0 };
                    if self.mascot.last_cursor.is_none()
                        || self
                            .mascot
                            .last_cursor
                            .is_some_and(|c| (c - mascot_center).length() < 36.0)
                    {
                        self.mascot.last_cursor = Some(cursor);
                    }
                    let gaze_lerp = (dt_clamped * 9.0).min(1.0);
                    self.mascot.current_yaw +=
                        (self.mascot.eye_yaw - self.mascot.current_yaw) * gaze_lerp;
                    self.mascot.current_pitch +=
                        (self.mascot.eye_pitch - self.mascot.current_pitch) * gaze_lerp;
                    if self.mascot_gaze_settled() {
                        self.mascot.current_yaw = self.mascot.eye_yaw;
                        self.mascot.current_pitch = self.mascot.eye_pitch;
                    }
                }
            } else {
                let anim_t = self.anim.elapsed().as_secs_f32();
                self.mascot.update(
                    dt,
                    anim_t,
                    Some(cursor),
                    mascot_center,
                    &self.agent.status,
                    true,
                );
            }
        }

        // Posisi lagu dihaluskan di antara dua pembacaan SMTC (500 ms),
        // supaya lirik tidak melompat tiap setengah detik.
        if self.media.playing {
            self.media.position_ms += (dt * 1000.0) as i64;
            if self.media.duration_ms > 0 {
                self.media.position_ms = self.media.position_ms.min(self.media.duration_ms);
            }
        }

        self.check_reminders(now_ms);
        self.check_calendar_reminders(chrono::Local::now().timestamp());
        self.flush_saves(now);
        if self.banner.as_ref().map(|(_, at)| at.elapsed().as_secs_f32() >= 4.0).unwrap_or(false) {
            self.banner = None;
        }

        // Tarik hasil blur latar belakang dari worker thread jika sudah siap dan cocok generasi
        while let Ok(out) = self.blur_worker.rx.try_recv() {
            if out.generation != self.glass_gen {
                continue;
            }
            self.glass_in_flight = false;
            self.glass_has_capture = out.has_capture;
            if let Some(img) = out.image {
                self.glass_tex = Some(ctx.load_texture(
                    "glass-bg",
                    img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }

        // Mode Kaca: tangkap layar dan kaburkan di worker thread untuk latar panel notch
        if !self.settings.glass_effect.uses_blur() {
            if self.glass_has_capture || self.glass_tex.is_some() || self.glass_in_flight {
                self.glass_gen = self.glass_gen.wrapping_add(1);
                let _ = self
                    .blur_worker
                    .tx
                    .send(crate::infrastructure::blur::BlurCmd::ClearCache);
            }
            self.glass_tex = None;
            self.glass_has_capture = false;
            self.glass_in_flight = false;
            self.glass_dirty = false;
        } else {
            match self.blur_capture_action() {
                BlurCaptureAction::CaptureFresh => {
                    if let Some((x, y, w, h)) = crate::infrastructure::platform::window_rect() {
                        if self
                            .blur_worker
                            .tx
                            .send(crate::infrastructure::blur::BlurCmd::CaptureAndProcess {
                                generation: self.glass_gen,
                                x,
                                y,
                                w,
                                h,
                                passes: self.settings.glass_blur_radius,
                                saturation: self.settings.glass_saturation,
                            })
                            .is_ok()
                        {
                            self.glass_in_flight = true;
                        }
                    }
                    self.glass_dirty = false;
                }
                BlurCaptureAction::ReprocessCached => {
                    if self
                        .blur_worker
                        .tx
                        .send(crate::infrastructure::blur::BlurCmd::Reprocess {
                            generation: self.glass_gen,
                            passes: self.settings.glass_blur_radius,
                            saturation: self.settings.glass_saturation,
                        })
                        .is_ok()
                    {
                        self.glass_in_flight = true;
                    }
                    self.glass_dirty = false;
                }
                BlurCaptureAction::None => {}
            }
        }

        // --- gambar -----------------------------------------------------
        self.draw_shell(ctx, current_outer);
        let panel_alpha = ((self.open_h.pos - 0.20) / 0.65).clamp(0.0, 1.0);
        if panel_alpha > 0.01 {
            self.draw_panel(ctx, current_base, current_outer, panel_alpha);
        }

        // Secondary viewport (Settings) digambar setelah render shell & panel utama selesai,
        // mencegah glitch putih akibat context Glow switch di awal frame.
        if self.show_settings {
            let persist_gen_before = self.persist_gen;
            let mut close_settings = false;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("noktah_settings_window"),
                egui::ViewportBuilder::default()
                    .with_title("Noktah Settings")
                    .with_inner_size([740.0, 520.0])
                    .with_min_inner_size([640.0, 460.0])
                    .with_decorations(true)
                    .with_resizable(true)
                    // Jendela setelan selalu di atas: begitu dibuka ia langsung
                    // terlihat, tidak tertutup jendela lain atau notch sendiri.
                    .with_always_on_top(),
                |ctx, _class| {
                    if self.draw_settings_window(ctx) {
                        close_settings = true;
                    }
                },
            );
            if self.persist_gen != persist_gen_before {
                ctx.request_repaint();
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            if close_settings {
                self.show_settings = false;
                self.queue_pending_saves();
                ctx.request_repaint();
            }
        }

        // --- hemat memori saat bentuk tertutup dan stabil (trim working set) -
        let is_idle_closed = !animating
            && self.open.pos < 0.01
            && !self.show_settings;

        if is_idle_closed {
            let since = *self.idle_since.get_or_insert(now);
            if since.elapsed() >= Duration::from_millis(3000) && !self.trimmed {
                crate::infrastructure::os::trim_working_set();
                self.glass_gen = self.glass_gen.wrapping_add(1);
                let _ = self
                    .blur_worker
                    .tx
                    .send(crate::infrastructure::blur::BlurCmd::ClearCache);
                self.glass_has_capture = false;
                self.glass_in_flight = false;
                self.trimmed = true;
            }
        } else {
            self.idle_since = None;
            self.trimmed = false;
        }

        if animating {
            // Tanpa timer: egui/winit langsung menyusun frame berikutnya pada
            // vsync, jadi 60/120/144 Hz semua terpakai penuh.
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(self.next_wake(now_ms));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::platform::Hover;
    use noktah_core::settings::GlassEffect;

    #[test]
    fn closed_trimmed_idle_frame_never_triggers_blur_capture() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Full;
        app.open.target = 0.0;
        app.open.pos = 0.0;
        app.glass_has_capture = false;
        app.glass_in_flight = false;
        app.trimmed = true;
        app.glass_dirty = false;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::None);

        // Even if glass_dirty is set while closed and trimmed, stay None.
        app.glass_dirty = true;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::None);

        // Opening from closed triggers CaptureFresh.
        app.open.target = 1.0;
        app.open.pos = 0.0;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::CaptureFresh);

        // Already open with cached capture and glass_dirty triggers ReprocessCached (no recapture).
        app.open.pos = 1.0;
        app.glass_has_capture = true;
        app.glass_dirty = true;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::ReprocessCached);

        // While a blur job is in flight, never spawn duplicate work.
        app.glass_in_flight = true;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::None);
        app.glass_in_flight = false;

        // Open with clean cache triggers None.
        app.glass_dirty = false;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::None);

        // Open with missing cache triggers CaptureFresh.
        app.glass_has_capture = false;
        assert_eq!(app.blur_capture_action(), BlurCaptureAction::CaptureFresh);
    }

    #[test]
    fn stale_blur_output_after_clear_cache_is_ignored() {
        use crate::infrastructure::blur::{BlurHandle, BlurOutput};
        use std::sync::mpsc::channel;

        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Full;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        let (cmd_tx, _cmd_rx) = channel();
        let (out_tx, out_rx) = channel();
        app.blur_worker = BlurHandle {
            tx: cmd_tx,
            rx: out_rx,
        };

        // Simulasikan ClearCache saat trim / mode kaca dimatikan sehingga glass_gen naik ke 1.
        app.glass_gen = 1;
        app.glass_has_capture = false;
        app.glass_in_flight = false;

        // Output dari job generasi 0 tiba terlambat setelah ClearCache.
        let img = egui::ColorImage::new([4, 4], egui::Color32::WHITE);
        out_tx
            .send(BlurOutput {
                generation: 0,
                image: Some(img),
                has_capture: true,
            })
            .unwrap();

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert!(
            !app.glass_has_capture,
            "BlurOutput generasi lama setelah ClearCache harus diabaikan"
        );
        assert!(
            app.glass_tex.is_none(),
            "tekstur kaca tidak boleh dipasang dari output generasi lama"
        );
    }

    #[test]
    fn permission_request_takes_precedence_over_same_frame_hover_exit() {
        use crate::infrastructure::ipc::IpcEvent;
        use noktah_core::model::PermissionDecision;
        use std::sync::mpsc::{channel, sync_channel};

        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        // Simulate notch currently hovered and expanded.
        app.hovered = true;
        app.open.target = 1.0;
        app.open.pos = 1.0;
        app.open_h.target = 1.0;
        app.open_h.pos = 1.0;
        app.current_page = NotchPage::Music;

        // Cursor moves well outside the notch in this frame.
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (0.0, 600.0);
        }

        // PermissionRequest arrives via IPC in the exact same frame as hover exit.
        let (ipc_tx, ipc_rx) = channel();
        app.ipc.rx = ipc_rx;
        let (resp_tx, _resp_rx) = sync_channel::<PermissionDecision>(1);
        ipc_tx
            .send(IpcEvent::PermissionRequest {
                request_id: "perm-same-frame".into(),
                tool_name: "Bash".into(),
                tool_input: serde_json::json!({"command": "echo hi"}),
                suggestions: vec![],
                session_title: Some("test-session".into()),
                responder: resp_tx,
            })
            .unwrap();

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert!(!app.hovered, "cursor exited notch so hovered should become false");
        assert!(!app.pending_permissions.is_empty());
        assert_eq!(app.open.target, 1.0, "pending permission must keep open.target == 1.0");
        assert_eq!(app.open_h.target, 1.0, "pending permission must keep open_h.target == 1.0");
        assert_eq!(app.current_page, NotchPage::Agent);
        assert!(hover.expanded.load(Ordering::Relaxed));

        // Once canceled while cursor remains outside, panel closes cleanly.
        ipc_tx
            .send(IpcEvent::PermissionCanceled("perm-same-frame".into()))
            .unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert!(app.pending_permissions.is_empty());
        assert_eq!(app.open.target, 0.0);
        assert_eq!(app.open_h.target, 0.0);
    }

    #[test]
    fn close_panel_suppress_hover_tidak_membuka_ulang_saat_kursor_masih_di_dalam() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 400.0));
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(screen);

        // Buka panel dan taruh kursor di dalam area notch terbuka.
        app.hovered = true;
        app.open.target = 1.0;
        app.open.pos = 1.0;
        app.open_h.target = 1.0;
        app.open_h.pos = 1.0;
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (400.0, 50.0);
        }

        // Panggil close_panel (seperti Escape) sementara kursor masih di dalam notch.
        app.close_panel();
        assert!(app.suppress_hover);
        assert!(!app.hovered);
        assert_eq!(app.open.target, 0.0);

        let _ = ctx.run(raw, |ctx| {
            app.update_frame(ctx);
        });

        assert!(
            !app.hovered && app.open.target == 0.0,
            "panel tidak boleh langsung membuka ulang selama kursor belum keluar dari notch"
        );
    }

    #[test]
    fn pomodoro_idle_multi_detik_dan_next_wake_aktif() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        app.pomodoro.running = true;
        app.pomodoro.remaining_secs = 120;
        app.last_pomodoro_tick = Instant::now()
            .checked_sub(Duration::from_secs(5))
            .unwrap_or_else(Instant::now);

        assert!(
            app.next_wake(0) <= Duration::from_millis(500),
            "next_wake harus bangun <= 500ms saat Pomodoro berjalan"
        );

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert!(
            app.pomodoro.remaining_secs <= 115,
            "tick multi-detik harus memajukan timer sebesar detik yang berlalu, bukan hanya 1 detik"
        );
    }

    #[test]
    fn pomodoro_frame_gap_melebihi_satu_jam_akurat() {
        let Some(backdated) = Instant::now().checked_sub(Duration::from_secs(4_200)) else {
            return;
        };
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        app.pomodoro.set_mode_with(PomodoroMode::Focus, 90, 15);
        app.pomodoro.toggle_run();
        app.last_pomodoro_tick = backdated;

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert!(
            app.pomodoro.remaining_secs <= 1_200 && app.pomodoro.remaining_secs >= 1_195,
            "sisa waktu setelah jeda 4200s pada sesi 5400s harus ~1200s, aktual {}",
            app.pomodoro.remaining_secs
        );
        assert!(app.pomodoro.running);
        assert!(app.banner.is_none());
        assert_eq!(app.pomodoro.sessions_today, 0);
    }

    #[test]
    fn pomodoro_frame_gap_melebihi_durasi_selesai_sekali_dan_matikan_dnd() {
        let Some(backdated) = Instant::now().checked_sub(Duration::from_secs(5_500)) else {
            return;
        };
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;
        app.settings.focus_dnd = true;

        app.pomodoro.set_mode_with(PomodoroMode::Focus, 90, 15);
        app.pomodoro.toggle_run();
        assert!(app.is_focus_dnd_active());
        app.last_pomodoro_tick = backdated;

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert_eq!(app.pomodoro.remaining_secs, 0);
        assert!(!app.pomodoro.running);
        assert_eq!(app.pomodoro.sessions_today, 1);
        assert!(app.banner.is_some());
        assert!(!app.is_focus_dnd_active());

        // Frame kedua dengan jeda besar lagi tidak boleh menggandakan sessions_today
        app.last_pomodoro_tick = backdated;
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert_eq!(app.pomodoro.sessions_today, 1);
    }

    #[test]
    fn pomodoro_frame_gap_saat_paused_tetap_stabil() {
        let Some(backdated) = Instant::now().checked_sub(Duration::from_secs(4_200)) else {
            return;
        };
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        app.pomodoro.set_mode_with(PomodoroMode::Focus, 90, 15);
        assert!(!app.pomodoro.running);
        app.last_pomodoro_tick = backdated;

        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert_eq!(app.pomodoro.remaining_secs, 5_400);
        assert!(!app.pomodoro.running);
        assert_eq!(app.pomodoro.sessions_today, 0);
        assert!(app.banner.is_none());
        assert!(
            app.last_pomodoro_tick.elapsed() < Duration::from_secs(5),
            "last_pomodoro_tick harus tetap dimajukan saat pause agar resume tidak melompat mundur"
        );
    }

    #[test]
    fn pomodoro_frame_gap_nol_dan_3600_detik() {
        let Some(backdated_3600) = Instant::now().checked_sub(Duration::from_secs(3_600)) else {
            return;
        };
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        // Gap ~0s: tidak mengurangi waktu secara signifikan
        app.pomodoro.set_mode_with(PomodoroMode::Focus, 90, 15);
        app.pomodoro.toggle_run();
        app.last_pomodoro_tick = Instant::now();
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert_eq!(app.pomodoro.remaining_secs, 5_400);
        assert!(app.pomodoro.running);

        // Gap 3_600s: sisa ~1_800s
        app.last_pomodoro_tick = backdated_3600;
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert!(
            app.pomodoro.remaining_secs <= 1_800 && app.pomodoro.remaining_secs >= 1_795,
            "sisa waktu setelah jeda 3600s pada sesi 5400s harus ~1800s, aktual {}",
            app.pomodoro.remaining_secs
        );
        assert!(app.pomodoro.running);
        assert!(app.banner.is_none());
    }

    #[test]
    fn pomodoro_sleep_resume_confirmation_no_double_count() {
        use noktah_core::model::{PomodoroPrompt, PomodoroState, Todo};

        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;

        // Tautkan tugas lalu hapus dari daftar todos (simulasi task terhapus).
        let todo = Todo {
            id: "task-del".into(),
            text: "Write design doc".into(),
            done: false,
            created_at: 0,
            due_at: None,
            notified_at: None,
        };
        app.todos.push(todo);
        app.pomodoro.link_task("task-del", "Write design doc");
        app.todos.clear();

        app.pomodoro.set_mode_with(PomodoroMode::Focus, 25, 5); // 1500s
        app.pomodoro.toggle_run();
        assert!(!app.pomodoro.advance(300)); // 1200s remaining

        // Sleep resume tidak boleh memajukan timer atau menghitung sesi.
        app.handle_pomodoro_sleep_resume(600);
        assert!(!app.pomodoro.running);
        assert_eq!(app.pomodoro.remaining_secs, 1200);
        assert_eq!(app.pomodoro.focus_secs_today, 300);
        assert_eq!(app.pomodoro.sessions_today, 0);
        assert_eq!(
            app.pomodoro.prompt,
            PomodoroPrompt::ConfirmResume {
                elapsed_secs: 600,
                captured_remaining: 1200,
            }
        );
        assert_eq!(
            app.pomodoro.linked_task_title.as_deref(),
            Some("Write design doc")
        );

        // Resume mempertahankan sisa waktu tanpa menghitung gap sleep.
        app.pomodoro.confirm_sleep_resume();
        assert!(app.pomodoro.running);
        assert_eq!(app.pomodoro.remaining_secs, 1200);
        assert_eq!(app.pomodoro.focus_secs_today, 300);
        assert_eq!(app.pomodoro.prompt, PomodoroPrompt::None);

        // Deteksi wall-clock gap lewat update_frame juga memicu ConfirmResume tanpa advance.
        app.last_pomodoro_tick = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now);
        app.last_pomodoro_wall_sec = chrono::Local::now()
            .timestamp()
            .saturating_sub(noktah_core::SLEEP_GAP_THRESHOLD_SECS as i64 + 120);
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });
        assert!(!app.pomodoro.running);
        assert_eq!(app.pomodoro.remaining_secs, 1200);
        assert!(matches!(
            app.pomodoro.prompt,
            PomodoroPrompt::ConfirmResume { .. }
        ));

        // Apply elapsed yang menyelesaikan sesi hanya menghitung sekali + snapshotting title.
        app.handle_pomodoro_sleep_resume(0); // no-op when paused
        app.pomodoro.prompt = PomodoroPrompt::ConfirmResume {
            elapsed_secs: 1500,
            captured_remaining: 1200,
        };
        assert!(app.pomodoro.confirm_sleep_apply_elapsed());
        assert!(!app.pomodoro.running);
        assert_eq!(app.pomodoro.remaining_secs, 0);
        assert_eq!(app.pomodoro.sessions_today, 1);
        assert_eq!(app.pomodoro.focus_secs_today, 1500);
        assert_eq!(app.pomodoro.task_summaries_today.len(), 1);
        assert_eq!(
            app.pomodoro.task_summaries_today[0].task_title,
            "Write design doc"
        );
        assert_eq!(app.pomodoro.task_summaries_today[0].sessions, 1);
        assert_eq!(
            app.pomodoro.prompt,
            PomodoroPrompt::OfferBreak {
                suggested: PomodoroMode::ShortBreak
            }
        );

        // Round-trip restart tidak boleh double-count sesi.
        let raw = serde_json::to_string(&app.pomodoro).unwrap();
        let mut reloaded: PomodoroState = serde_json::from_str(&raw).unwrap();
        assert_eq!(reloaded.sessions_today, 1);
        assert!(reloaded.current_session_counted);
        assert_eq!(
            reloaded.task_summaries_today[0].task_title,
            "Write design doc"
        );
        reloaded.remaining_secs = 1;
        reloaded.running = true;
        assert!(reloaded.advance(5));
        assert_eq!(reloaded.sessions_today, 1);
        assert_eq!(reloaded.task_summaries_today[0].sessions, 1);
    }

    #[test]
    fn next_wake_collapsed_idle_far_uses_minute_boundary_timer() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;
        app.trimmed = true;

        // Default settings enable mini_agent and disable reduce_motion.
        assert!(app.settings.mini_agent);
        assert!(!app.reduce_motion);
        assert!(app.mascot_visible());
        assert!(app.collapsed_idle_mascot());

        // Cursor far outside shape.expand(24.0).
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (0.0, 600.0);
        }
        assert!(!app.cursor_in_notch_proximity());

        let wake = app.next_wake(0);
        assert!(
            wake > Duration::from_millis(500) && wake <= Duration::from_secs(60),
            "collapsed idle far next_wake must sleep to minute boundary (>500ms), got {:?}",
            wake
        );

        // Even while mascot.is_sleeping is true, collapsed idle must not return 500ms early.
        app.mascot.is_sleeping = true;
        let wake_sleeping = app.next_wake(0);
        assert!(
            wake_sleeping > Duration::from_millis(500) && wake_sleeping <= Duration::from_secs(60),
            "collapsed sleeping idle far next_wake must sleep to minute boundary (>500ms), got {:?}",
            wake_sleeping
        );
    }

    #[test]
    fn collapsed_idle_far_cursor_movement_freezes_gaze_and_preserves_sleep() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;
        app.trimmed = true;
        app.pill.target = app.compute_pill_target();
        app.pill.snap();

        app.mascot.is_sleeping = true;
        app.mascot.last_move_sec = 12.5;
        app.mascot.eye_yaw = 0.25;
        app.mascot.current_yaw = 0.25;
        app.mascot.eye_pitch = -0.15;
        app.mascot.current_pitch = -0.15;

        // Move cursor between two distant desktop positions outside shape.expand(24.0).
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (100.0, 600.0);
        }
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (450.0, 720.0);
        }
        let _ = ctx.run(Default::default(), |ctx| {
            app.update_frame(ctx);
        });

        assert!(
            app.mascot.is_sleeping,
            "distant cursor movement must not clear is_sleeping while collapsed and idle"
        );
        assert_eq!(
            app.mascot.last_move_sec, 12.5,
            "distant cursor movement must not reset last_move_sec while collapsed and idle"
        );
        assert_eq!(app.mascot.eye_yaw, 0.25);
        assert_eq!(app.mascot.current_yaw, 0.25);
        assert_eq!(app.mascot.eye_pitch, -0.15);
        assert_eq!(app.mascot.current_pitch, -0.15);
        assert!(
            app.next_wake(0) > Duration::from_millis(500),
            "next_wake must stay on minute-boundary timer after distant cursor movement"
        );
    }

    #[test]
    fn next_wake_collapsed_idle_near_proximity_wakes_at_32ms_until_gaze_settles() {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;
        app.trimmed = true;

        let shape = hover.shape();
        // Place cursor inside shape.expand(24.0) (12px below bottom edge).
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (shape.center().x, shape.bottom() + 12.0);
        }
        assert!(app.cursor_in_notch_proximity());
        assert_eq!(
            app.next_wake(0),
            Duration::from_millis(32),
            "cursor inside shape.expand(24.0) must wake at 32ms"
        );

        // Move cursor outside proximity while gaze is still settling.
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (shape.center().x, shape.bottom() + 200.0);
        }
        assert!(!app.cursor_in_notch_proximity());
        app.mascot.eye_yaw = 0.5;
        app.mascot.current_yaw = 0.0;
        assert_eq!(
            app.next_wake(0),
            Duration::from_millis(32),
            "unsettled gaze after proximity exit must keep waking at 32ms"
        );

        // Once gaze settles, next_wake returns to minute-boundary idle sleep.
        app.mascot.current_yaw = 0.5;
        assert!(app.mascot_gaze_settled());
        assert!(
            app.next_wake(0) > Duration::from_millis(500),
            "once cursor exited and gaze settled, next_wake must return minute-boundary sleep"
        );
    }

    #[test]
    fn next_wake_active_agent_open_agent_page_and_playing_music_preserve_cadence() {
        use noktah_core::model::{AgentStatus, PermissionRequest};

        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover.clone(), &ctx);
        app.settings.glass_effect = GlassEffect::Off;
        app.settings.calendar_enabled = false;
        app.settings.audio_hud_enabled = false;
        app.trimmed = true;

        // Cursor far away throughout.
        if let Ok(mut pos) = hover.pos.lock() {
            *pos = (0.0, 600.0);
        }

        // 1. Active agent (ToolRunning) -> 32ms normally, 500ms under reduce_motion.
        app.agent.active = true;
        app.agent.status = AgentStatus::ToolRunning {
            tool: "Bash".into(),
            input: serde_json::json!({}),
            start_time: 0,
        };
        assert_eq!(app.next_wake(0), Duration::from_millis(32));
        app.reduce_motion = true;
        assert_eq!(app.next_wake(0), Duration::from_millis(500));
        app.reduce_motion = false;

        // 2. AwaitingApproval -> 16ms.
        app.agent.status = AgentStatus::AwaitingApproval(PermissionRequest {
            request_id: "req-1".into(),
            tool_name: "Bash".into(),
            tool_input: serde_json::json!({}),
            suggestions: vec![],
            session_title: None,
        });
        assert_eq!(app.next_wake(0), Duration::from_millis(16));

        // 3. Expanded Agent page while idle -> 32ms.
        app.agent.active = false;
        app.agent.status = AgentStatus::Idle;
        app.open.target = 1.0;
        app.open.pos = 1.0;
        app.open_h.target = 1.0;
        app.open_h.pos = 1.0;
        app.current_page = NotchPage::Agent;
        assert_eq!(app.next_wake(0), Duration::from_millis(32));

        // 4. Collapsed with music playing -> 32ms.
        app.open.target = 0.0;
        app.open.pos = 0.0;
        app.open_h.target = 0.0;
        app.open_h.pos = 0.0;
        app.media.active = true;
        app.media.playing = true;
        assert_eq!(app.next_wake(0), Duration::from_millis(32));
    }
}
