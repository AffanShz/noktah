//! Server IPC Windows Named Pipe untuk Noktah.
//! Menerima event lifecycle dari Claude Code via `noktah-hook.exe` dan
//! menyediakan kanal approval dua arah untuk PermissionRequest.

use eframe::egui;
use noktah_core::model::{AgentHookPayload, PermissionDecision};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, SyncSender};
use std::sync::Arc;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::atomic::AtomicUsize;
#[cfg(windows)]
use std::sync::mpsc::{sync_channel, Sender, TryRecvError};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_IO_PENDING,
    ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
};
#[cfg(windows)]
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
#[cfg(windows)]
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    ReadFile as ReadFileOverlapped, WriteFile as WriteFileOverlapped,
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
#[cfg(windows)]
use windows::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, OVERLAPPED,
};
#[cfg(windows)]
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PeekNamedPipe,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};

#[cfg(windows)]
const PIPE_BUF_SIZE: u32 = 65536;
#[cfg(windows)]
const MAX_PAYLOAD_LEN: usize = 2 * 1024 * 1024;
#[cfg(windows)]
const MAX_CONCURRENT_CLIENTS: usize = 32;

#[cfg(windows)]
#[derive(Clone, Copy)]
struct SendHandle(usize);

#[cfg(windows)]
struct StopEvent(HANDLE);

#[cfg(windows)]
unsafe impl Send for StopEvent {}
#[cfg(windows)]
unsafe impl Sync for StopEvent {}

#[cfg(windows)]
impl Drop for StopEvent {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
struct ClientSlot(Arc<AtomicUsize>);

#[cfg(windows)]
impl Drop for ClientSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Event yang dikirim dari IPC background thread ke UI thread Noktah.
pub enum IpcEvent {
    HookReceived(AgentHookPayload),
    PermissionRequest {
        request_id: String,
        tool_name: String,
        tool_input: serde_json::Value,
        suggestions: Vec<String>,
        session_title: Option<String>,
        responder: SyncSender<PermissionDecision>,
    },
    PermissionCanceled(String),
}

/// Handle yang dipegang oleh struct `Noktah` di UI thread.
pub struct IpcHandle {
    pub rx: Receiver<IpcEvent>,
    pub running: Arc<AtomicBool>,
    #[cfg(windows)]
    stop_event: Option<Arc<StopEvent>>,
}

impl IpcHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (_, rx) = channel();
        Self {
            rx,
            running: Arc::new(AtomicBool::new(false)),
            #[cfg(windows)]
            stop_event: None,
        }
    }
}

impl Drop for IpcHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        #[cfg(windows)]
        if let Some(ref ev) = self.stop_event {
            if !ev.0.is_invalid() && !ev.0.0.is_null() {
                unsafe {
                    let _ = SetEvent(ev.0);
                }
            }
        }
    }
}

/// Mendapatkan nama pipe unik per-user session Windows.
#[cfg(windows)]
pub fn get_user_pipe_name() -> String {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            if len > 0 {
                let mut buf = vec![0u8; len as usize];
                if GetTokenInformation(
                    token,
                    TokenUser,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    len,
                    &mut len,
                )
                .is_ok()
                {
                    let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
                    let mut sid_string = PWSTR::null();
                    if ConvertSidToStringSidW(token_user.User.Sid, &mut sid_string).is_ok()
                        && !sid_string.is_null()
                    {
                        let sid = sid_string.to_string().unwrap_or_default();
                        let _ = LocalFree(HLOCAL(sid_string.0 as _));
                        let _ = CloseHandle(token);
                        if !sid.is_empty() {
                            return format!(r"\\.\pipe\noktah-{}", sid);
                        }
                    }
                }
            }
            let _ = CloseHandle(token);
        }
    }

    let username = std::env::var("USERNAME").unwrap_or_else(|_| "default".into());
    format!(r"\\.\pipe\noktah-{}", username)
}

/// Membaca tepat seluruh `buf` secara overlapped dengan dukungan pembatalan `stop_event`.
#[cfg(windows)]
unsafe fn read_overlapped(pipe: HANDLE, buf: &mut [u8], stop_event: HANDLE) -> bool {
    let event = match CreateEventW(None, true, false, PCWSTR::null()) {
        Ok(h) => h,
        Err(_) => return false,
    };

    let mut offset = 0usize;
    let mut ok_all = true;

    while offset < buf.len() {
        let mut ol = OVERLAPPED::default();
        ol.hEvent = event;
        let mut read_bytes = 0u32;
        let chunk = &mut buf[offset..];
        let ok = ReadFileOverlapped(
            pipe,
            Some(chunk),
            Some(&mut read_bytes),
            Some(&mut ol),
        );

        let n = if ok.is_ok() {
            read_bytes as usize
        } else if GetLastError() == ERROR_IO_PENDING {
            let handles = [stop_event, event];
            let wait_res = WaitForMultipleObjects(&handles, false, 120_000);
            if wait_res.0 == 1 {
                if GetOverlappedResult(pipe, &ol, &mut read_bytes, false).is_ok() {
                    read_bytes as usize
                } else {
                    0
                }
            } else {
                let _ = CancelIoEx(pipe, Some(&ol));
                let mut _dummy = 0u32;
                let _ = GetOverlappedResult(pipe, &ol, &mut _dummy, true);
                ok_all = false;
                break;
            }
        } else {
            ok_all = false;
            break;
        };

        if n == 0 {
            ok_all = false;
            break;
        }
        offset += n;
    }

    let _ = CloseHandle(event);
    ok_all && offset == buf.len()
}

/// Menulis tepat seluruh `data` secara overlapped dengan dukungan pembatalan `stop_event`.
#[cfg(windows)]
unsafe fn write_overlapped(pipe: HANDLE, data: &[u8], stop_event: HANDLE) -> bool {
    let event = match CreateEventW(None, true, false, PCWSTR::null()) {
        Ok(h) => h,
        Err(_) => return false,
    };

    let mut offset = 0usize;
    let mut ok_all = true;

    while offset < data.len() {
        let mut ol = OVERLAPPED::default();
        ol.hEvent = event;
        let mut written = 0u32;
        let chunk = &data[offset..];
        let ok = WriteFileOverlapped(
            pipe,
            Some(chunk),
            Some(&mut written),
            Some(&mut ol),
        );

        let n = if ok.is_ok() {
            written as usize
        } else if GetLastError() == ERROR_IO_PENDING {
            let handles = [stop_event, event];
            let wait_res = WaitForMultipleObjects(&handles, false, 10_000);
            if wait_res.0 == 1 {
                if GetOverlappedResult(pipe, &ol, &mut written, false).is_ok() {
                    written as usize
                } else {
                    0
                }
            } else {
                let _ = CancelIoEx(pipe, Some(&ol));
                let mut _dummy = 0u32;
                let _ = GetOverlappedResult(pipe, &ol, &mut _dummy, true);
                ok_all = false;
                break;
            }
        } else {
            ok_all = false;
            break;
        };

        if n == 0 {
            ok_all = false;
            break;
        }
        offset += n;
    }

    let _ = CloseHandle(event);
    ok_all && offset == data.len()
}

/// Menulis frame respon (4 byte panjang + payload).
#[cfg(windows)]
fn send_response(pipe: HANDLE, data: &[u8], stop_event: HANDLE) -> bool {
    let len = (data.len() as u32).to_le_bytes();
    unsafe {
        if !write_overlapped(pipe, &len, stop_event) {
            return false;
        }
        if !data.is_empty() {
            return write_overlapped(pipe, data, stop_event);
        }
    }
    true
}

/// Menangani satu koneksi client di thread worker terpisah.
#[cfg(windows)]
fn handle_client_connection(
    pipe_handle: SendHandle,
    tx: Sender<IpcEvent>,
    ctx: egui::Context,
    stop_event_arc: Arc<StopEvent>,
    _slot: ClientSlot,
) {
    let pipe = HANDLE(pipe_handle.0 as *mut c_void);
    let stop_event = stop_event_arc.0;
    let mut len_buf = [0u8; 4];
    if !unsafe { read_overlapped(pipe, &mut len_buf, stop_event) } {
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
        return;
    }

    let payload_len = u32::from_le_bytes(len_buf) as usize;
    if payload_len == 0 || payload_len > MAX_PAYLOAD_LEN {
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
        return;
    }

    // Baca bertahap agar header palsu tidak langsung pre-alokasi buffer besar sebelum data datang.
    let mut payload_buf = Vec::with_capacity(payload_len.min(PIPE_BUF_SIZE as usize));
    let mut remaining = payload_len;
    let mut read_ok = true;
    let mut chunk_buf = vec![0u8; remaining.min(PIPE_BUF_SIZE as usize)];
    while remaining > 0 {
        let want = remaining.min(chunk_buf.len());
        if !unsafe { read_overlapped(pipe, &mut chunk_buf[..want], stop_event) } {
            read_ok = false;
            break;
        }
        payload_buf.extend_from_slice(&chunk_buf[..want]);
        remaining -= want;
    }
    if !read_ok {
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
        return;
    }

    let hook_payload: AgentHookPayload = match serde_json::from_slice(&payload_buf) {
        Ok(p) => p,
        Err(_) => {
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
            return;
        }
    };

    let ev_lower = hook_payload.hook_event_name.trim().to_lowercase();
    if ev_lower == "permissionrequest" || ev_lower == "permission" || ev_lower == "approval" || ev_lower == "ask" {
        let (resp_tx, resp_rx) = sync_channel::<PermissionDecision>(1);
        let request_id = hook_payload
            .tool_use_id
            .clone()
            .unwrap_or_else(|| format!("req_{}", chrono::Utc::now().timestamp_millis()));
        let tool_name = hook_payload.tool_name.clone().unwrap_or_default();
        let tool_input = hook_payload.tool_input.clone().unwrap_or_default();
        let suggestions = hook_payload
            .permission_suggestions
            .clone()
            .unwrap_or_default();
        let session_title = hook_payload
            .session_title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| hook_payload.session_id.clone().filter(|s| !s.trim().is_empty()));

        let _ = tx.send(IpcEvent::PermissionRequest {
            request_id: request_id.clone(),
            tool_name,
            tool_input,
            suggestions,
            session_title,
            responder: resp_tx,
        });
        ctx.request_repaint();

        // Loop tunggu respon dengan deteksi pipe broken (misal user tekan Ctrl+C di terminal)
        let start = Instant::now();
        let timeout = Duration::from_secs(115);
        let mut final_decision = None;

        while start.elapsed() < timeout {
            // 1. Apakah user sudah klik tombol di GUI?
            match resp_rx.try_recv() {
                Ok(decision) => {
                    final_decision = Some(decision);
                    break;
                }
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {}
            }

            // 2. Apakah client masih hidup? (Deteksi Ctrl+C terminal)
            let mut bytes_avail = 0u32;
            let peek_ok = unsafe {
                PeekNamedPipe(pipe, None, 0, None, Some(&mut bytes_avail), None).is_ok()
            };
            if !peek_ok {
                break;
            }

            // 3. Apakah Noktah sedang shutdown?
            if unsafe { WaitForSingleObject(stop_event, 0) }.0 == 0 {
                break;
            }

            std::thread::sleep(Duration::from_millis(25));
        }

        if final_decision.is_none() {
            let _ = tx.send(IpcEvent::PermissionCanceled(request_id.clone()));
            ctx.request_repaint();
        }

        if let Some(decision) = final_decision {
            let verdict_obj = serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": decision
                }
            });
            let verdict_bytes = serde_json::to_vec(&verdict_obj).unwrap_or_default();
            send_response(pipe, &verdict_bytes, stop_event);
        } else {
            // Timeout / dibatalkan / gagal: kirim respon kosong (fail-open)
            send_response(pipe, &[], stop_event);
        }
    } else {
        // Event notifikasi satu arah: kirim ke UI dan segera ACK 0-byte
        let _ = tx.send(IpcEvent::HookReceived(hook_payload));
        ctx.request_repaint();
        send_response(pipe, &[], stop_event);
    }

    unsafe {
        let _ = DisconnectNamedPipe(pipe);
        let _ = CloseHandle(pipe);
    }
}

/// Menjalankan server Named Pipe Noktah di background thread.
#[cfg(windows)]
pub fn spawn(ctx: egui::Context) -> IpcHandle {
    let (tx_event, rx_event) = channel::<IpcEvent>();
    let running = Arc::new(AtomicBool::new(true));
    let pipe_name = get_user_pipe_name();

    let Ok(stop_event_handle) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
        running.store(false, Ordering::SeqCst);
        return IpcHandle {
            rx: rx_event,
            running,
            stop_event: None,
        };
    };
    let stop_event_arc = Arc::new(StopEvent(stop_event_handle));
    let stop_listener = stop_event_arc.clone();

    let running_thread = running.clone();
    let tx_thread = tx_event;
    let active_clients = Arc::new(AtomicUsize::new(0));

    let _ = std::thread::Builder::new()
        .name("noktah-ipc".into())
        .stack_size(512 * 1024)
        .spawn(move || {
            let pipe_w = HSTRING::from(&pipe_name);
            let mut is_first = true;
            let stop_event = stop_listener.0;
            let mut backoff_ms = 50u64;

            while running_thread.load(Ordering::Relaxed) {
                let open_mode = if is_first {
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED
                };

                let pipe = unsafe {
                    CreateNamedPipeW(
                        PCWSTR(pipe_w.as_ptr()),
                        open_mode,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                        PIPE_UNLIMITED_INSTANCES,
                        PIPE_BUF_SIZE,
                        PIPE_BUF_SIZE,
                        0,
                        None,
                    )
                };

                if pipe.is_invalid() {
                    let err = unsafe { GetLastError() };
                    if is_first && err == ERROR_ACCESS_DENIED {
                        // Ada instance pipe milik proses lain/squatter: tetap tahan dengan backoff tanpa menyerah.
                        std::thread::sleep(Duration::from_millis(backoff_ms));
                        backoff_ms = (backoff_ms * 2).min(500);
                        continue;
                    }
                    is_first = false;
                    std::thread::sleep(Duration::from_millis(backoff_ms));
                    backoff_ms = (backoff_ms * 2).min(500);
                    continue;
                }
                backoff_ms = 50;
                is_first = false;

                let mut connect_ol = OVERLAPPED::default();
                let connect_event = match unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
                    Ok(h) => h,
                    Err(_) => {
                        unsafe { let _ = CloseHandle(pipe); }
                        continue;
                    }
                };
                connect_ol.hEvent = connect_event;

                let connected = unsafe { ConnectNamedPipe(pipe, Some(&mut connect_ol)) };
                let last_err = unsafe { GetLastError() };

                let client_ready = if connected.is_ok() || last_err == ERROR_PIPE_CONNECTED {
                    true
                } else if last_err == ERROR_IO_PENDING {
                    let wait_handles = [stop_event, connect_event];
                    let wait_res = unsafe { WaitForMultipleObjects(&wait_handles, false, 0xFFFFFFFF) };
                    if wait_res.0 == 0 {
                        // Sinyal shutdown: tunggu CancelIoEx tuntas sebelum close event & pipe.
                        unsafe {
                            let _ = CancelIoEx(pipe, Some(&connect_ol));
                            let mut _dummy = 0u32;
                            let _ = GetOverlappedResult(pipe, &connect_ol, &mut _dummy, true);
                            let _ = CloseHandle(connect_event);
                            let _ = CloseHandle(pipe);
                        }
                        break;
                    }
                    let mut transferred = 0u32;
                    unsafe { GetOverlappedResult(pipe, &connect_ol, &mut transferred, false).is_ok() }
                } else {
                    false
                };

                unsafe { let _ = CloseHandle(connect_event); }

                if client_ready {
                    if active_clients.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_CLIENTS {
                        active_clients.fetch_sub(1, Ordering::AcqRel);
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe);
                            let _ = CloseHandle(pipe);
                        }
                        continue;
                    }
                    let slot = ClientSlot(active_clients.clone());
                    let client_tx = tx_thread.clone();
                    let client_ctx = ctx.clone();
                    let send_pipe = SendHandle(pipe.0 as usize);
                    let client_stop = stop_listener.clone();
                    if std::thread::Builder::new()
                        .name("noktah-ipc-client".into())
                        .stack_size(256 * 1024)
                        .spawn(move || {
                            handle_client_connection(send_pipe, client_tx, client_ctx, client_stop, slot);
                        })
                        .is_err()
                    {
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe);
                            let _ = CloseHandle(pipe);
                        }
                    }
                } else {
                    unsafe {
                        let _ = DisconnectNamedPipe(pipe);
                        let _ = CloseHandle(pipe);
                    }
                }
            }
        });

    IpcHandle {
        rx: rx_event,
        running,
        stop_event: Some(stop_event_arc),
    }
}

#[cfg(not(windows))]
pub fn get_user_pipe_name() -> String {
    String::from("/tmp/noktah-ipc.sock")
}

#[cfg(not(windows))]
pub fn spawn(_ctx: egui::Context) -> IpcHandle {
    let (_, rx) = channel::<IpcEvent>();
    IpcHandle {
        rx,
        running: Arc::new(AtomicBool::new(false)),
    }
}
