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
        let mut changed = false;
        for task in reminders::missed_reminders(&self.todos, now_ms) {
            let pesan = format!("{}: {}", self.tr("tasks.reminder_title"), task.text);
            self.banner = Some((pesan, Instant::now()));
            if let Some(t) = self.todos.iter_mut().find(|t| t.id == task.id) {
                t.notified_at = Some(now_ms);
                changed = true;
                crate::infrastructure::logger::info("reminders", "Task reminder triggered");
            }
        }
        if changed {
            self.save_todos();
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
