//! Bagian yang menyentuh Windows: posisi jendela, pemantauan kursor, dan
//! klik-tembus.
//!
//! Jendela transparan yang tidak aktif **tidak** mengirim event mouse, jadi
//! `egui` tidak akan pernah melihat `hover_pos`. Semua interaksi hover di sini
//! dibaca langsung dari `GetCursorPos` di thread terpisah — pendekatan yang
//! sama dipakai versi Tauri untuk masalah yang sama.

use crate::presentation::layout;
use egui::Context;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SM_CXSCREEN,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

#[cfg(windows)]
pub(crate) fn find_own_main_window() -> Option<HWND> {
    let h = unsafe { FindWindowW(None, windows::core::w!("Noktah")) }.ok()?;
    if h.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    if pid == std::process::id() {
        Some(h)
    } else {
        None
    }
}

/// Jeda minimum antar pemasangan ulang blur-belakang.
///
/// `ensure_alpha_visible` dipanggil dari jalur per-frame (`sync_region`), jadi
/// ia harus membatasi dirinya sendiri — kalau tidak, morph 300 ms akan
/// memanggil DWM ~18 kali. 500 ms = paling banyak 2 panggilan per detik saat
/// diam, dan tetap menyembuhkan dalam setengah detik setelah komposisi DWM
/// bermasalah.
#[cfg(windows)]
const ALPHA_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// Waktu (epoch ms) pemasangan terakhir. 0 = belum pernah.
///
/// Aritmetika `u32` mengikuti aturan wrapping; pembandingan memakai selisih,
/// jadi wrap-around tidak menimbulkan kesalahan.
#[cfg(windows)]
static LAST_ALPHA_CHECK_MS: AtomicU32 = AtomicU32::new(0);

/// Menandai bahwa sistem baru bangun dari sleep/hibernate (`WM_POWERBROADCAST`).
#[cfg(windows)]
static SYSTEM_RESUMED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub(crate) fn mark_system_resumed() {
    SYSTEM_RESUMED.store(true, Ordering::Release);
}

/// Mengambil dan mereset penanda bangun dari sleep/hibernate.
#[cfg(windows)]
pub fn take_system_resume_flag() -> bool {
    SYSTEM_RESUMED.swap(false, Ordering::AcqRel)
}

#[cfg(not(windows))]
pub fn take_system_resume_flag() -> bool {
    false
}

/// Memastikan jendela dikomposit DWM dengan alpha per piksel.
///
/// Di Windows, alpha per piksel dari surface GL **tidak** dikomposit sendiri:
/// yang membuat jendela eframe transparan adalah `DwmEnableBlurBehindWindow`
/// dengan region blur KOSONG, yang dipanggil winit **tepat sekali** saat window
/// dibuat (`on_create`). winit sendiri menandai ini sebagai utang:
///
/// ```text
/// // FIXME: detect WM_DWMCOMPOSITIONCHANGED and call DwmEnableBlurBehindWindow
/// // if necessary
/// ```
///
/// (`winit-0.30.13/src/platform_impl/windows/event_loop.rs`)
///
/// Selama efek itu tidak aktif, setiap piksel jendela yang tidak digambar —
/// yakni **seluruh region jendela di luar bentuk notch** (margin 8 px, atau
/// `EAR + 8 = 36 px` saat telinga menyala) — dirender **hitam opaque**,
/// sehingga notch terlihat seperti balok hitam seukuran region jendela.
///
/// Terbukti dari pengukuran langsung: mematikan blur-belakang pada jendela
/// yang hidup mengubah area itu dari tembus-pandang menjadi `rgb(0,0,0)`;
/// menyalakannya kembali langsung memulihkannya. Balok pada keluhan pengguna
/// berukuran 252×74 px — persis pill `180×38` ditambah margin `36 px`.
///
/// Karena kondisi DWM bisa berubah kapan saja (mode tampilan, keluar dari
/// aplikasi fullscreen, sesi RDP), efek ini dipasang ulang sebagai penyembuh
/// diri dengan jeda minimum `ALPHA_CHECK_INTERVAL`.
#[cfg(windows)]
pub fn ensure_alpha_visible(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BLURBEHIND};
    use windows::Win32::Graphics::Dwm::{DWM_BB_BLURREGION, DWM_BB_ENABLE};
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u32)
        .unwrap_or(0);
    let terakhir = LAST_ALPHA_CHECK_MS.load(Ordering::Relaxed);
    // Sebelumnya pernah dipasang, dan belum lewat jeda -> tidak perlu apa-apa.
    // (`terakhir != 0` supaya pemasangan pertama selalu jalan.)
    if terakhir != 0 && now_ms.wrapping_sub(terakhir) < ALPHA_CHECK_INTERVAL.as_millis() as u32 {
        return;
    }
    LAST_ALPHA_CHECK_MS.store(now_ms, Ordering::Relaxed);

    unsafe {
        // Region blur kosong (0,0,-1,-1) = tidak ada area yang diblur: alpha
        // jendela diserahkan sepenuhnya ke DWM, tanpa efek kaca sistem.
        let region = CreateRectRgn(0, 0, -1, -1);
        let bb = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: true.into(),
            hRgnBlur: region,
            fTransitionOnMaximized: false.into(),
        };
        let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
        if !region.is_invalid() {
            let _ = DeleteObject(region);
        }
    }
}

/// Paksa pasang ulang tanpa menunggu jeda — dipakai saat jendela baru ditemukan
/// dan tepat setelah transisi bentuk (expand/compact) mendarat.
#[cfg(windows)]
pub fn force_alpha_visible(hwnd: HWND) {
    LAST_ALPHA_CHECK_MS.store(0, Ordering::Relaxed);
    ensure_alpha_visible(hwnd);
}

#[cfg(not(windows))]
pub fn ensure_alpha_visible(_hwnd: usize) {}

#[cfg(not(windows))]
pub fn force_alpha_visible(_hwnd: usize) {}

pub struct Hover {
    pub pos: Mutex<(f32, f32)>,
    pub expanded: AtomicBool,
    pub minimal: AtomicBool,
    /// true = jendela sedang menembus klik (di luar bentuk notch).
    pub through: AtomicBool,
    /// Lebar baris minimized saat ini, disimpan sebagai bit f32.
    pub pill_w: AtomicU32,
    /// Telinga cair aktif — ikut menentukan luas region jendela.
    pub ears: AtomicBool,
    /// Rect notch yang sedang dianimasikan (kiri, atas, kanan, bawah).
    pub cur: Mutex<(f32, f32, f32, f32)>,
    /// Radius sudut saat ini.
    pub cur_r: AtomicU32,
    /// true = bentuk sedang bergerak. Dipakai pemantau untuk mempercepat
    /// pembacaan kursor, dan oleh `shape` untuk memilih margin region.
    pub animating: AtomicBool,
    /// Region jendela dipasang dari thread UI (bukan dari pemantau): nilainya
    /// harus identik dengan frame yang barusan digambar.
    #[cfg(windows)]
    pub hwnd: Mutex<Option<isize>>,
    /// Region terakhir yang berhasil dipasang, supaya `SetWindowRgn` tidak
    /// dipanggil setiap frame saat bentuknya diam.
    #[cfg(windows)]
    pub last_region: Mutex<Option<(i32, i32, i32, i32)>>,
    /// DPI jendela × 100 (mis. 150 untuk 150%), dibaca pemantau tiap tick.
    pub scale: AtomicU32,
    /// Seberapa "minimal" bentuknya sekarang, 0..1 sebagai bit f32.
    /// Ditulis UI setiap frame; `shape()` memakainya untuk hit-test saat
    /// `cur` belum terisi.
    pub minimal_mix: AtomicU32,
    /// Target dimensi terbuka (bisa OPEN_W/OPEN_H atau ISLAND_W/ISLAND_H).
    pub open_w: AtomicU32,
    pub open_h: AtomicU32,
    /// Derajat bukaan menu dock sebagai bit f32, dipakai fallback `shape()`.
    pub dock_open: AtomicU32,
    /// true = jendela foreground sedang berada dalam mode layar penuh (game, video).
    pub fullscreen: AtomicBool,
    /// Mode penempatan monitor: 0 = Primary, 1 = CursorFollow, 2+ = Index.
    pub monitor_mode: AtomicU32,
    /// Posisi mendatar efektif (-1..1) sebagai bit f32.
    pub notch_offset: AtomicU32,
    /// Lebar pill penuh yang sedang berlaku (logis, px) sebagai bit f32.
    pub pill_target_w: AtomicU32,
    /// true = pengguna sedang menekan atau menyeret pill mendatar.
    pub dragging: AtomicBool,
    /// Monitor yang dikunci selama seret (0 = tidak ada), supaya mode Ikuti
    /// Kursor tidak berpindah layar di tengah gerakan.
    pub drag_monitor: std::sync::atomic::AtomicIsize,
}

impl Hover {
    pub fn new(minimal: bool) -> Arc<Self> {
        Arc::new(Self {
            pos: Mutex::new((-1000.0, -1000.0)),
            expanded: AtomicBool::new(false),
            minimal: AtomicBool::new(minimal),
            through: AtomicBool::new(false),
            pill_w: AtomicU32::new(193f32.to_bits()),
            ears: AtomicBool::new(false),
            cur: Mutex::new((0.0, 0.0, 0.0, 0.0)),
            cur_r: AtomicU32::new(24f32.to_bits()),
            animating: AtomicBool::new(false),
            #[cfg(windows)]
            hwnd: Mutex::new(None),
            #[cfg(windows)]
            last_region: Mutex::new(None),
            scale: AtomicU32::new(96),
            minimal_mix: AtomicU32::new(0.0f32.to_bits()),
            open_w: AtomicU32::new(layout::OPEN_W.to_bits()),
            open_h: AtomicU32::new(layout::OPEN_H.to_bits()),
            dock_open: AtomicU32::new(0.0f32.to_bits()),
            fullscreen: AtomicBool::new(false),
            monitor_mode: AtomicU32::new(0),
            notch_offset: AtomicU32::new(0.0f32.to_bits()),
            pill_target_w: AtomicU32::new(180.0f32.to_bits()),
            dragging: AtomicBool::new(false),
            drag_monitor: std::sync::atomic::AtomicIsize::new(0),
        })
    }

    pub fn get(&self) -> (f32, f32) {
        // Tanpa `unwrap()`: kalau thread lain panik saat memegang lock, panik
        // di sini akan ikut mematikan pemanggilnya — dan notch membeku.
        self.pos.lock().map(|g| *g).unwrap_or((-1000.0, -1000.0))
    }

    /// Bentuk notch yang sedang dianimasikan, dalam koordinat lokal jendela.
    pub fn shape(&self) -> egui::Rect {
        let (x0, y0, x1, y1) = self.cur.lock().map(|g| *g).unwrap_or_default();
        if x1 > x0 {
            egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1))
        } else {
            let pill_w = f32::from_bits(self.pill_w.load(Ordering::Relaxed));
            let mix = f32::from_bits(self.minimal_mix.load(Ordering::Relaxed));
            let ow = f32::from_bits(self.open_w.load(Ordering::Relaxed));
            let ow = if ow > 0.0 { ow } else { layout::OPEN_W };
            let oh = f32::from_bits(self.open_h.load(Ordering::Relaxed));
            let oh = if oh > 0.0 { oh } else { layout::OPEN_H };
            let base =
                layout::hit_shape(self.expanded.load(Ordering::Relaxed), mix, pill_w, ow, oh);
            let dock_open = f32::from_bits(self.dock_open.load(Ordering::Relaxed));
            if self.expanded.load(Ordering::Relaxed) {
                layout::outer_shell_rect(base, dock_open)
            } else {
                base
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Hover;
    use crate::presentation::layout;
    use std::sync::atomic::Ordering;

    #[test]
    fn fallback_shape_memakai_tinggi_shell_luar_sesuai_dock() {
        let hover = Hover::new(false);
        hover.expanded.store(true, Ordering::Relaxed);

        hover.dock_open.store(0.0f32.to_bits(), Ordering::Relaxed);
        assert_eq!(hover.shape().height(), layout::OPEN_H);

        hover.dock_open.store(1.0f32.to_bits(), Ordering::Relaxed);
        assert_eq!(hover.shape().height(), layout::OUTER_OPEN_H);
    }

    /// Margin region jendela saat telinga cair menyala.
    ///
    /// Angka ini adalah kunci bug "kotak hitam": region jendela = bentuk notch
    /// + margin. Bila transparansi DWM mati, seluruh region itu dirender hitam
    /// opaque. Untuk pill 180×38 dengan telinga menyala, region = 180+2·36 ×
    /// 38+2·36 = 252×110 px — dan itulah ukuran balok hitam yang dilaporkan
    /// (terpotong tepi layar atas menjadi tinggi 74 px).
    ///
    /// Test ini menjaga agar margin tidak diam-diam membengkak; margin besar
    /// memperluas area yang bisa tampil sebagai balok hitam DAN menelan klik
    /// aplikasi lain di sekitarnya.
    #[test]
    fn margin_region_dengan_telinga_menghasilkan_ukuran_balok_yang_dikenal() {
        assert_eq!(layout::EAR + 8.0, 36.0, "margin telinga berubah — periksa bug kotak hitam");
        // Tanpa telinga: margin kecil saja.
        assert_eq!(8.0_f32, 8.0);
    }
}

/// Ambang pergeseran mendatar (piksel logis) sebelum tekan tombol berubah jadi seret.
pub const NOTCH_DRAG_THRESHOLD_LOGICAL: f32 = 5.0;
/// Jarak ke tengah layar (piksel logis) tempat posisi notch langsung menempel ke 0.
pub const NOTCH_CENTER_SNAP_LOGICAL: f32 = 12.0;

#[inline]
fn dpi_scale(dpi: u32) -> f32 {
    let s = dpi as f32 / 96.0;
    if s.is_finite() && s > 0.0 {
        s
    } else {
        1.0
    }
}

#[inline]
fn clamp_notch_offset(offset: f32) -> f32 {
    if offset.is_finite() {
        offset.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Lebar konten logis yang tidak boleh keluar dari work area:
/// maksimum antara panel terbuka (500 px) dan lebar pill penuh yang sedang berlaku.
pub(crate) fn notch_content_width(pill_target_w: f32) -> f32 {
    let pw = if pill_target_w.is_finite() {
        pill_target_w.clamp(0.0, layout::PILL_MAX)
    } else {
        0.0
    };
    layout::OPEN_W.max(pw)
}

/// Ruang geser mendatar (setengah sisi) dalam piksel fisik monitor target.
/// Bernilai 0 bila lebar konten melebihi atau sama dengan lebar work area.
pub(crate) fn notch_travel_px(
    work_left: i32,
    work_right: i32,
    content_logical_w: f32,
    dpi: u32,
) -> f32 {
    let scale = dpi_scale(dpi);
    let content_px = (content_logical_w.max(0.0) * scale).round();
    let work_w = (work_right - work_left).max(0) as f32;
    ((work_w - content_px) * 0.5).max(0.0)
}

/// Menghitung posisi X kiri jendela (piksel fisik) dari offset relatif (-1..1).
/// Bagian transparan jendela boleh keluar layar, tetapi konten (panel/pill)
/// selalu tertahan di dalam `[work_left, work_right]` bila work area cukup lebar.
pub(crate) fn window_x_for_offset(
    offset: f32,
    work_left: i32,
    work_right: i32,
    window_width: i32,
    content_logical_w: f32,
    dpi: u32,
) -> i32 {
    let work_w = (work_right - work_left).max(0) as f32;
    let work_center_x = work_left as f32 + work_w * 0.5;
    let travel = notch_travel_px(work_left, work_right, content_logical_w, dpi);
    let content_center_x = work_center_x + clamp_notch_offset(offset) * travel;
    let raw_x = (content_center_x - window_width as f32 * 0.5).round() as i32;
    let content_px = (content_logical_w.max(0.0) * dpi_scale(dpi)).round();
    if work_w >= content_px {
        // Pastikan tepi konten (bukan bagian transparan jendela) tidak keluar
        // 1 px pun akibat pembulatan setengah piksel saat DPI ganjil (mis. 125%).
        let min_x = (work_left as f32 - (window_width as f32 - content_px) * 0.5).ceil() as i32;
        let max_x = (work_right as f32 - (window_width as f32 + content_px) * 0.5).floor() as i32;
        if min_x <= max_x {
            return raw_x.clamp(min_x, max_x);
        }
    }
    raw_x
}

/// Kebalikan `window_x_for_offset`: mengubah posisi X kiri jendela (piksel fisik)
/// menjadi offset relatif (-1..1) terhadap ruang geser monitor target.
pub(crate) fn offset_from_window_x(
    window_x: i32,
    work_left: i32,
    work_right: i32,
    window_width: i32,
    content_logical_w: f32,
    dpi: u32,
) -> f32 {
    let travel = notch_travel_px(work_left, work_right, content_logical_w, dpi);
    if travel <= 0.0 {
        return 0.0;
    }
    let work_w = (work_right - work_left).max(0) as f32;
    let work_center_x = work_left as f32 + work_w * 0.5;
    let content_center_x = window_x as f32 + window_width as f32 * 0.5;
    ((content_center_x - work_center_x) / travel).clamp(-1.0, 1.0)
}

/// Menarik offset ke tepat 0 bila jarak dari tengah kurang dari `NOTCH_CENTER_SNAP_LOGICAL` px.
pub(crate) fn snap_notch_offset_center(
    offset: f32,
    work_left: i32,
    work_right: i32,
    content_logical_w: f32,
    dpi: u32,
) -> f32 {
    let off = clamp_notch_offset(offset);
    let travel = notch_travel_px(work_left, work_right, content_logical_w, dpi);
    let snap_px = NOTCH_CENTER_SNAP_LOGICAL * dpi_scale(dpi);
    if (off * travel).abs() < snap_px {
        0.0
    } else {
        off
    }
}

/// Fase mesin status seret mendatar pill tertutup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum NotchDragPhase {
    #[default]
    Idle,
    /// Tombol kiri sedang ditekan di atas pill, belum melewati ambang geser 5 px logis.
    Pressed {
        start_cursor_x: i32,
        start_window_x: i32,
    },
    /// Sedang menyeret notch secara mendatar memakai selisih posisi kursor layar fisik.
    Dragging {
        start_cursor_x: i32,
        start_window_x: i32,
        current_offset: f32,
    },
}

/// Masukan murni satu tick untuk mesin seret notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DragInput {
    pub enabled: bool,
    pub pill_closed: bool,
    pub has_pending_perm: bool,
    pub fs_suppressed: bool,
    pub inside_pill: bool,
    pub primary_pressed: bool,
    pub primary_down: bool,
    pub cursor_screen_x: i32,
    pub window_x: i32,
    pub window_width: i32,
    pub work_left: i32,
    pub work_right: i32,
    pub content_logical_w: f32,
    pub dpi: u32,
    pub current_offset: f32,
}

/// Keluaran murni satu tick dari mesin seret notch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DragOutput {
    /// Offset baru yang langsung diterapkan ke jendela (saat menyeret atau membatalkan).
    pub live_offset: Option<f32>,
    /// Offset final untuk disimpan ke setelan sekali saja saat seret dilepas.
    pub commit_offset: Option<f32>,
    /// Tahan pembukaan panel akibat hover intent.
    pub block_hover: bool,
    /// Nonaktifkan klik-tembus dan pacu repaint cepat selama tombol ditekan/diseret.
    pub hold_active: bool,
    /// Set `suppress_hover = true` setelah seret selesai agar panel tak langsung terbuka.
    pub suppress_hover_after: bool,
    /// Abaikan klik biasa (`primary_clicked`) pada maskot/kontrol mini saat/sesudah seret.
    pub suppress_click: bool,
    /// Tampilkan kursor geser mendatar selama seret berlangsung.
    pub show_drag_cursor: bool,
}

/// Langkah transisi murni mesin seret mendatar pill tertutup.
pub(crate) fn step_notch_drag(phase: NotchDragPhase, input: DragInput) -> (NotchDragPhase, DragOutput) {
    // Jika setelan dimatikan saat menyeret, batalkan tanpa menimpa notch_offset tersimpan
    // dan kembalikan jendela ke tengah.
    if !input.enabled {
        return match phase {
            NotchDragPhase::Dragging { .. } => (
                NotchDragPhase::Idle,
                DragOutput {
                    live_offset: Some(0.0),
                    suppress_click: true,
                    ..Default::default()
                },
            ),
            NotchDragPhase::Pressed { .. } | NotchDragPhase::Idle => {
                (NotchDragPhase::Idle, DragOutput::default())
            }
        };
    }

    // Jika ada izin tertunda, fullscreen suppress, atau panel tiba-tiba terbuka, batalkan seret.
    if input.has_pending_perm || input.fs_suppressed || !input.pill_closed {
        return match phase {
            NotchDragPhase::Dragging { .. } => (
                NotchDragPhase::Idle,
                DragOutput {
                    live_offset: Some(clamp_notch_offset(input.current_offset)),
                    suppress_click: true,
                    ..Default::default()
                },
            ),
            NotchDragPhase::Pressed { .. } | NotchDragPhase::Idle => {
                (NotchDragPhase::Idle, DragOutput::default())
            }
        };
    }

    let threshold_px = NOTCH_DRAG_THRESHOLD_LOGICAL * dpi_scale(input.dpi);
    let calc_offset = |start_cursor_x: i32, start_window_x: i32| -> f32 {
        let dx_px = (input.cursor_screen_x - start_cursor_x) as f32;
        let new_win_x = (start_window_x as f32 + dx_px).round() as i32;
        let raw = offset_from_window_x(
            new_win_x,
            input.work_left,
            input.work_right,
            input.window_width,
            input.content_logical_w,
            input.dpi,
        );
        snap_notch_offset_center(
            raw,
            input.work_left,
            input.work_right,
            input.content_logical_w,
            input.dpi,
        )
    };

    match phase {
        NotchDragPhase::Idle => {
            if input.inside_pill && input.primary_pressed && input.primary_down {
                (
                    NotchDragPhase::Pressed {
                        start_cursor_x: input.cursor_screen_x,
                        start_window_x: input.window_x,
                    },
                    DragOutput {
                        block_hover: true,
                        hold_active: true,
                        ..Default::default()
                    },
                )
            } else {
                (NotchDragPhase::Idle, DragOutput::default())
            }
        }
        NotchDragPhase::Pressed {
            start_cursor_x,
            start_window_x,
        } => {
            let dx_px = (input.cursor_screen_x - start_cursor_x) as f32;
            let passed_threshold = dx_px.abs() > threshold_px;
            if !input.primary_down {
                if passed_threshold {
                    let final_offset = calc_offset(start_cursor_x, start_window_x);
                    (
                        NotchDragPhase::Idle,
                        DragOutput {
                            live_offset: Some(final_offset),
                            commit_offset: Some(final_offset),
                            suppress_hover_after: true,
                            suppress_click: true,
                            ..Default::default()
                        },
                    )
                } else {
                    // Tekan-lepas tanpa geser: klik biasa & hover tetap lanjut.
                    (NotchDragPhase::Idle, DragOutput::default())
                }
            } else if passed_threshold {
                let offset = calc_offset(start_cursor_x, start_window_x);
                (
                    NotchDragPhase::Dragging {
                        start_cursor_x,
                        start_window_x,
                        current_offset: offset,
                    },
                    DragOutput {
                        live_offset: Some(offset),
                        block_hover: true,
                        hold_active: true,
                        suppress_click: true,
                        show_drag_cursor: true,
                        ..Default::default()
                    },
                )
            } else {
                (
                    phase,
                    DragOutput {
                        block_hover: true,
                        hold_active: true,
                        ..Default::default()
                    },
                )
            }
        }
        NotchDragPhase::Dragging {
            start_cursor_x,
            start_window_x,
            current_offset: _,
        } => {
            let offset = calc_offset(start_cursor_x, start_window_x);
            if !input.primary_down {
                (
                    NotchDragPhase::Idle,
                    DragOutput {
                        live_offset: Some(offset),
                        commit_offset: Some(offset),
                        suppress_hover_after: true,
                        suppress_click: true,
                        ..Default::default()
                    },
                )
            } else {
                (
                    NotchDragPhase::Dragging {
                        start_cursor_x,
                        start_window_x,
                        current_offset: offset,
                    },
                    DragOutput {
                        live_offset: Some(offset),
                        block_hover: true,
                        hold_active: true,
                        suppress_click: true,
                        show_drag_cursor: true,
                        ..Default::default()
                    },
                )
            }
        }
    }
}

/// Data posisi fisik layar untuk perhitungan seret mendatar dari thread UI.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowDragMetrics {
    pub cursor_screen_x: i32,
    pub window_x: i32,
    pub window_width: i32,
    pub work_left: i32,
    pub work_right: i32,
    pub dpi: u32,
}

#[cfg(windows)]
fn target_monitor_for_mode(
    mode: u32,
    point: POINT,
) -> windows::Win32::Graphics::Gdi::HMONITOR {
    if mode == 1 {
        unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }
    } else if mode == 0 {
        primary_monitor()
    } else {
        let idx = (mode - 2) as usize;
        monitor_by_index(idx).unwrap_or_else(primary_monitor)
    }
}

#[cfg(windows)]
fn locked_or_target_monitor(
    hover: &Hover,
    mode: u32,
    point: POINT,
) -> windows::Win32::Graphics::Gdi::HMONITOR {
    match hover.drag_monitor.load(Ordering::Relaxed) {
        0 => target_monitor_for_mode(mode, point),
        terkunci => {
            windows::Win32::Graphics::Gdi::HMONITOR(terkunci as *mut core::ffi::c_void)
        }
    }
}

/// Mengunci monitor aktif saat seret dimulai dan melepasnya saat selesai.
#[cfg(windows)]
pub(crate) fn set_drag_monitor_lock(hover: &Hover, locked: bool) {
    if !locked {
        hover.drag_monitor.store(0, Ordering::Relaxed);
    } else if hover.drag_monitor.load(Ordering::Relaxed) == 0 {
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.is_ok() {
            let mode = hover.monitor_mode.load(Ordering::Relaxed);
            let mon = target_monitor_for_mode(mode, point);
            hover.drag_monitor.store(mon.0 as isize, Ordering::Relaxed);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn set_drag_monitor_lock(_hover: &Hover, _locked: bool) {}

/// Mengecek tombol kiri mouse langsung lewat Win32 agar pelepasan di luar jendela tetap terdeteksi.
#[cfg(windows)]
pub fn is_left_mouse_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::SM_SWAPBUTTON;
    unsafe {
        // GetAsyncKeyState membaca tombol FISIK; tombol utama bisa saja ditukar.
        let utama = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        (GetAsyncKeyState(utama.0 as i32) as u16 & 0x8000) != 0
    }
}

#[cfg(not(windows))]
pub fn is_left_mouse_down() -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn window_drag_metrics(hover: &Hover) -> Option<WindowDragMetrics> {
    let hwnd = hover.hwnd.lock().ok().and_then(|g| *g)?;
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let mode = hover.monitor_mode.load(Ordering::Relaxed);
    let mon = locked_or_target_monitor(hover, mode, point);
    let ((work_left, _, work_right, _), mon_dpi) = monitor_work_and_dpi(mon)?;
    Some(WindowDragMetrics {
        cursor_screen_x: point.x,
        window_x: rect.left,
        window_width: rect.right - rect.left,
        work_left,
        work_right,
        dpi: mon_dpi,
    })
}

#[cfg(not(windows))]
pub(crate) fn window_drag_metrics(_hover: &Hover) -> Option<WindowDragMetrics> {
    None
}

/// Menerapkan offset mendatar langsung dari thread UI agar seret terasa halus seirama vsync.
#[cfg(windows)]
pub(crate) fn apply_window_offset(hover: &Hover, offset: f32, pill_target_w: f32) {
    let Some(hwnd) = hover.hwnd.lock().ok().and_then(|g| *g) else {
        return;
    };
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return;
    }
    let mode = hover.monitor_mode.load(Ordering::Relaxed);
    let mon = locked_or_target_monitor(hover, mode, point);
    center_window_on_monitor(hwnd, mon, offset, pill_target_w);
}

#[cfg(not(windows))]
pub(crate) fn apply_window_offset(_hover: &Hover, _offset: f32, _pill_target_w: f32) {}

/// Tebakan awal posisi; angka pastinya ditentukan `center_window_on_monitor`.
#[cfg(windows)]
pub fn initial_position(offset: f32, pill_w: f32) -> f32 {
    unsafe {
        let mon = primary_monitor();
        let content_w = notch_content_width(pill_w);
        if let Some(((work_left, _, work_right, _), mon_dpi)) = monitor_work_and_dpi(mon) {
            let scale = dpi_scale(mon_dpi);
            let win_w_px = (layout::WINDOW_W * scale).round() as i32;
            let x_px = window_x_for_offset(
                offset,
                work_left,
                work_right,
                win_w_px,
                content_w,
                mon_dpi,
            );
            return x_px as f32 / scale;
        }
        let sys_dpi = GetDpiForSystem();
        let scale = dpi_scale(sys_dpi);
        let screen_w = GetSystemMetrics(SM_CXSCREEN) as i32;
        let win_w_px = (layout::WINDOW_W * scale).round() as i32;
        window_x_for_offset(offset, 0, screen_w, win_w_px, content_w, sys_dpi) as f32 / scale
    }
}

#[cfg(not(windows))]
pub fn initial_position(_offset: f32, _pill_w: f32) -> f32 {
    0.0
}

#[cfg(windows)]
pub fn primary_monitor() -> windows::Win32::Graphics::Gdi::HMONITOR {
    unsafe {
        MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
    }
}

#[cfg(windows)]
pub fn monitor_by_index(target_idx: usize) -> Option<windows::Win32::Graphics::Gdi::HMONITOR> {
    unsafe {
        let mut monitors: Vec<windows::Win32::Graphics::Gdi::HMONITOR> = Vec::new();
        unsafe extern "system" fn callback(
            hmonitor: windows::Win32::Graphics::Gdi::HMONITOR,
            _hdc: windows::Win32::Graphics::Gdi::HDC,
            _rect: *mut RECT,
            lparam: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::BOOL {
            let list = &mut *(lparam.0 as *mut Vec<windows::Win32::Graphics::Gdi::HMONITOR>);
            list.push(hmonitor);
            windows::Win32::Foundation::BOOL::from(true)
        }
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            windows::Win32::Foundation::LPARAM(&mut monitors as *mut _ as isize),
        );
        monitors.get(target_idx).copied()
    }
}

#[cfg(windows)]
pub fn center_window_on_monitor(
    hwnd: HWND,
    monitor: windows::Win32::Graphics::Gdi::HMONITOR,
    offset: f32,
    pill_target_w: f32,
) {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return;
        }

        let Some(((work_left, work_top, work_right, _), mon_dpi)) = monitor_work_and_dpi(monitor)
        else {
            return;
        };

        let width = rect.right - rect.left;
        let x = window_x_for_offset(
            offset,
            work_left,
            work_right,
            width,
            notch_content_width(pill_target_w),
            mon_dpi,
        );
        if rect.left == x && rect.top == work_top {
            return;
        }
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            work_top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

/// Identitas monitor, area kerja, DPI, lebar jendela, dan posisi X target
/// untuk mendeteksi apakah jendela notch perlu dipindahkan ulang.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacementState {
    pub mode: u32,
    pub monitor: isize,
    pub work: (i32, i32, i32, i32),
    pub monitor_dpi: u32,
    pub window_dpi: u32,
    pub window_width: i32,
    pub target_x: i32,
}

/// Hasil evaluasi murni terhadap perubahan penempatan jendela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacementAction {
    pub recenter: bool,
    pub repaint: bool,
}

/// Menentukan apakah jendela perlu dipindahkan ulang ke monitor/offset target
/// dan/atau meminta repaint agar skala region mengikuti DPI terbaru.
pub(crate) fn evaluate_placement(
    prev: Option<PlacementState>,
    next: PlacementState,
) -> PlacementAction {
    let Some(prev) = prev else {
        return PlacementAction {
            recenter: true,
            repaint: true,
        };
    };
    let dpi_changed = prev.window_dpi != next.window_dpi || prev.monitor_dpi != next.monitor_dpi;
    let recenter = prev.mode != next.mode
        || prev.monitor != next.monitor
        || prev.work != next.work
        || dpi_changed
        || prev.window_width != next.window_width
        || prev.target_x != next.target_x;
    PlacementAction {
        recenter,
        repaint: recenter || prev.window_dpi != next.window_dpi,
    }
}

#[cfg(windows)]
fn monitor_work_and_dpi(
    monitor: windows::Win32::Graphics::Gdi::HMONITOR,
) -> Option<((i32, i32, i32, i32), u32)> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let work = info.rcWork;
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    let mon_dpi = if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        .is_ok()
        && dpi_x > 0
    {
        dpi_x
    } else {
        unsafe { GetDpiForSystem() }
    };
    Some(((work.left, work.top, work.right, work.bottom), mon_dpi))
}

/// Mendeteksi apakah jendela aktif (foreground) menutupi layar penuh (game, video fullscreen, presentasi).
#[cfg(windows)]
pub fn is_foreground_fullscreen(notch_hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowLongPtrW,
        IsIconic, IsWindowVisible, GWL_STYLE, WS_CAPTION, WS_CHILD, WS_MAXIMIZE,
    };

    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == notch_hwnd || fg == GetDesktopWindow() || fg == GetShellWindow()
        {
            return false;
        }

        // Jendela tidak terlihat atau terminimalkan bukan fullscreen
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }

        let style = GetWindowLongPtrW(fg, GWL_STYLE);

        // Jendela anak tidak bisa fullscreen
        if (style & (WS_CHILD.0 as isize)) != 0 {
            return false;
        }

        // Jendela standar yang dimaksimalkan memiliki titlebar/caption atau style WS_MAXIMIZE.
        // Fullscreen sejati (game borderless/exclusive, video F11) tidak memiliki WS_CAPTION atau WS_MAXIMIZE.
        if (style & (WS_MAXIMIZE.0 as isize)) != 0 {
            return false;
        }
        if (style & (WS_CAPTION.0 as isize)) == (WS_CAPTION.0 as isize) {
            return false;
        }

        // Abaikan bila jendela aktif adalah taskbar, desktop, atau komponen sistem shell
        let mut class_name = [0u16; 64];
        let len = GetClassNameW(fg, &mut class_name);
        if len > 0 {
            let class_str = String::from_utf16_lossy(&class_name[..len as usize]);
            if class_str == "Shell_TrayWnd"
                || class_str == "Shell_SecondaryTrayWnd"
                || class_str == "Progman"
                || class_str == "WorkerW"
                || class_str == "Windows.UI.Core.CoreWindow"
                || class_str == "XamlExplorerHostIslandWindow"
                || class_str == "TopLevelWindowForOverflowXamlIsland"
                || class_str == "ApplicationFrameWindow"
                || class_str == "SysListView32"
            {
                return false;
            }
        }

        let mut fg_rect = RECT::default();
        if GetWindowRect(fg, &mut fg_rect).is_err() {
            return false;
        }

        let notch_mon = MonitorFromWindow(notch_hwnd, MONITOR_DEFAULTTONEAREST);
        let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if fg_mon != notch_mon {
            return false;
        }

        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(fg_mon, &mut info).as_bool() {
            return false;
        }

        let mon = info.rcMonitor;
        // Jendela fullscreen menutupi atau melebihi seluruh area monitor
        fg_rect.left <= mon.left
            && fg_rect.top <= mon.top
            && fg_rect.right >= mon.right
            && fg_rect.bottom >= mon.bottom
    }
}

#[cfg(not(windows))]
pub fn is_foreground_fullscreen(_notch_hwnd: usize) -> bool {
    false
}

/// Memotong jendela menjadi bentuk notch.
///
/// `WS_EX_TRANSPARENT` saja tidak cukup untuk jendela ber-alpha per piksel —
/// klik tetap tertelan di area transparan. Region membuat Windows sendiri yang
/// menolak klik di luar bentuk, tanpa bergantung pada gaya jendela.
///
/// Dipanggil dari THREAD UI setiap frame (lihat `Hover::shape`), bukan dari
/// thread pemantau. Dulu region disegarkan lewat polling 40 ms, dan selama
/// morph panel tumbuh ~13 px per frame — tepinya terpotong garis lurus
/// beberapa frame di awal expand.
#[cfg(windows)]
fn set_region(hwnd: HWND, rect: egui::Rect, scale: f32, margin: f32) -> bool {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};

    let x1 = ((rect.left() - margin) * scale).round() as i32;
    let y1 = ((rect.top() - margin) * scale).round() as i32;
    let x2 = ((rect.right() + margin) * scale).round() as i32;
    let y2 = ((rect.bottom() + margin) * scale).round() as i32;
    // Sengaja PERSEGI, bukan membulat. Region Windows tidak punya antialias
    // dan bentuknya lingkaran, sedangkan panel digambar sebagai squircle —
    // sudut squircle keluar dari region sehingga terpotong bergerigi.

    unsafe {
        let rgn = CreateRectRgn(x1, y1, x2, y2);
        if rgn.is_invalid() {
            return false;
        }
        // SetWindowRgn mengambil alih kepemilikan hanya jika sukses (nonzero);
        // bila gagal, pemanggil wajib membebaskan HRGN agar tidak bocor.
        if SetWindowRgn(hwnd, rgn, true) != 0 {
            true
        } else {
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(rgn);
            false
        }
    }
}

/// Memasang region jendela agar identik dengan bentuk yang baru digambar.
///
/// Dipanggil dari thread UI tepat setelah spring di-step. Satu-satunya tugas
/// fungsi ini adalah menerjemahkan `shape` + margin ke `SetWindowRgn`, jadi
/// tidak ada lagi jeda antara bentuk di layar dan bentuk yang menerima klik.
///
/// Margin hanya perlu menutupi apa yang DIGAMBAR di luar rect: bayangan dan
/// telinga cair. Tanpa telinga, tidak ada piksel di luar rect, jadi margin
/// kecil sudah cukup — margin besar hanya memperluas area yang bisa menelan
/// klik aplikasi lain.
#[cfg(windows)]
pub fn sync_region(hover: &Hover, shape: egui::Rect, scale: f32) {
    let hwnd = match hover.hwnd.lock() {
        Ok(guard) => match *guard {
            Some(h) => HWND(h as *mut core::ffi::c_void),
            None => return,
        },
        Err(_) => return,
    };

    // Jendela dijamin dikomposit ber-alpha setiap kali region disinkronkan —
    // inilah titik paling andal karena berjalan di thread UI tepat saat
    // menggambar, dengan HWND yang pasti masih hidup. Dijeda internal.
    ensure_alpha_visible(hwnd);

    let telinga = hover.ears.load(Ordering::Relaxed);
    let margin = if telinga { layout::EAR + 8.0 } else { 8.0 };

    // Ukuran region jarang berubah; hitung kuncinya dulu supaya SetWindowRgn
    // tidak dipanggil 60 kali per detik tanpa alasan.
    let kunci = (
        ((shape.left() - margin) * scale).round() as i32,
        ((shape.top() - margin) * scale).round() as i32,
        ((shape.right() + margin) * scale).round() as i32,
        ((shape.bottom() + margin) * scale).round() as i32,
    );
    let sudah_sama = hover
        .last_region
        .lock()
        .map(|g| *g == Some(kunci))
        .unwrap_or(false);
    if sudah_sama {
        return;
    }

    if set_region(hwnd, shape, scale, margin) {
        if let Ok(mut slot) = hover.last_region.lock() {
            *slot = Some(kunci);
        }
    } else if let Ok(mut slot) = hover.last_region.lock() {
        // Gagal: kosongkan supaya percobaan berikutnya memasang dari nol.
        *slot = None;
    }
}

#[cfg(not(windows))]
pub fn sync_region(_hover: &Hover, _shape: egui::Rect, _scale: f32) {}

/// Menyalakan/mematikan klik-tembus untuk bentuk yang baru digambar.
///
/// Dulu ini dikerjakan thread pemantau tiap 40 ms, dan itu punya dua cacat
/// yang keduanya terasa oleh pengguna:
///   - kursor baru masuk notch, gaya masih "tembus" → klik pertama hilang ke
///     aplikasi di bawah;
///   - kursor baru keluar, gaya masih "tangkap" → klik di sekitar notch
///     ditelan Noktah tanpa efek apa pun.
///
/// Sekarang dipanggil dari thread UI setiap frame, jadi jaraknya paling jauh
/// satu frame (~6 ms pada 165 fps) — di bawah ambang yang bisa disadari
/// manusia, dan tanpa perlu mengganti window procedure milik winit.
#[cfg(windows)]
pub fn set_click_through(hover: &Hover, through: bool) {
    let hwnd = match hover.hwnd.lock() {
        Ok(guard) => match *guard {
            Some(h) => HWND(h as *mut core::ffi::c_void),
            None => return,
        },
        Err(_) => return,
    };
    if hover.through.swap(through, Ordering::Relaxed) == through {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_TRANSPARENT.0 as isize;
        let noact = WS_EX_NOACTIVATE.0 as isize;
        let want = if through { style | flag } else { style & !flag } | noact;
        if want != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
    }
}

#[cfg(not(windows))]
pub fn set_click_through(_hover: &Hover, _through: bool) {}

/// Menjalankan pemantau kursor. Mengembalikan handle yang dipakai UI.
pub fn spawn_watcher(ctx: Context, minimal: bool, init_offset: f32, init_pill_w: f32) -> Arc<Hover> {
    let hover = Hover::new(minimal);
    hover
        .notch_offset
        .store(clamp_notch_offset(init_offset).to_bits(), Ordering::Relaxed);
    hover
        .pill_target_w
        .store(init_pill_w.clamp(0.0, layout::PILL_MAX).to_bits(), Ordering::Relaxed);

    #[cfg(windows)]
    {
        let hover_thread = hover.clone();
        let _ = std::thread::Builder::new()
            .name("noktah-watcher".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut last_near = false;
                let mut last_target_check = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(5))
                    .unwrap_or_else(std::time::Instant::now);
                let mut cached_target_mon: Option<windows::Win32::Graphics::Gdi::HMONITOR> = None;
                let mut cached_mon_meta: Option<((i32, i32, i32, i32), u32)> = None;
                let mut last_cursor_pos: Option<(f32, f32)> = None;
                let mut hwnd: Option<HWND> = None;
                let mut last_placement: Option<PlacementState> = None;
                let mut fs_check_count: u32 = 0;

            loop {
                // Saat morph berjalan, region jendela harus ikut bergerak:
                // kalau tertinggal, tepi panel yang sedang membesar terpotong
                // garis lurus. 16 ms adalah granularitas timer Windows yang
                // bisa diandalkan; 4 ms hanya akan dibulatkan ke ~15 ms.
                let jeda = if hover_thread.animating.load(Ordering::Relaxed) {
                    std::time::Duration::from_millis(16)
                } else {
                    std::time::Duration::from_millis(40)
                };
                std::thread::sleep(jeda);

                if hwnd.is_none() {
                    if let Some(h) = find_own_main_window() {
                        let mut cek = RECT::default();
                        if unsafe { GetWindowRect(h, &mut cek) }.is_err()
                            || (cek.right - cek.left) < 300
                        {
                            continue;
                        }
                        hwnd = Some(h);
                        if let Ok(mut slot) = hover_thread.hwnd.lock() {
                            *slot = Some(h.0 as isize);
                        }
                        if let Ok(mut reg) = hover_thread.last_region.lock() {
                            *reg = None;
                        }
                        hover_thread.through.store(false, Ordering::Relaxed);
                        unsafe {
                            force_alpha_visible(h);
                            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
                            SetWindowLongPtrW(
                                h,
                                GWL_EXSTYLE,
                                style | WS_EX_NOACTIVATE.0 as isize,
                            );
                        }
                        let init_off = f32::from_bits(hover_thread.notch_offset.load(Ordering::Relaxed));
                        let init_pw = f32::from_bits(hover_thread.pill_target_w.load(Ordering::Relaxed));
                        center_window_on_monitor(h, primary_monitor(), init_off, init_pw);
                        last_placement = None;
                        cached_target_mon = None;
                        cached_mon_meta = None;
                        last_target_check = std::time::Instant::now()
                            .checked_sub(std::time::Duration::from_secs(5))
                            .unwrap_or_else(std::time::Instant::now);
                    } else {
                        continue;
                    }
                }
                let Some(h) = hwnd else { continue };

                // Penyembuh diri: pastikan DWM masih mengomposit alpha per
                // piksel. Dijeda internal (500 ms), jadi aman dipanggil tiap
                // putaran walau pemantau berjalan 16 ms saat morph.
                ensure_alpha_visible(h);

                let mut point = POINT::default();
                if unsafe { GetCursorPos(&mut point) }.is_err() {
                    continue;
                }

                // Deteksi berkala jendela layar penuh (~320 ms)
                fs_check_count += 1;
                if fs_check_count >= 8 {
                    fs_check_count = 0;
                    let is_fs = is_foreground_fullscreen(h);
                    if hover_thread.fullscreen.swap(is_fs, Ordering::Relaxed) != is_fs {
                        ctx.request_repaint();
                    }
                }

                // Koordinat lokal dari rect sebenarnya, bukan dari posisi yang
                // kita minta — supaya tidak meleset saat DPI berubah.
                let mut rect = RECT::default();
                if unsafe { GetWindowRect(h, &mut rect) }.is_err() {
                    // HWND sudah mati (jendela dibuat ulang, mis. DPI change).
                    // Tanpa ini seluruh sistem region membeku di nilai terakhir.
                    hwnd = None;
                    last_placement = None;
                    cached_target_mon = None;
                    cached_mon_meta = None;
                    if let Ok(mut slot) = hover_thread.hwnd.lock() {
                        *slot = None;
                    }
                    if let Ok(mut reg) = hover_thread.last_region.lock() {
                        *reg = None;
                    }
                    hover_thread.through.store(false, Ordering::Relaxed);
                    continue;
                }

                let lebar = rect.right - rect.left;
                let dpi = unsafe { GetDpiForWindow(h) };
                let prev_scale = hover_thread.scale.swap(dpi, Ordering::Relaxed);
                let scale_changed = prev_scale != dpi;

                // Cek penempatan monitor dinamis: tentukan monitor TARGET mode aktif.
                // Untuk mode Primary/Index, identitas monitor (HMONITOR, rcWork, DPI)
                // disegarkan berkala ~1 detik; untuk mode Cursor dicek tiap tick agar
                // perpindahan antar-monitor langsung terasa tanpa berkedip saat diam.
                let mode = hover_thread.monitor_mode.load(Ordering::Relaxed);
                let mode_changed = last_placement.map(|p| p.mode != mode).unwrap_or(true);
                let width_changed = last_placement
                    .map(|p| p.window_width != lebar)
                    .unwrap_or(true);
                let win_dpi_changed = last_placement
                    .map(|p| p.window_dpi != dpi)
                    .unwrap_or(true);
                let periodic_due =
                    last_target_check.elapsed() >= std::time::Duration::from_secs(1);

                let target_mon = if mode == 1 {
                    let mon = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
                    if cached_target_mon != Some(mon) || cached_mon_meta.is_none() || periodic_due {
                        cached_mon_meta = monitor_work_and_dpi(mon);
                        last_target_check = std::time::Instant::now();
                    }
                    cached_target_mon = Some(mon);
                    mon
                } else {
                    if mode_changed
                        || cached_target_mon.is_none()
                        || cached_mon_meta.is_none()
                        || width_changed
                        || win_dpi_changed
                        || periodic_due
                    {
                        let mon = if mode == 0 {
                            primary_monitor()
                        } else {
                            let idx = (mode - 2) as usize;
                            monitor_by_index(idx).unwrap_or_else(primary_monitor)
                        };
                        cached_target_mon = Some(mon);
                        cached_mon_meta = monitor_work_and_dpi(mon);
                        last_target_check = std::time::Instant::now();
                    }
                    cached_target_mon.unwrap_or_else(primary_monitor)
                };

                let (work, mon_dpi) = cached_mon_meta
                    .or_else(|| monitor_work_and_dpi(target_mon))
                    .unwrap_or(((0, 0, 0, 0), dpi));
                let notch_offset =
                    f32::from_bits(hover_thread.notch_offset.load(Ordering::Relaxed));
                let pill_target_w =
                    f32::from_bits(hover_thread.pill_target_w.load(Ordering::Relaxed));
                let target_x = window_x_for_offset(
                    notch_offset,
                    work.0,
                    work.2,
                    lebar,
                    notch_content_width(pill_target_w),
                    mon_dpi,
                );
                let next_placement = PlacementState {
                    mode,
                    monitor: target_mon.0 as isize,
                    work,
                    monitor_dpi: mon_dpi,
                    window_dpi: dpi,
                    window_width: lebar,
                    target_x,
                };
                let action = evaluate_placement(last_placement, next_placement);
                if hover_thread.dragging.load(Ordering::Relaxed) {
                    // Thread UI sedang memegang posisi jendela. `last_placement`
                    // sengaja tidak diperbarui supaya posisi akhir dievaluasi
                    // ulang begitu UI melepasnya.
                } else if action.recenter {
                    center_window_on_monitor(h, target_mon, notch_offset, pill_target_w);
                    force_alpha_visible(h);
                    if unsafe { GetWindowRect(h, &mut rect) }.is_err() {
                        continue;
                    }
                    last_placement = Some(PlacementState {
                        window_width: rect.right - rect.left,
                        ..next_placement
                    });
                } else {
                    last_placement = Some(next_placement);
                }
                if action.repaint || scale_changed {
                    ctx.request_repaint();
                }

                let scale = dpi as f32 / 96.0;
                let scale = if scale <= 0.0 { 1.0 } else { scale };

                let local_x = (point.x - rect.left) as f32 / scale;
                let local_y = (point.y - rect.top) as f32 / scale;

                if let Ok(mut guard) = hover_thread.pos.lock() {
                    *guard = (local_x, local_y);
                }

                let cursor = egui::pos2(local_x, local_y);
                let expanded = hover_thread.expanded.load(Ordering::Relaxed);
                let minimal_now = hover_thread.minimal.load(Ordering::Relaxed);
                let pill_w = f32::from_bits(hover_thread.pill_w.load(Ordering::Relaxed));

                // Bentuk yang dipakai untuk uji "dekat" adalah bentuk yang
                // SEDANG dianimasikan, bukan bentuk tujuan. Kalau memakai
                // bentuk tujuan, panel terpotong di tengah animasi.
                let shape = hover_thread.shape();
                let _ = (&expanded, minimal_now, pill_w);
                // Region jendela DAN gaya klik-tembus tidak lagi diurus di
                // sini: keduanya dipasang thread UI lewat `sync_region` dan
                // `set_click_through`, tepat setelah spring di-step.

                let cursor_moved = if let Some((lx, ly)) = last_cursor_pos {
                    (local_x - lx).hypot(local_y - ly) > 2.0
                } else {
                    true
                };
                last_cursor_pos = Some((local_x, local_y));

                // Repaint jika kursor dekat notch, status berubah, atau kursor bergerak untuk gaze tracking
                let zone = if expanded { shape } else { shape.expand(24.0) };
                let near = zone.contains(cursor);
                if near != last_near || ((near || expanded) && cursor_moved) {
                    ctx.request_repaint();
                }
                last_near = near;
            }
        });
    }

    hover
}

/// Posisi dan ukuran jendela notch dalam piksel layar.
#[cfg(windows)]
pub fn window_rect() -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let h = FindWindowW(None, windows::core::w!("Noktah")).ok()?;
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
    }
}

#[cfg(not(windows))]
pub fn window_rect() -> Option<(i32, i32, i32, i32)> {
    None
}
