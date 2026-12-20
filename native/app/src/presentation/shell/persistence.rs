//! Sinkronisasi data dan penyimpanan persisten untuk Noktah.
//!
//! Mengatur penyimpanan ter-debounce untuk setelan (400 ms setelah disentuh)
//! serta penyimpanan langsung untuk tugas, obrolan, air, dan pomodoro.

use crate::app::Noktah;
use crate::infrastructure::bg_io::{BgIoCmd, ShutdownGate};
use crate::presentation::theme::Theme;
use noktah_core::reminders;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

impl Noktah {
    fn save_json_async<T: serde::Serialize>(&mut self, name: &'static str, value: &T) {
        self.persist_gen = self.persist_gen.wrapping_add(1);
        if let Ok(raw) = serde_json::to_string_pretty(value) {
            let _ = self.bg_io.tx.send(BgIoCmd::SaveJson { name, raw });
        }
    }

    /// Tandai setelan berubah; penulisan dilakukan 400 ms kemudian supaya
    /// menggeser slider tidak menulis file ratusan kali.
    pub fn touch_settings(&mut self) {
        self.lang = self.settings.language;
        self.theme = Theme::from_settings(&self.settings);
        self.glass_dirty = true;
        self.hover
            .minimal
            .store(self.settings.minimal_notch, Ordering::Relaxed);
        self.persist_gen = self.persist_gen.wrapping_add(1);
        self.save_at = Some(Instant::now());
    }

    pub fn save_todos(&mut self) {
        let copy = self.todos.clone();
        self.save_json_async("tasks.json", &copy);
    }

    pub fn save_chat(&mut self) {
        let copy = self.chat.clone();
        self.save_json_async("chat.json", &copy);
    }

    pub fn save_pomodoro(&mut self) {
        let copy = self.pomodoro.clone();
        self.save_json_async("pomodoro.json", &copy);
    }

    pub fn save_lyric_prefs(&mut self) {
        let copy = self.lyric_prefs.clone();
        self.save_json_async(crate::application::ports::files::LYRIC_PREFS, &copy);
        self.lyric_prefs_save_at = None;
    }

    #[allow(dead_code)]
    pub fn touch_lyric_prefs(&mut self) {
        self.persist_gen = self.persist_gen.wrapping_add(1);
        self.lyric_prefs_save_at = Some(Instant::now());
    }

    pub fn touch_notes(&mut self) {
        self.scratchpad.updated_at = chrono::Local::now().timestamp_millis();
        self.persist_gen = self.persist_gen.wrapping_add(1);
        self.notes_save_at = Some(Instant::now());
    }

    /// Jumlah tugas yang belum selesai, untuk badge di tab Tugas.
    pub fn todo_open_count(&self) -> usize {
        self.todos.iter().filter(|t| !t.done).count()
    }

    /// Mengantrekan perubahan setelan dan catatan yang masih tertahan debounce ke writer.
    pub(crate) fn queue_pending_saves(&mut self) {
        if self.save_at.is_some() {
            let copy = self.settings.clone();
            self.save_json_async("settings.json", &copy);
            self.save_at = None;
        }
        if self.notes_save_at.is_some() {
            let copy = self.scratchpad.clone();
            self.save_json_async("notes.json", &copy);
            self.notes_save_at = None;
        }
        if self.lyric_prefs_save_at.is_some() {
            let copy = self.lyric_prefs.clone();
            self.save_json_async(crate::application::ports::files::LYRIC_PREFS, &copy);
            self.lyric_prefs_save_at = None;
        }
    }

    pub(crate) fn flush_saves(&mut self, now: Instant) {
        if let Some(at) = self.save_at {
            if now.duration_since(at) > Duration::from_millis(400) {
                let copy = self.settings.clone();
                self.save_json_async("settings.json", &copy);
                self.save_at = None;
            }
        }
        if let Some(at) = self.notes_save_at {
            if now.duration_since(at) > Duration::from_millis(400) {
                let copy = self.scratchpad.clone();
                self.save_json_async("notes.json", &copy);
                self.notes_save_at = None;
            }
        }
        if let Some(at) = self.lyric_prefs_save_at {
            if now.duration_since(at) > Duration::from_millis(400) {
                let copy = self.lyric_prefs.clone();
                self.save_json_async(crate::application::ports::files::LYRIC_PREFS, &copy);
                self.lyric_prefs_save_at = None;
            }
        }
    }

    /// Satu jalur shutdown bersama (tray Keluar & restart pembaruan): antrekan seluruh
    /// perubahan yang belum ditulis, minta writer mengonfirmasi penulisan, lalu keluar di `poll_bg_io`.
    pub(crate) fn begin_shutdown(
        &mut self,
        staged_update: Option<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    ) {
        if self.shutdown_pending {
            return;
        }
        if staged_update.is_none()
            && self
                .allow_force_quit_until
                .map(|t| t > Instant::now())
                .unwrap_or(false)
        {
            let _ = crate::infrastructure::logger::flush_pending(Duration::from_millis(300));
            if !cfg!(test) {
                crate::infrastructure::os::cleanup_tray();
                std::process::exit(0);
            }
            self.allow_force_quit_until = None;
            return;
        }
        self.queue_pending_saves();
        self.shutdown_attempt_id = self.shutdown_attempt_id.wrapping_add(1);
        let attempt_id = self.shutdown_attempt_id;
        let gate = Arc::new(ShutdownGate::new());
        self.active_shutdown_attempt = Some(attempt_id);
        self.shutdown_snapshot_gen = self.persist_gen;
        self.shutdown_staged_restart = staged_update.is_some();
        self.shutdown_pending = true;
        self.shutdown_started_at = Some(Instant::now());
        self.shutdown_gate = Some(Arc::clone(&gate));
        let _ = self.bg_io.tx.send(BgIoCmd::PrepareShutdown {
            attempt_id,
            staged_update,
            gate,
        });
    }

    /// Menangani batas waktu konfirmasi writer saat proses shutdown agar UI tidak terkunci.
    pub(crate) fn handle_shutdown_timeout(&mut self, now: Instant) {
        if !self.shutdown_pending {
            return;
        }
        let Some(at) = self.shutdown_started_at else {
            return;
        };
        if now.saturating_duration_since(at)
            < Duration::from_millis(crate::infrastructure::os::SHUTDOWN_TIMEOUT_MS)
        {
            return;
        }
        if let Some(gate) = self.shutdown_gate.as_ref() {
            if !gate.try_cancel() {
                // Worker sudah commit; biarkan ShutdownReady segera menuntaskan frame ini.
                return;
            }
        }
        self.shutdown_gate = None;
        self.active_shutdown_attempt = None;
        self.shutdown_pending = false;
        self.shutdown_started_at = None;
        if self.shutdown_staged_restart {
            self.shutdown_staged_restart = false;
            self.update_status = crate::infrastructure::updater::UpdateStatus::Error(
                crate::infrastructure::updater::UpdateError::InstallError(
                    "Timed out waiting for background save before restart".into(),
                ),
            );
        } else {
            self.allow_force_quit_until = Some(now + Duration::from_secs(10));
            self.banner = Some((
                "Save flush timed out; click Quit again to force exit".into(),
                now,
            ));
        }
    }

    pub(crate) fn check_reminders(&mut self, now_ms: i64) {
        if self.is_focus_dnd_active() {
            return;
        }
        let clear_active = self.active_reminder.as_ref().is_some_and(|r| {
            r.shown_at.elapsed().as_secs_f32() >= 4.0
                || !self.todos.iter().any(|t| t.id == r.task_id && !t.done)
        });
        if clear_active {
            self.active_reminder = None;
        }

        self.reminder_queue.retain(|id| {
            self.todos
                .iter()
                .any(|t| t.id == *id && !t.done && t.notified_at.is_none())
        });

        let active_id = self.active_reminder.as_ref().map(|r| r.task_id.as_str());
        for task in reminders::missed_reminders(&self.todos, now_ms) {
            if active_id != Some(task.id.as_str())
                && !self.reminder_queue.iter().any(|id| id == &task.id)
            {
                self.reminder_queue.push_back(task.id);
            }
        }

        if self.active_reminder.is_none() {
            while let Some(next_id) = self.reminder_queue.pop_front() {
                if let Some(t) = self
                    .todos
                    .iter_mut()
                    .find(|t| t.id == next_id && !t.done && t.notified_at.is_none())
                {
                    t.notified_at = Some(now_ms);
                    let text = t.text.clone();
                    self.active_reminder = Some(crate::app::ActiveReminder {
                        task_id: next_id,
                        text,
                        shown_at: Instant::now(),
                    });
                    self.save_todos();
                    crate::infrastructure::logger::info("reminders", "Task reminder triggered");
                    break;
                }
            }
        }
    }

    pub(crate) fn check_daily_reset(&mut self) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut reset_occurred = false;
        if self.pomodoro.check_daily_reset(&today) {
            self.save_pomodoro();
            reset_occurred = true;
        }
        if reset_occurred {
            self.banner = Some((self.tr("daily.reset_banner").to_string(), Instant::now()));
        }
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::*;
    use crate::infrastructure::platform::Hover;
    use eframe::egui;
    use noktah_core::model::{PomodoroMode, Todo};

    fn new_test_app() -> Noktah {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        Noktah::new_for_test("test".to_string(), hover, &ctx)
    }

    fn due_todo(id: &str, text: &str, due_at: i64) -> Todo {
        let mut t = Todo::new(id, text, 0);
        t.due_at = Some(due_at);
        t
    }

    #[test]
    fn simultaneous_deadlines_queued_and_notified_one_at_a_time() {
        let mut app = new_test_app();
        app.todos = vec![
            due_todo("a", "Alpha", 2_000),
            due_todo("b", "Bravo", 2_000),
        ];

        app.check_reminders(3_000);
        let title = app.tr("tasks.reminder_title");
        assert_eq!(
            app.active_reminder_banner().as_deref(),
            Some(format!("{title}: Alpha (+1)").as_str())
        );
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Alpha (+1)").as_str())
        );
        assert_eq!(app.todos[0].notified_at, Some(3_000));
        assert_eq!(app.todos[1].notified_at, None);
        assert_eq!(app.reminder_queue.iter().map(String::as_str).collect::<Vec<_>>(), vec!["b"]);

        // Calling again while Alpha is still active must not overwrite or notify Bravo.
        app.check_reminders(3_500);
        assert_eq!(app.active_reminder.as_ref().map(|r| r.task_id.as_str()), Some("a"));
        assert_eq!(app.todos[1].notified_at, None);

        // Expire Alpha and verify Bravo promotes cleanly without (+N).
        if let Some(r) = app.active_reminder.as_mut() {
            r.shown_at = Instant::now()
                .checked_sub(Duration::from_secs(5))
                .expect("Instant supports subtracting 5s");
        }
        app.check_reminders(8_000);
        assert_eq!(
            app.active_reminder_banner().as_deref(),
            Some(format!("{title}: Bravo").as_str())
        );
        assert_eq!(app.todos[0].notified_at, Some(3_000));
        assert_eq!(app.todos[1].notified_at, Some(8_000));
        assert!(app.reminder_queue.is_empty());

        // Dismiss Bravo and confirm no duplicate trigger occurs.
        app.dismiss_active_reminder();
        app.check_reminders(9_000);
        assert!(app.active_reminder.is_none());
        assert!(app.effective_banner().is_none());
    }

    #[test]
    fn backlog_after_dnd_delivers_all_without_overwrite() {
        let mut app = new_test_app();
        app.settings.focus_dnd = true;
        app.pomodoro.running = true;
        app.pomodoro.mode = PomodoroMode::Focus;
        app.todos = vec![
            due_todo("a", "Alpha", 1_000),
            due_todo("b", "Bravo", 2_000),
        ];

        // While Focus DND is active: nothing shown, nothing queued, nothing marked notified.
        app.check_reminders(3_000);
        assert!(app.active_reminder.is_none());
        assert!(app.effective_banner().is_none());
        assert!(app.reminder_queue.is_empty());
        assert!(app.todos.iter().all(|t| t.notified_at.is_none()));
        // Must not spin at 16ms while DND holds overdue reminders.
        assert!(app.next_wake(3_000) > Duration::from_millis(16));

        // Disable DND: both tasks deliver sequentially.
        app.pomodoro.running = false;
        let title = app.tr("tasks.reminder_title");
        app.check_reminders(4_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Alpha (+1)").as_str())
        );
        assert_eq!(app.todos[0].notified_at, Some(4_000));
        assert_eq!(app.todos[1].notified_at, None);

        app.dismiss_active_reminder();
        app.check_reminders(5_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Bravo").as_str())
        );
        assert_eq!(app.todos[1].notified_at, Some(5_000));
    }

    #[test]
    fn completed_tasks_ignored_and_skipped_in_queue() {
        let mut app = new_test_app();
        let mut done_before = due_todo("done-before", "AlreadyDone", 1_000);
        done_before.done = true;
        app.todos = vec![
            done_before,
            due_todo("first", "First", 2_000),
            due_todo("queued-done", "DoneWhileQueued", 2_500),
            due_todo("last", "Last", 3_000),
        ];

        let title = app.tr("tasks.reminder_title");
        app.check_reminders(4_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: First (+2)").as_str())
        );
        assert_eq!(app.todos[0].notified_at, None);
        assert_eq!(app.todos[1].notified_at, Some(4_000));
        assert_eq!(app.todos[2].notified_at, None);
        assert_eq!(app.todos[3].notified_at, None);

        // Complete the queued task before First finishes, and complete First itself.
        app.todos[1].done = true;
        app.todos[2].done = true;

        // check_reminders must clear completed active reminder, skip completed queued item, and show Last.
        app.check_reminders(5_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Last").as_str())
        );
        assert_eq!(app.todos[0].notified_at, None);
        assert_eq!(app.todos[2].notified_at, None);
        assert_eq!(app.todos[3].notified_at, Some(5_000));
        assert!(app.reminder_queue.is_empty());
    }

    #[test]
    fn restart_without_duplication_and_no_loss_of_unshown() {
        let mut app = new_test_app();
        app.todos = vec![
            due_todo("a", "Alpha", 2_000),
            due_todo("b", "Bravo", 2_000),
        ];

        app.check_reminders(3_000);
        assert_eq!(app.todos[0].notified_at, Some(3_000));
        assert_eq!(app.todos[1].notified_at, None);

        // Simulate persisting tasks.json and restarting into a fresh Noktah instance.
        let json = serde_json::to_string(&app.todos).expect("serialize todos");
        let mut reloaded = new_test_app();
        reloaded.todos = serde_json::from_str(&json).expect("deserialize todos");
        assert!(reloaded.active_reminder.is_none());
        assert!(reloaded.reminder_queue.is_empty());

        let title = reloaded.tr("tasks.reminder_title");
        reloaded.check_reminders(9_000);
        assert_eq!(
            reloaded.effective_banner().as_deref(),
            Some(format!("{title}: Bravo").as_str())
        );
        assert_eq!(reloaded.todos[0].notified_at, Some(3_000));
        assert_eq!(reloaded.todos[1].notified_at, Some(9_000));

        reloaded.dismiss_active_reminder();
        reloaded.check_reminders(10_000);
        assert!(reloaded.active_reminder.is_none());
        assert!(reloaded.effective_banner().is_none());
    }

    #[test]
    fn non_reminder_banner_does_not_clobber_active_reminder() {
        let mut app = new_test_app();
        app.todos = vec![due_todo("a", "Alpha", 2_000)];

        let title = app.tr("tasks.reminder_title");
        app.check_reminders(3_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Alpha").as_str())
        );

        app.banner = Some(("Settings imported".to_string(), Instant::now()));
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Alpha").as_str())
        );
        assert_eq!(app.compute_pill_target(), 340.0);

        // After dismissing the reminder, the unrelated banner becomes visible again.
        app.dismiss_active_reminder();
        assert_eq!(app.effective_banner().as_deref(), Some("Settings imported"));
    }

    #[test]
    fn next_wake_tracks_active_reminder_and_ready_queue() {
        let mut app = new_test_app();
        app.settings.mini_agent = false;
        app.todos = vec![
            due_todo("a", "Alpha", 2_000),
            due_todo("b", "Bravo", 2_000),
        ];

        app.check_reminders(3_000);
        assert_eq!(app.next_wake(3_000), Duration::from_millis(32));

        // Dismiss Alpha while Bravo remains queued -> prompt 16ms wake to promote.
        app.dismiss_active_reminder();
        assert_eq!(app.next_wake(3_000), Duration::from_millis(16));
    }
}
