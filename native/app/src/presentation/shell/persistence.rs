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

    pub fn save_reminder_history(&mut self) {
        let copy = self.reminder_history.clone();
        self.save_json_async(crate::application::ports::files::REMINDER_HISTORY, &copy);
    }

    pub(crate) fn prune_task_from_reminders(&mut self, task_id: &str) {
        if self
            .active_reminder
            .as_ref()
            .is_some_and(|r| r.task_id == task_id)
        {
            self.active_reminder = None;
        }
        self.reminder_queue.retain(|id| id != task_id);
        self.pending_dnd_summary.retain(|id| id != task_id);
    }

    /// Menunda pengingat untuk satu tugas terbuka sebanyak `minutes` menit dari `now_ms`.
    pub fn snooze_reminder(&mut self, task_id: &str, minutes: i64, now_ms: i64) -> bool {
        if !reminders::snooze_task(&mut self.todos, task_id, minutes, now_ms) {
            return false;
        }
        let (text, due_at) = self
            .todos
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| (t.text.clone(), t.due_at.unwrap_or(now_ms)))
            .unwrap_or_else(|| (String::new(), now_ms));
        self.prune_task_from_reminders(task_id);
        reminders::push_history(
            &mut self.reminder_history,
            reminders::ReminderHistoryEntry {
                task_id: task_id.to_string(),
                text,
                due_at,
                triggered_at: now_ms,
                outcome: reminders::ReminderOutcome::Snoozed,
            },
            reminders::MAX_REMINDER_HISTORY,
        );
        self.save_todos();
        self.save_reminder_history();
        true
    }

    /// Menandai satu tugas sebagai selesai dan mencatat hasilnya ke riwayat pengingat.
    pub fn complete_reminder(&mut self, task_id: &str) -> bool {
        let Some(snapshot) = self
            .todos
            .iter()
            .find(|t| t.id == task_id && !t.done)
            .map(|t| (t.text.clone(), t.due_at))
        else {
            return false;
        };
        if !reminders::complete_task(&mut self.todos, task_id) {
            return false;
        }
        let now_ms = chrono::Local::now().timestamp_millis();
        self.prune_task_from_reminders(task_id);
        reminders::push_history(
            &mut self.reminder_history,
            reminders::ReminderHistoryEntry {
                task_id: task_id.to_string(),
                text: snapshot.0,
                due_at: snapshot.1.unwrap_or(now_ms),
                triggered_at: now_ms,
                outcome: reminders::ReminderOutcome::Done,
            },
            reminders::MAX_REMINDER_HISTORY,
        );
        self.save_todos();
        self.save_reminder_history();
        true
    }

    /// Menghapus riwayat pengingat dan ringkasan DND tanpa menyentuh daftar tugas.
    pub fn clear_reminder_history(&mut self) {
        self.reminder_history.clear();
        self.pending_dnd_summary.clear();
        self.save_reminder_history();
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

    pub fn save_calendar_reminders(&mut self) {
        let copy = self.calendar_reminders.clone();
        self.save_json_async(crate::application::ports::files::CALENDAR_REMINDERS, &copy);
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
            self.dnd_was_active = true;
            return;
        }
        let exited_dnd = self.dnd_was_active;
        self.dnd_was_active = false;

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
        self.pending_dnd_summary
            .retain(|id| self.todos.iter().any(|t| t.id == *id && !t.done));

        let missed = reminders::missed_reminders(&self.todos, now_ms);
        if exited_dnd && missed.len() >= 2 {
            let count = missed.len();
            for task in missed {
                if let Some(t) = self.todos.iter_mut().find(|t| t.id == task.id) {
                    t.notified_at = Some(now_ms);
                }
                if !self.pending_dnd_summary.iter().any(|id| id == &task.id) {
                    self.pending_dnd_summary.push(task.id.clone());
                }
                reminders::push_history(
                    &mut self.reminder_history,
                    reminders::ReminderHistoryEntry {
                        task_id: task.id,
                        text: task.text,
                        due_at: task.due_at.unwrap_or(now_ms),
                        triggered_at: now_ms,
                        outcome: reminders::ReminderOutcome::MissedDnd,
                    },
                    reminders::MAX_REMINDER_HISTORY,
                );
            }
            self.active_reminder = None;
            self.reminder_queue.clear();
            self.banner = Some((
                format!("{count} {}", self.tr("tasks.dnd_summary")),
                Instant::now(),
            ));
            self.save_todos();
            self.save_reminder_history();
            crate::infrastructure::logger::info("reminders", "Post-DND reminder summary shown");
            return;
        }

        let active_id = self.active_reminder.as_ref().map(|r| r.task_id.as_str());
        for task in missed {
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
                    let due_at = t.due_at.unwrap_or(now_ms);
                    self.active_reminder = Some(crate::app::ActiveReminder {
                        task_id: next_id.clone(),
                        text: text.clone(),
                        shown_at: Instant::now(),
                    });
                    reminders::push_history(
                        &mut self.reminder_history,
                        reminders::ReminderHistoryEntry {
                            task_id: next_id,
                            text,
                            due_at,
                            triggered_at: now_ms,
                            outcome: reminders::ReminderOutcome::Triggered,
                        },
                        reminders::MAX_REMINDER_HISTORY,
                    );
                    self.save_todos();
                    self.save_reminder_history();
                    crate::infrastructure::logger::info("reminders", "Task reminder triggered");
                    break;
                }
            }
        }
    }

    pub fn check_calendar_reminders(&mut self, now_sec: i64) {
        if !self.settings.calendar_enabled
            || self.settings.calendar_reminder_minutes == 0
            || self.is_focus_dnd_active()
        {
            return;
        }

        if self
            .active_calendar_reminder
            .as_ref()
            .is_some_and(|(_, _, shown_at)| shown_at.elapsed().as_secs_f32() >= 4.0)
        {
            self.active_calendar_reminder = None;
        }

        self.calendar_reminder_queue.retain(|(key, _)| {
            !self.calendar_reminders.notified.contains_key(key)
                && self
                    .calendar_events
                    .iter()
                    .any(|ev| ev.occurrence_key() == *key && now_sec < ev.end_or_default())
        });

        let active_key = self
            .active_calendar_reminder
            .as_ref()
            .map(|(k, _, _)| k.as_str());
        for ev in noktah_core::due_calendar_reminders(
            &self.calendar_events,
            &self.calendar_reminders,
            now_sec,
            self.settings.calendar_reminder_minutes,
        ) {
            let key = ev.occurrence_key();
            if active_key != Some(key.as_str())
                && !self.calendar_reminder_queue.iter().any(|(k, _)| k == &key)
            {
                let title = if ev.summary.is_empty() {
                    self.tr("calendar.untitled")
                } else {
                    ev.summary.as_str()
                };
                let label = format!("{} ({})", title, ev.relative_time_label(now_sec, self.lang));
                self.calendar_reminder_queue.push_back((key, label));
            }
        }

        let task_reminder_showing = self
            .active_reminder
            .as_ref()
            .is_some_and(|r| r.shown_at.elapsed().as_secs_f32() < 4.0);
        if !task_reminder_showing && self.active_calendar_reminder.is_none() {
            while let Some((key, label)) = self.calendar_reminder_queue.pop_front() {
                if self.calendar_reminders.notified.contains_key(&key) {
                    continue;
                }
                self.calendar_reminders.notified.insert(key.clone(), now_sec);
                self.calendar_reminders.prune(now_sec, 7 * 86_400);
                self.active_calendar_reminder = Some((key, label, Instant::now()));
                self.save_calendar_reminders();
                break;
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

        // Disable DND with >= 2 overdue tasks: show summary banner instead of individual spam.
        app.pomodoro.running = false;
        let summary_label = app.tr("tasks.dnd_summary");
        app.check_reminders(4_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("2 {summary_label}").as_str())
        );
        assert!(app.active_reminder.is_none());
        assert!(app.reminder_queue.is_empty());
        assert_eq!(app.pending_dnd_summary, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(app.todos[0].notified_at, Some(4_000));
        assert_eq!(app.todos[1].notified_at, Some(4_000));
        assert_eq!(app.reminder_history.len(), 2);
        assert!(app
            .reminder_history
            .iter()
            .all(|e| e.outcome == reminders::ReminderOutcome::MissedDnd));
        // Must not spin at 16ms while pending_dnd_summary is populated.
        assert!(app.next_wake(4_000) > Duration::from_millis(16));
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

    #[test]
    fn snooze_5_10_30m_isolation_restart_dnd_and_cancellation() {
        let mut app = new_test_app();
        app.todos = vec![
            due_todo("a", "Alpha", 1_000),
            due_todo("b", "Bravo", 1_000),
            due_todo("c", "Charlie", 1_000),
        ];

        // Trigger Alpha and snooze 5m; Bravo & Charlie remain untouched.
        app.check_reminders(2_000);
        assert!(app.snooze_reminder("a", 5, 2_000));
        assert_eq!(app.todos[0].due_at, Some(2_000 + 5 * 60_000));
        assert_eq!(app.todos[0].notified_at, None);
        assert_eq!(app.todos[1].due_at, Some(1_000));
        assert_eq!(app.todos[2].due_at, Some(1_000));

        // Snooze Bravo 10m and Charlie 30m independently.
        assert!(app.snooze_reminder("b", 10, 2_000));
        assert_eq!(app.todos[1].due_at, Some(2_000 + 10 * 60_000));
        assert!(app.snooze_reminder("c", 30, 2_000));
        assert_eq!(app.todos[2].due_at, Some(2_000 + 30 * 60_000));

        // Simulate restart with persisted todos and history.
        let todos_json = serde_json::to_string(&app.todos).expect("serialize todos");
        let hist_json = serde_json::to_string(&app.reminder_history).expect("serialize history");
        let mut reloaded = new_test_app();
        reloaded.todos = serde_json::from_str(&todos_json).expect("deserialize todos");
        reloaded.reminder_history = serde_json::from_str(&hist_json).expect("deserialize history");
        assert!(reloaded
            .reminder_history
            .iter()
            .any(|e| e.task_id == "a" && e.outcome == reminders::ReminderOutcome::Snoozed));

        // Before 5m mark nothing fires.
        reloaded.check_reminders(2_000 + 4 * 60_000);
        assert!(reloaded.active_reminder.is_none());

        // Enter DND when 5m snooze expires: must hold Alpha without notifying.
        reloaded.settings.focus_dnd = true;
        reloaded.pomodoro.running = true;
        reloaded.pomodoro.mode = PomodoroMode::Focus;
        reloaded.check_reminders(2_000 + 6 * 60_000);
        assert!(reloaded.active_reminder.is_none());
        assert_eq!(reloaded.todos[0].notified_at, None);

        // Complete Alpha while still in DND -> cancelled cleanly after DND ends.
        assert!(reloaded.complete_reminder("a"));
        assert!(reloaded.todos[0].done);
        assert!(!reloaded.snooze_reminder("a", 5, 2_000 + 7 * 60_000));

        // Exit DND at 7m: Bravo (10m) and Charlie (30m) are not due yet.
        reloaded.pomodoro.running = false;
        reloaded.check_reminders(2_000 + 7 * 60_000);
        assert!(reloaded.active_reminder.is_none());
        assert!(reloaded.pending_dnd_summary.is_empty());

        // At 10m only Bravo triggers; Charlie stays quiet until 30m.
        let title = reloaded.tr("tasks.reminder_title");
        reloaded.check_reminders(2_000 + 10 * 60_000);
        assert_eq!(
            reloaded.effective_banner().as_deref(),
            Some(format!("{title}: Bravo").as_str())
        );
        assert_eq!(reloaded.todos[2].notified_at, None);
    }

    #[test]
    fn post_dnd_single_reminder_delivers_normally() {
        let mut app = new_test_app();
        app.settings.focus_dnd = true;
        app.pomodoro.running = true;
        app.pomodoro.mode = PomodoroMode::Focus;
        app.todos = vec![due_todo("solo", "Solo", 1_000)];

        app.check_reminders(2_000);
        assert!(app.active_reminder.is_none());
        assert!(app.pending_dnd_summary.is_empty());

        app.pomodoro.running = false;
        let title = app.tr("tasks.reminder_title");
        app.check_reminders(3_000);
        assert_eq!(
            app.effective_banner().as_deref(),
            Some(format!("{title}: Solo").as_str())
        );
        assert!(app.pending_dnd_summary.is_empty());
        assert_eq!(app.todos[0].notified_at, Some(3_000));
    }

    #[test]
    fn clear_reminder_history_keeps_todos() {
        let mut app = new_test_app();
        app.todos = vec![
            due_todo("a", "Alpha", 1_000),
            due_todo("b", "Bravo", 2_000),
        ];
        app.pending_dnd_summary = vec!["a".into(), "b".into()];
        reminders::push_history(
            &mut app.reminder_history,
            reminders::ReminderHistoryEntry {
                task_id: "a".into(),
                text: "Alpha".into(),
                due_at: 1_000,
                triggered_at: 2_000,
                outcome: reminders::ReminderOutcome::MissedDnd,
            },
            reminders::MAX_REMINDER_HISTORY,
        );

        app.clear_reminder_history();
        assert!(app.reminder_history.is_empty());
        assert!(app.pending_dnd_summary.is_empty());
        assert_eq!(app.todos.len(), 2);
        assert!(app.todos.iter().all(|t| !t.done));
    }

    #[test]
    fn close_panel_is_non_destructive_for_tasks() {
        let mut app = new_test_app();
        app.todos = vec![due_todo("a", "Alpha", 1_000)];
        app.selected_task_id = Some("a".into());
        app.open.target = 1.0;
        app.open.pos = 1.0;
        app.open_h.target = 1.0;
        app.open_h.pos = 1.0;
        app.hovered = true;

        app.close_panel();
        assert!(!app.hovered);
        assert_eq!(app.open.target, 0.0);
        assert_eq!(app.open_h.target, 0.0);
        assert_eq!(app.todos.len(), 1);
        assert!(!app.todos[0].done);
        assert_eq!(app.selected_task_id.as_deref(), Some("a"));
    }

    #[test]
    fn next_wake_idle_friendly_with_pending_dnd_summary() {
        let mut app = new_test_app();
        app.settings.mini_agent = false;
        app.todos = vec![due_todo("a", "Alpha", 1_000)];
        app.pending_dnd_summary = vec!["a".into()];
        app.reminder_queue.push_back("a".into());

        // Even if queue or overdue task references a summarized item, do not spin at 16ms.
        assert!(app.next_wake(5_000) > Duration::from_millis(16));
    }
}

#[cfg(test)]
mod calendar_reminder_tests {
    use super::*;
    use crate::infrastructure::platform::Hover;
    use eframe::egui;
    use noktah_core::model::PomodoroMode;
    use noktah_core::CalendarEvent;

    fn new_test_app() -> Noktah {
        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        app.settings.calendar_enabled = true;
        app.settings.calendar_reminder_minutes = 5;
        app
    }

    fn make_event(uid: &str, summary: &str, start_sec: i64, end_sec: i64) -> CalendarEvent {
        CalendarEvent {
            uid: uid.into(),
            summary: summary.into(),
            description: None,
            location: None,
            start_timestamp: start_sec,
            end_timestamp: Some(end_sec),
            all_day: false,
            recurrence_unsupported: false,
            recurrence_id: None,
            meeting_url: None,
        }
    }

    #[test]
    fn closely_spaced_meetings_queued_sequentially_without_overwrite() {
        let mut app = new_test_app();
        let now = 10_000;
        let ev1 = make_event("m1", "Standup", now + 180, now + 1_800);
        let ev2 = make_event("m2", "Design Review", now + 240, now + 2_400);
        app.calendar_events = vec![ev1.clone(), ev2.clone()];

        app.check_calendar_reminders(now);
        let title = app.tr("calendar.reminder_title");
        let banner1 = app.effective_banner().expect("first meeting banner");
        assert!(banner1.starts_with(&format!("{title}: Standup")));
        assert!(banner1.ends_with("(+1)"));
        assert!(app.calendar_reminders.notified.contains_key(&ev1.occurrence_key()));
        assert!(!app.calendar_reminders.notified.contains_key(&ev2.occurrence_key()));
        assert_eq!(app.calendar_reminder_queue.len(), 1);

        // Calling again while first is active must not overwrite or mark second notified.
        app.check_calendar_reminders(now + 1);
        assert_eq!(
            app.active_calendar_reminder.as_ref().map(|(k, _, _)| k.as_str()),
            Some(ev1.occurrence_key().as_str())
        );
        assert!(!app.calendar_reminders.notified.contains_key(&ev2.occurrence_key()));

        // Expire first and confirm second promotes cleanly without (+N).
        if let Some((_, _, shown_at)) = app.active_calendar_reminder.as_mut() {
            *shown_at = Instant::now()
                .checked_sub(Duration::from_secs(5))
                .expect("Instant supports subtracting 5s");
        }
        app.check_calendar_reminders(now + 5);
        let banner2 = app.effective_banner().expect("second meeting banner");
        assert!(banner2.starts_with(&format!("{title}: Design Review")));
        assert!(!banner2.contains("(+"));
        assert!(app.calendar_reminders.notified.contains_key(&ev2.occurrence_key()));
        assert!(app.calendar_reminder_queue.is_empty());

        app.dismiss_active_calendar_reminder();
        app.check_calendar_reminders(now + 6);
        assert!(app.active_calendar_reminder.is_none());
        assert!(app.effective_banner().is_none());
    }

    #[test]
    fn dnd_holds_calendar_reminders_and_skips_ended_events() {
        let mut app = new_test_app();
        app.settings.focus_dnd = true;
        app.pomodoro.running = true;
        app.pomodoro.mode = PomodoroMode::Focus;

        let now = 20_000;
        let ended_during_dnd = make_event("short", "Quick Sync", now + 60, now + 300);
        let still_active = make_event("long", "Deep Dive", now + 120, now + 3_600);
        app.calendar_events = vec![ended_during_dnd.clone(), still_active.clone()];

        // During DND: nothing shown, nothing queued, nothing marked notified.
        app.check_calendar_reminders(now);
        assert!(app.active_calendar_reminder.is_none());
        assert!(app.calendar_reminder_queue.is_empty());
        assert!(app.calendar_reminders.notified.is_empty());

        // End DND after short meeting ended but while long meeting is still ongoing.
        app.pomodoro.running = false;
        app.check_calendar_reminders(now + 600);
        assert!(!app
            .calendar_reminders
            .notified
            .contains_key(&ended_during_dnd.occurrence_key()));
        assert!(app
            .calendar_reminders
            .notified
            .contains_key(&still_active.occurrence_key()));
        let banner = app.effective_banner().expect("ongoing event banner");
        assert!(banner.contains("Deep Dive"));
        assert!(!banner.contains("Quick Sync"));
    }

    #[test]
    fn calendar_reminders_restart_round_trip_reschedule_and_cancel() {
        let mut app = new_test_app();
        let now = 30_000;
        let ev = make_event("recurring-1", "Sync", now + 180, now + 1_800);
        app.calendar_events = vec![ev.clone()];

        app.check_calendar_reminders(now);
        assert!(app.calendar_reminders.notified.contains_key(&ev.occurrence_key()));

        // Persist and reload calendar_reminders.json into a fresh instance.
        let json = serde_json::to_string(&app.calendar_reminders).expect("serialize");
        let mut reloaded = new_test_app();
        reloaded.calendar_reminders = serde_json::from_str(&json).expect("deserialize");
        reloaded.calendar_events = vec![ev.clone()];

        // Same occurrence must not re-fire.
        reloaded.check_calendar_reminders(now + 30);
        assert!(reloaded.active_calendar_reminder.is_none());

        // Rescheduled occurrence (new start_timestamp) MUST fire.
        let rescheduled = make_event("recurring-1", "Sync", now + 240, now + 2_000);
        reloaded.calendar_events = vec![rescheduled.clone()];
        reloaded.check_calendar_reminders(now + 35);
        assert_eq!(
            reloaded.active_calendar_reminder.as_ref().map(|(k, _, _)| k.as_str()),
            Some(rescheduled.occurrence_key().as_str())
        );

        // Cancelled event removed from calendar_events must not fire.
        reloaded.dismiss_active_calendar_reminder();
        let cancelled = make_event("cancelled-1", "Cancelled", now + 200, now + 1_000);
        reloaded.calendar_reminder_queue.push_back((
            cancelled.occurrence_key(),
            "Cancelled (in 3 min)".into(),
        ));
        reloaded.calendar_events.clear();
        reloaded.check_calendar_reminders(now + 40);
        assert!(reloaded.active_calendar_reminder.is_none());
        assert!(reloaded.calendar_reminder_queue.is_empty());
    }

    #[test]
    fn zero_lead_minutes_disables_calendar_reminders() {
        let mut app = new_test_app();
        app.settings.calendar_reminder_minutes = 0;
        let now = 40_000;
        app.calendar_events = vec![make_event("m1", "Standup", now + 60, now + 1_800)];

        app.check_calendar_reminders(now);
        assert!(app.active_calendar_reminder.is_none());
        assert!(app.calendar_reminder_queue.is_empty());
        assert!(app.calendar_reminders.notified.is_empty());
    }
}
