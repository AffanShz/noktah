//! Worker latar belakang untuk I/O disk, Registry `HKCU\Environment\Path`,
//! DPAPI, clipboard Win32, dan pembacaan log diagnostik agar UI thread bebas blocking.
//!
//! Writer disk (`noktah-bg-io`) berjalan terpisah dari jalur lambat OS/metadata
//! (`noktah-bg-os` + `noktah-path-op`) agar `SaveJson` dan `PrepareShutdown`
//! tidak pernah tersumbat oleh `SendMessageTimeoutW` atau metadata file lambat.

use crate::infrastructure::{logger, os, secret, store, updater::UpdateError};
use crate::presentation::widgets::ShelfFile;
use eframe::egui;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static BG_IO_TX: Mutex<Option<Sender<BgIoCmd>>> = Mutex::new(None);

const GATE_PENDING: u8 = 0;
const GATE_COMMITTED: u8 = 1;
const GATE_CANCELLED: u8 = 2;

/// Gerbang 3-state atomik untuk menegakkan eksklusivitas timbal-balik antara
/// komit shutdown/restart di worker dan pembatalan akibat timeout UI.
#[derive(Debug, Default)]
pub struct ShutdownGate {
    state: AtomicU8,
}

impl ShutdownGate {
    pub fn new() -> Self {
        Self {
            state: AtomicU8::new(GATE_PENDING),
        }
    }

    pub fn try_commit(&self) -> bool {
        self.state
            .compare_exchange(
                GATE_PENDING,
                GATE_COMMITTED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    pub fn try_cancel(&self) -> bool {
        self.state
            .compare_exchange(
                GATE_PENDING,
                GATE_CANCELLED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.load(Ordering::Acquire) == GATE_CANCELLED
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskQuickAction {
    Translate,
    Summarize,
    Explain,
}

/// Snapshot tujuan AI ketika pengguna mengklik aksi cepat Ask, agar hasil
/// pembacaan clipboard tidak dikirim ke provider/model/chat yang sudah berubah.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskTargetSnapshot {
    pub provider: noktah_core::Provider,
    pub base_url: String,
    pub model: String,
    pub epoch: u64,
}

pub enum BgIoCmd {
    CheckHookPath,
    SetHookPath(bool),
    SaveJson {
        name: &'static str,
        raw: String,
    },
    SaveSecret(String),
    WipeData,
    ImportSettings {
        path: PathBuf,
        epoch: u64,
    },
    ImportThemePreset {
        epoch: u64,
    },
    ReadClipboardForAsk {
        action: AskQuickAction,
        expected_seq: u32,
        target: AskTargetSnapshot,
    },
    ReadFileDropMeta(Vec<PathBuf>),
    OpenDataDir,
    ReadDiagLogs {
        max_lines: usize,
        copy_to_clipboard: bool,
    },
    ClearDiagLogs,
    PrepareShutdown {
        attempt_id: u64,
        staged_update: Option<(PathBuf, Option<PathBuf>)>,
        gate: Arc<ShutdownGate>,
    },
    Flush(Sender<()>),
    #[cfg(test)]
    TestBarrier(std::sync::Arc<std::sync::Barrier>),
}

pub enum BgIoEvent {
    HookPathStatus(bool),
    HookPathUpdated {
        enabled: bool,
        result: Result<(), String>,
        current: bool,
    },
    SettingsImported {
        epoch: u64,
        result: Result<noktah_core::Settings, String>,
    },
    ThemePresetImported {
        epoch: u64,
        preset: Option<noktah_core::ThemePreset>,
    },
    AskClipboardText {
        action: AskQuickAction,
        text: Option<String>,
        stale: bool,
        target: AskTargetSnapshot,
    },
    DroppedFilesMeta(Vec<ShelfFile>),
    DiagLogsLoaded {
        text: String,
        copy_to_clipboard: bool,
    },
    DiagLogsCleared,
    ShutdownReady {
        attempt_id: u64,
        staged_restart: bool,
        result: Result<(), UpdateError>,
    },
}

pub struct BgIoHandle {
    pub tx: Sender<BgIoCmd>,
    pub rx: Receiver<BgIoEvent>,
}

impl BgIoHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (tx, _) = channel();
        let (_, rx) = channel();
        Self { tx, rx }
    }
}

pub fn spawn(ctx: egui::Context) -> BgIoHandle {
    spawn_with_data_dir(ctx, None)
}

#[derive(Default)]
struct WriterRetryState {
    failed_jsons: BTreeMap<&'static str, (String, String)>,
    failed_secret: Option<(String, String)>,
}

fn persist_json(
    data_dir_override: Option<&Path>,
    name: &'static str,
    raw: &str,
) -> Result<(), String> {
    if let Some(dir) = data_dir_override {
        store::save_raw_in(dir, name, raw)
    } else if !cfg!(test) {
        store::save_raw(name, raw)
    } else {
        Ok(())
    }
}

fn persist_secret(data_dir_override: Option<&Path>, val: &str) -> Result<(), String> {
    if let Some(dir) = data_dir_override {
        secret::save_in(dir, val)
    } else if !cfg!(test) {
        secret::save(val)
    } else {
        Ok(())
    }
}

impl WriterRetryState {
    fn record_json_attempt(
        &mut self,
        data_dir_override: Option<&Path>,
        name: &'static str,
        raw: String,
    ) {
        match persist_json(data_dir_override, name, &raw) {
            Ok(()) => {
                self.failed_jsons.remove(name);
            }
            Err(err) => {
                logger::error("bg_io", &format!("Failed writing {name}: {err}"));
                self.failed_jsons.insert(name, (raw, err));
            }
        }
    }

    fn record_secret_attempt(&mut self, data_dir_override: Option<&Path>, val: String) {
        match persist_secret(data_dir_override, &val) {
            Ok(()) => {
                self.failed_secret = None;
            }
            Err(err) => {
                logger::error("bg_io", &format!("Failed writing secret: {err}"));
                self.failed_secret = Some((val, err));
            }
        }
    }

    fn clear(&mut self) {
        self.failed_jsons.clear();
        self.failed_secret = None;
    }

    fn retry_failed(&mut self, data_dir_override: Option<&Path>) -> Option<String> {
        let keys: Vec<&'static str> = self.failed_jsons.keys().copied().collect();
        for name in keys {
            if let Some((raw, _)) = self.failed_jsons.get(name).cloned() {
                self.record_json_attempt(data_dir_override, name, raw);
            }
        }
        if let Some((val, _)) = self.failed_secret.clone() {
            self.record_secret_attempt(data_dir_override, val);
        }
        self.failed_jsons
            .values()
            .next()
            .map(|(_, err)| err.clone())
            .or_else(|| self.failed_secret.as_ref().map(|(_, err)| err.clone()))
    }
}

/// Menyalakan worker persistence (`noktah-bg-io`) dan worker OS (`noktah-bg-os`).
/// Parameter `data_dir_override` dipakai oleh test agar penulisan disk nyata terisolasi.
pub(crate) fn spawn_with_data_dir(
    ctx: egui::Context,
    data_dir_override: Option<PathBuf>,
) -> BgIoHandle {
    let (tx_cmd, rx_cmd) = channel::<BgIoCmd>();
    let (tx_ev, rx_ev) = channel::<BgIoEvent>();
    let (tx_os, rx_os) = channel::<BgIoCmd>();

    if data_dir_override.is_none() {
        if let Ok(mut slot) = BG_IO_TX.lock() {
            *slot = Some(tx_cmd.clone());
        }
    }

    let tx_ev_os = tx_ev.clone();
    let ctx_os = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("noktah-bg-os".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut unused_retry = WriterRetryState::default();
            while let Ok(cmd) = rx_os.recv() {
                if let BgIoCmd::SetHookPath(enabled) = cmd {
                    let tx_ev_path = tx_ev_os.clone();
                    let ctx_path = ctx_os.clone();
                    let _ = std::thread::Builder::new()
                        .name("noktah-path-op".into())
                        .stack_size(512 * 1024)
                        .spawn(move || {
                            let mut path_retry = WriterRetryState::default();
                            if let Some(ev) = process_cmd_with_dir(
                                BgIoCmd::SetHookPath(enabled),
                                None,
                                &mut path_retry,
                            ) {
                                let _ = tx_ev_path.send(ev);
                                ctx_path.request_repaint();
                            }
                        });
                    continue;
                }
                if let Some(ev) = process_cmd_with_dir(cmd, None, &mut unused_retry) {
                    let _ = tx_ev_os.send(ev);
                    ctx_os.request_repaint();
                }
            }
        });

    let _ = std::thread::Builder::new()
        .name("noktah-bg-io".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut retry_state = WriterRetryState::default();
            while let Ok(cmd) = rx_cmd.recv() {
                if matches!(
                    cmd,
                    BgIoCmd::CheckHookPath
                        | BgIoCmd::SetHookPath(_)
                        | BgIoCmd::ImportSettings { .. }
                        | BgIoCmd::ImportThemePreset { .. }
                        | BgIoCmd::ReadClipboardForAsk { .. }
                        | BgIoCmd::ReadFileDropMeta(_)
                        | BgIoCmd::OpenDataDir
                ) {
                    let _ = tx_os.send(cmd);
                    continue;
                }
                if let Some(ev) =
                    process_cmd_with_dir(cmd, data_dir_override.as_deref(), &mut retry_state)
                {
                    let _ = tx_ev.send(ev);
                    ctx.request_repaint();
                }
            }
        });

    BgIoHandle { tx: tx_cmd, rx: rx_ev }
}

/// Menunggu seluruh operasi tulis yang sudah diantrekan ke `noktah-bg-io` selesai
/// diproses sebelum keluar atau restart proses. Mengembalikan `true` jika terkonfirmasi.
pub fn flush_pending(timeout: Duration) -> bool {
    let tx_opt = BG_IO_TX.lock().ok().and_then(|slot| slot.clone());
    match tx_opt {
        Some(tx) => flush_on(&tx, timeout),
        None => true,
    }
}

pub(crate) fn flush_on(tx: &Sender<BgIoCmd>, timeout: Duration) -> bool {
    let (ack_tx, ack_rx) = channel();
    tx.send(BgIoCmd::Flush(ack_tx)).is_ok() && ack_rx.recv_timeout(timeout).is_ok()
}

#[cfg(test)]
pub(crate) fn process_cmd(cmd: BgIoCmd) -> Option<BgIoEvent> {
    let mut retry_state = WriterRetryState::default();
    process_cmd_with_dir(cmd, None, &mut retry_state)
}

fn process_cmd_with_dir(
    cmd: BgIoCmd,
    data_dir_override: Option<&Path>,
    retry_state: &mut WriterRetryState,
) -> Option<BgIoEvent> {
    match cmd {
        BgIoCmd::CheckHookPath => Some(BgIoEvent::HookPathStatus(os::hook_in_user_path())),
        BgIoCmd::SetHookPath(enabled) => {
            let result = os::set_hook_in_user_path(enabled);
            let current = match &result {
                Ok(()) => enabled,
                Err(_) => os::hook_in_user_path(),
            };
            Some(BgIoEvent::HookPathUpdated {
                enabled,
                result,
                current,
            })
        }
        BgIoCmd::SaveJson { name, raw } => {
            retry_state.record_json_attempt(data_dir_override, name, raw);
            None
        }
        BgIoCmd::SaveSecret(val) => {
            retry_state.record_secret_attempt(data_dir_override, val);
            None
        }
        BgIoCmd::WipeData => {
            if !cfg!(test) {
                store::wipe();
            }
            retry_state.clear();
            None
        }
        BgIoCmd::ImportSettings { path, epoch } => {
            let result = store::load_strict::<noktah_core::Settings>(&path)
                .map_err(|err| format!("Failed to import settings from '{}': {}", path.display(), err));
            Some(BgIoEvent::SettingsImported { epoch, result })
        }
        BgIoCmd::ImportThemePreset { epoch } => {
            let preset = os::read_clipboard_text()
                .and_then(|text| noktah_core::ThemePreset::from_json_str(&text).ok())
                .or_else(|| {
                    let path = store::data_dir().join("theme-preset.json");
                    std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|text| noktah_core::ThemePreset::from_json_str(&text).ok())
                });
            Some(BgIoEvent::ThemePresetImported { epoch, preset })
        }
        BgIoCmd::ReadClipboardForAsk {
            action,
            expected_seq,
            target,
        } => match os::read_clipboard_text_if_seq(expected_seq) {
            os::ClipboardRead::Stale => Some(BgIoEvent::AskClipboardText {
                action,
                text: None,
                stale: true,
                target,
            }),
            os::ClipboardRead::Fresh(text) => Some(BgIoEvent::AskClipboardText {
                action,
                text,
                stale: false,
                target,
            }),
        },
        BgIoCmd::ReadFileDropMeta(paths) => {
            let files = paths
                .into_iter()
                .map(|path| {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "File".into());
                    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    ShelfFile {
                        name,
                        path,
                        size_bytes,
                    }
                })
                .collect();
            Some(BgIoEvent::DroppedFilesMeta(files))
        }
        BgIoCmd::OpenDataDir => {
            let dir = store::data_dir();
            let _ = std::fs::create_dir_all(&dir);
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            None
        }
        BgIoCmd::ReadDiagLogs {
            max_lines,
            copy_to_clipboard,
        } => {
            let text = logger::tail_lines(max_lines);
            Some(BgIoEvent::DiagLogsLoaded {
                text,
                copy_to_clipboard,
            })
        }
        BgIoCmd::ClearDiagLogs => {
            logger::clear();
            Some(BgIoEvent::DiagLogsCleared)
        }
        BgIoCmd::PrepareShutdown {
            attempt_id,
            staged_update,
            gate,
        } => {
            let staged_restart = staged_update.is_some();
            let retry_err = retry_state.retry_failed(data_dir_override);
            if gate.is_cancelled() {
                return None;
            }
            if let Some(err) = retry_err {
                return Some(BgIoEvent::ShutdownReady {
                    attempt_id,
                    staged_restart,
                    result: Err(UpdateError::InstallError(err)),
                });
            }
            if let Some((exe, hook)) = staged_update {
                match crate::infrastructure::updater::apply_staged_and_restart_with_gate(
                    &exe,
                    hook.as_deref(),
                    &gate,
                ) {
                    Ok(crate::infrastructure::updater::StagedRestartOutcome::Started) => {
                        Some(BgIoEvent::ShutdownReady {
                            attempt_id,
                            staged_restart: true,
                            result: Ok(()),
                        })
                    }
                    Ok(crate::infrastructure::updater::StagedRestartOutcome::Cancelled) => None,
                    Err(err) => {
                        if gate.is_cancelled() {
                            None
                        } else {
                            Some(BgIoEvent::ShutdownReady {
                                attempt_id,
                                staged_restart: true,
                                result: Err(err),
                            })
                        }
                    }
                }
            } else {
                if !logger::flush_pending(Duration::from_millis(1500)) {
                    if gate.is_cancelled() {
                        return None;
                    }
                    return Some(BgIoEvent::ShutdownReady {
                        attempt_id,
                        staged_restart: false,
                        result: Err(UpdateError::InstallError(
                            "Timed out flushing diagnostic log before exit".into(),
                        )),
                    });
                }
                if !gate.try_commit() {
                    return None;
                }
                Some(BgIoEvent::ShutdownReady {
                    attempt_id,
                    staged_restart: false,
                    result: Ok(()),
                })
            }
        }
        BgIoCmd::Flush(ack) => {
            let _ = ack.send(());
            None
        }
        #[cfg(test)]
        BgIoCmd::TestBarrier(barrier) => {
            barrier.wait();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    fn test_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "noktah_bgio_test_{label}_{}_{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn flush_cmd_mengkonfirmasi_semua_item_antrean_sebelumnya() {
        let ctx = egui::Context::default();
        let handle = spawn(ctx);
        let _ = handle.tx.send(BgIoCmd::SaveJson {
            name: "tasks.json",
            raw: "[]".into(),
        });
        let (ack_tx, ack_rx) = channel();
        handle.tx.send(BgIoCmd::Flush(ack_tx)).unwrap();
        ack_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("BgIoCmd::Flush harus mengonfirmasi antrean FIFO");
        assert!(flush_on(&handle.tx, Duration::from_secs(2)));
    }

    #[test]
    fn read_clipboard_for_ask_menolak_sequence_basi() {
        let cur_seq = os::clipboard_sequence_number();
        let stale_seq = cur_seq.wrapping_add(1);
        let target = AskTargetSnapshot {
            provider: noktah_core::Provider::Openai,
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini".into(),
            epoch: 3,
        };
        let ev = process_cmd(BgIoCmd::ReadClipboardForAsk {
            action: AskQuickAction::Summarize,
            expected_seq: stale_seq,
            target: target.clone(),
        })
        .expect("harus mengembalikan event");
        match ev {
            BgIoEvent::AskClipboardText {
                action,
                text,
                stale,
                target: got_target,
            } => {
                assert_eq!(action, AskQuickAction::Summarize);
                assert!(stale, "sequence clipboard berbeda harus ditandai stale");
                assert!(text.is_none());
                assert_eq!(got_target, target);
            }
            _ => panic!("event tidak sesuai"),
        }
    }

    #[test]
    fn prepare_shutdown_menunggu_writer_tertahan_dan_memastikan_file_tersimpan() {
        let dir = test_temp_dir("shutdown_ok");
        std::fs::create_dir_all(&dir).unwrap();

        let ctx = egui::Context::default();
        let handle = spawn_with_data_dir(ctx, Some(dir.clone()));

        let barrier = Arc::new(Barrier::new(2));
        let gate = Arc::new(ShutdownGate::new());
        handle
            .tx
            .send(BgIoCmd::TestBarrier(Arc::clone(&barrier)))
            .unwrap();
        handle
            .tx
            .send(BgIoCmd::SaveJson {
                name: "settings.json",
                raw: r#"{"persisted":true}"#.into(),
            })
            .unwrap();
        handle
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 1,
                staged_update: None,
                gate: Arc::clone(&gate),
            })
            .unwrap();

        // Saat worker tertahan di barrier, ShutdownReady & berkas belum boleh muncul
        assert!(
            handle.rx.try_recv().is_err(),
            "ShutdownReady tidak boleh terbit sebelum writer selesai"
        );
        assert!(!dir.join("settings.json").exists());

        // Lepas barrier dan pastikan konfirmasi hanya tiba sesudah berkas tertulis ke disk
        barrier.wait();
        let ev = handle
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("ShutdownReady harus terbit setelah writer selesai");
        match ev {
            BgIoEvent::ShutdownReady {
                attempt_id,
                staged_restart,
                result,
            } => {
                assert_eq!(attempt_id, 1);
                assert!(!staged_restart);
                assert!(result.is_ok(), "penulisan valid harus mengembalikan Ok");
                assert!(!gate.try_cancel(), "gate yang sudah komit tak dapat dibatalkan");
            }
            _ => panic!("event tidak sesuai"),
        }
        let written = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert_eq!(written, r#"{"persisted":true}"#);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_shutdown_mempertahankan_retry_json_dan_secret_gagal_hingga_sukses() {
        // 1. SaveJson gagal saat path adalah file biasa; percobaan 1 & 2 gagal,
        //    lalu setelah direktori pulih percobaan 3 menulis payload tertunda & sukses.
        let path_target = test_temp_dir("write_fail_retry");
        std::fs::write(&path_target, b"blocking file").unwrap();

        let ctx = egui::Context::default();
        let handle = spawn_with_data_dir(ctx.clone(), Some(path_target.clone()));
        handle
            .tx
            .send(BgIoCmd::SaveJson {
                name: "settings.json",
                raw: r#"{"recovered":true}"#.into(),
            })
            .unwrap();
        for attempt_id in [1u64, 2u64] {
            handle
                .tx
                .send(BgIoCmd::PrepareShutdown {
                    attempt_id,
                    staged_update: None,
                    gate: Arc::new(ShutdownGate::new()),
                })
                .unwrap();
            match handle
                .rx
                .recv_timeout(Duration::from_secs(2))
                .expect("ShutdownReady error harus dikirim")
            {
                BgIoEvent::ShutdownReady {
                    attempt_id: got_id,
                    staged_restart,
                    result,
                } => {
                    assert_eq!(got_id, attempt_id);
                    assert!(!staged_restart);
                    assert!(
                        matches!(result, Err(UpdateError::InstallError(_))),
                        "percobaan #{attempt_id} tetap wajib gagal sebelum file berhasil ditulis"
                    );
                }
                _ => panic!("event tidak sesuai"),
            }
        }

        // Pulihkan direktori lalu ulangi shutdown biasa tanpa mengirim ulang SaveJson
        std::fs::remove_file(&path_target).unwrap();
        std::fs::create_dir_all(&path_target).unwrap();
        handle
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 3,
                staged_update: None,
                gate: Arc::new(ShutdownGate::new()),
            })
            .unwrap();
        match handle
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("retry ketiga harus sukses")
        {
            BgIoEvent::ShutdownReady {
                attempt_id,
                staged_restart,
                result,
            } => {
                assert_eq!(attempt_id, 3);
                assert!(!staged_restart);
                assert!(result.is_ok());
            }
            _ => panic!("event tidak sesuai"),
        }
        assert_eq!(
            std::fs::read_to_string(path_target.join("settings.json")).unwrap(),
            r#"{"recovered":true}"#
        );
        let _ = std::fs::remove_dir_all(&path_target);

        // 2. SaveSecret gagal saat path adalah file biasa -> dipertahankan & retry sampai berhasil
        let secret_dir = test_temp_dir("secret_retry");
        std::fs::write(&secret_dir, b"blocking file").unwrap();
        let handle_sec = spawn_with_data_dir(ctx.clone(), Some(secret_dir.clone()));
        handle_sec
            .tx
            .send(BgIoCmd::SaveSecret("rahasia-uji-token".into()))
            .unwrap();
        handle_sec
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 1,
                staged_update: None,
                gate: Arc::new(ShutdownGate::new()),
            })
            .unwrap();
        match handle_sec
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("SaveSecret gagal harus melarang exit sukses")
        {
            BgIoEvent::ShutdownReady { result, .. } => {
                assert!(matches!(result, Err(UpdateError::InstallError(_))));
            }
            _ => panic!("event tidak sesuai"),
        }

        std::fs::remove_file(&secret_dir).unwrap();
        std::fs::create_dir_all(&secret_dir).unwrap();
        handle_sec
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 2,
                staged_update: None,
                gate: Arc::new(ShutdownGate::new()),
            })
            .unwrap();
        match handle_sec
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("retry secret kedua harus sukses")
        {
            BgIoEvent::ShutdownReady { result, .. } => assert!(result.is_ok()),
            _ => panic!("event tidak sesuai"),
        }
        let sec_bytes = std::fs::read(secret_dir.join("secret.bin")).unwrap();
        assert!(!sec_bytes.is_empty());
        let _ = std::fs::remove_dir_all(&secret_dir);

        // 3. Staged update dengan file exe hilang mengembalikan Err tanpa keluar paksa
        let dir2 = test_temp_dir("staged_missing");
        let handle2 = spawn_with_data_dir(ctx.clone(), Some(dir2.clone()));
        handle2
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 1,
                staged_update: Some((dir2.join("missing-noktah.exe"), None)),
                gate: Arc::new(ShutdownGate::new()),
            })
            .unwrap();
        match handle2
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("ShutdownReady harus melaporkan missing asset")
        {
            BgIoEvent::ShutdownReady {
                attempt_id,
                staged_restart,
                result,
            } => {
                assert_eq!(attempt_id, 1);
                assert!(staged_restart);
                assert!(matches!(result, Err(UpdateError::AssetMissing(_))));
            }
            _ => panic!("event tidak sesuai"),
        }
        let _ = std::fs::remove_dir_all(&dir2);

        // 4. Shutdown yang dibatalkan karena UI timeout tetap menulis SaveJson sebelumnya,
        //    melewati apply_staged_and_restart, dan tidak mengirim ShutdownReady.
        let dir3 = test_temp_dir("shutdown_cancelled");
        std::fs::create_dir_all(&dir3).unwrap();
        let handle3 = spawn_with_data_dir(ctx, Some(dir3.clone()));
        let barrier3 = Arc::new(Barrier::new(2));
        let gate3 = Arc::new(ShutdownGate::new());
        handle3
            .tx
            .send(BgIoCmd::TestBarrier(Arc::clone(&barrier3)))
            .unwrap();
        handle3
            .tx
            .send(BgIoCmd::SaveJson {
                name: "settings.json",
                raw: r#"{"saved":1}"#.into(),
            })
            .unwrap();
        handle3
            .tx
            .send(BgIoCmd::PrepareShutdown {
                attempt_id: 9,
                staged_update: Some((dir3.join("missing-noktah.exe"), None)),
                gate: Arc::clone(&gate3),
            })
            .unwrap();

        assert!(gate3.try_cancel());
        barrier3.wait();
        assert!(flush_on(&handle3.tx, Duration::from_secs(2)));
        assert!(
            handle3.rx.try_recv().is_err(),
            "PrepareShutdown yang sudah dibatalkan tidak boleh mengirim ShutdownReady atau memicu restart"
        );
        assert_eq!(
            std::fs::read_to_string(dir3.join("settings.json")).unwrap(),
            r#"{"saved":1}"#
        );
        let _ = std::fs::remove_dir_all(&dir3);
    }
}
