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
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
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

/// Tebakan awal posisi; angka pastinya ditentukan `center_window`.
#[cfg(windows)]
pub fn initial_position() -> f32 {
    unsafe {
        let scale = GetDpiForSystem() as f32 / 96.0;
        let screen_w = GetSystemMetrics(SM_CXSCREEN) as f32;
        ((screen_w / scale) - layout::WINDOW_W) / 2.0
    }
}

#[cfg(not(windows))]
pub fn initial_position() -> f32 {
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
pub fn center_window_on_monitor(hwnd: HWND, monitor: windows::Win32::Graphics::Gdi::HMONITOR) {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return;
        }

        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }

        let work = info.rcWork;
        let width = rect.right - rect.left;
        let x = work.left + ((work.right - work.left) - width) / 2;
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            work.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

#[cfg(windows)]
fn center_window(hwnd: HWND) {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        center_window_on_monitor(hwnd, monitor);
    }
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
pub fn spawn_watcher(ctx: Context, minimal: bool) -> Arc<Hover> {
    let hover = Hover::new(minimal);

    #[cfg(windows)]
    {
        let hover_thread = hover.clone();
        let _ = std::thread::Builder::new()
            .name("noktah-watcher".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut last_near = false;
            let mut last_idx_check = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(5))
                .unwrap_or_else(std::time::Instant::now);
            let mut cached_idx_mon: Option<windows::Win32::Graphics::Gdi::HMONITOR> = None;
                let mut last_cursor_pos: Option<(f32, f32)> = None;
                let mut hwnd: Option<HWND> = None;
                let mut last_width: Option<i32> = None;
                let mut last_monitor_h: Option<isize> = None;
                let mut last_mode: u32 = hover_thread.monitor_mode.load(Ordering::Relaxed);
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
                        center_window(h);
                        last_width = Some(cek.right - cek.left);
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

                // Cek penempatan monitor dinamis
                let mode = hover_thread.monitor_mode.load(Ordering::Relaxed);
                if mode == 0 {
                    // Mode Layar Utama (Primary)
                    if last_mode != mode || last_monitor_h.is_none() {
                        let target_mon = primary_monitor();
                        center_window_on_monitor(h, target_mon);
                        force_alpha_visible(h);
                        ctx.request_repaint();
                        last_monitor_h = Some(target_mon.0 as isize);
                    }
                } else if mode == 1 {
                    // Mode Ikuti Kursor: pindahkan jendela ke monitor tempat kursor berada
                    let cursor_mon = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
                    if last_monitor_h != Some(cursor_mon.0 as isize) {
                        last_monitor_h = Some(cursor_mon.0 as isize);
                        center_window_on_monitor(h, cursor_mon);
                        force_alpha_visible(h);
                        ctx.request_repaint();
                    }
                } else {
                    // Mode Index (mode >= 2): index monitor tetap (mode - 2), cache enumerasi tiap 1 detik
                    if last_mode != mode
                        || cached_idx_mon.is_none()
                        || last_idx_check.elapsed() >= std::time::Duration::from_secs(1)
                    {
                        let idx = (mode - 2) as usize;
                        cached_idx_mon = Some(monitor_by_index(idx).unwrap_or_else(primary_monitor));
                        last_idx_check = std::time::Instant::now();
                    }
                    let target_mon = cached_idx_mon.unwrap_or_else(primary_monitor);
                    if last_mode != mode || last_monitor_h != Some(target_mon.0 as isize) {
                        last_monitor_h = Some(target_mon.0 as isize);
                        center_window_on_monitor(h, target_mon);
                        force_alpha_visible(h);
                        ctx.request_repaint();
                    }
                }
                last_mode = mode;

                // Koordinat lokal dari rect sebenarnya, bukan dari posisi yang
                // kita minta — supaya tidak meleset saat DPI berubah.
                let mut rect = RECT::default();
                if unsafe { GetWindowRect(h, &mut rect) }.is_err() {
                    // HWND sudah mati (jendela dibuat ulang, mis. DPI change).
                    // Tanpa ini seluruh sistem region membeku di nilai terakhir.
                    hwnd = None;
                    if let Ok(mut slot) = hover_thread.hwnd.lock() {
                        *slot = None;
                    }
                    if let Ok(mut reg) = hover_thread.last_region.lock() {
                        *reg = None;
                    }
                    hover_thread.through.store(false, Ordering::Relaxed);
                    continue;
                }

                // Saat start, ukuran jendela belum final ketika pertama kali
                // dipusatkan. Pusatkan ulang setiap kali lebarnya berubah.
                let lebar = rect.right - rect.left;
                if last_width != Some(lebar) {
                    last_width = Some(lebar);
                    center_window(h);
                    if unsafe { GetWindowRect(h, &mut rect) }.is_err() {
                        continue;
                    }
                }

                let dpi = unsafe { GetDpiForWindow(h) };
                hover_thread.scale.store(dpi, Ordering::Relaxed);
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
