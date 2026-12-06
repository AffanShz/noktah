//! Visualizer yang benar-benar mengikuti suara.
//!
//! Membaca output audio sistem lewat WASAPI loopback, lalu menghitung energi
//! empat pita dengan filter satu kutub. Tidak ada FFT — untuk empat balok,
//! pemisahan kasar sudah cukup dan jauh lebih murah.
//!
//! Kalau perangkat audio tidak bisa dibuka (tidak ada output, atau loopback
//! tidak didukung), UI kembali memakai animasi sinus.
//!
//! Thread ini hanya hidup saat equalizer benar-benar terlihat. Sebelumnya ia
//! membaca audio sistem 35 kali per detik terus-menerus — terukur ~35% satu
//! core saat aplikasi diam, dan itu langsung memangsa anggaran frame morph.
//! Sekarang UI menyalakannya hanya ketika baris minimized sedang tampil.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// Energi empat pita, masing-masing 0.0–1.0.
pub type Bands = [f32; 4];

/// Pegangan ke thread visualizer dan pemantau perangkat audio.
pub struct AudioHandle {
    pub rx: Receiver<Bands>,
    /// true = UI sedang menampilkan equalizer. Thread tidur panjang saat false.
    pub active: Arc<AtomicBool>,
    /// Perubahan ID perangkat output default dari thread COM MTA latar belakang.
    pub device_rx: Receiver<String>,
    /// true = HUD pergantian perangkat audio aktif.
    pub device_hud_enabled: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Drop for AudioHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl AudioHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (_, rx) = channel();
        let (_, device_rx) = channel();
        Self {
            rx,
            active: Arc::new(AtomicBool::new(false)),
            device_rx,
            device_hud_enabled: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Dipanggil setiap frame dari UI.
    pub fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
    }

    /// Sinkronkan status saklar HUD perangkat audio tanpa menyentuh COM di UI thread.
    pub fn set_device_hud_enabled(&self, on: bool) {
        self.device_hud_enabled.store(on, Ordering::Relaxed);
    }
}

pub fn spawn(ctx: egui::Context) -> AudioHandle {
    let (tx, rx) = channel::<Bands>();
    let (dev_tx, dev_rx) = channel::<String>();
    let active = Arc::new(AtomicBool::new(false));
    let device_hud_enabled = Arc::new(AtomicBool::new(true));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = active.clone();
    let stop_audio = stop.clone();
    let dev_flag = device_hud_enabled.clone();
    let stop_dev = stop.clone();
    let dev_ctx = ctx.clone();

    let _ = std::thread::Builder::new()
        .name("noktah-audio".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            #[cfg(windows)]
            run(ctx, tx, flag, stop_audio);

            #[cfg(not(windows))]
            let _ = (ctx, tx, flag, stop_audio);
        });

    let _ = std::thread::Builder::new()
        .name("noktah-audio-dev".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            #[cfg(windows)]
            run_device_monitor(dev_ctx, dev_tx, dev_flag, stop_dev);

            #[cfg(not(windows))]
            let _ = (dev_ctx, dev_tx, dev_flag, stop_dev);
        });

    AudioHandle {
        rx,
        active,
        device_rx: dev_rx,
        device_hud_enabled,
        stop,
    }
}

/// Filter satu kutub: cukup untuk memisahkan pita tanpa FFT.
#[cfg(windows)]
struct OnePole {
    y: f32,
    a: f32,
}

#[cfg(windows)]
impl OnePole {
    fn new(cutoff: f32, sample_rate: f32) -> Self {
        let a = 1.0 - (-2.0 * std::f32::consts::PI * cutoff / sample_rate).exp();
        Self { y: 0.0, a }
    }

    fn step(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

#[cfg(windows)]
struct CoTaskFormat(*mut windows::Win32::Media::Audio::WAVEFORMATEX);

#[cfg(windows)]
impl Drop for CoTaskFormat {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows::Win32::System::Com::CoTaskMemFree(Some(
                    self.0 as *const core::ffi::c_void,
                ));
            }
        }
    }
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum SampleFmt {
    Float32,
    Pcm32,
    Pcm24,
    Pcm16,
    Pcm8,
    Unsupported,
}

#[cfg(windows)]
unsafe fn detect_sample_fmt(format_ptr: *const windows::Win32::Media::Audio::WAVEFORMATEX) -> SampleFmt {
    const WAVE_FORMAT_PCM: u16 = 1;
    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
    const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

    let fmt = std::ptr::read_unaligned(format_ptr);
    let bits = fmt.wBitsPerSample;
    let tag = fmt.wFormatTag;

    let is_float = if tag == WAVE_FORMAT_IEEE_FLOAT {
        true
    } else if tag == WAVE_FORMAT_EXTENSIBLE && fmt.cbSize >= 22 {
        // Offset SubFormat.Data1 pada WAVEFORMATEXTENSIBLE: sizeof(WAVEFORMATEX)=18 + Samples(2) + dwChannelMask(4) = 24
        let subformat_data1 = std::ptr::read_unaligned((format_ptr as *const u8).add(24) as *const u32);
        subformat_data1 == 3
    } else {
        false
    };

    let is_pcm = if tag == WAVE_FORMAT_PCM {
        true
    } else if tag == WAVE_FORMAT_EXTENSIBLE && fmt.cbSize >= 22 {
        let subformat_data1 = std::ptr::read_unaligned((format_ptr as *const u8).add(24) as *const u32);
        subformat_data1 == 1
    } else {
        false
    };

    if is_float && bits == 32 {
        SampleFmt::Float32
    } else if is_pcm {
        match bits {
            32 => SampleFmt::Pcm32,
            24 => SampleFmt::Pcm24,
            16 => SampleFmt::Pcm16,
            8 => SampleFmt::Pcm8,
            _ => SampleFmt::Unsupported,
        }
    } else {
        SampleFmt::Unsupported
    }
}

#[cfg(windows)]
fn run(
    ctx: egui::Context,
    tx: std::sync::mpsc::Sender<Bands>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();

        while !stop.load(Ordering::Relaxed) {
            // Tunggu sampai equalizer benar-benar aktif sebelum membuka endpoint audio.
            if !active.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }

            let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            let Ok(client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            let Ok(format_ptr) = client.GetMixFormat() else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            let _format_guard = CoTaskFormat(format_ptr);

            let format = std::ptr::read_unaligned(format_ptr);
            let sample_rate = if format.nSamplesPerSec > 0 {
                format.nSamplesPerSec as f32
            } else {
                48_000.0
            };
            let channels = format.nChannels.max(1) as usize;
            let bytes_per_sample = (format.wBitsPerSample as usize / 8).max(1);
            let sample_fmt = detect_sample_fmt(format_ptr);

            if client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    2_000_000,
                    0,
                    format_ptr,
                    None,
                )
                .is_err()
            {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }

            let Ok(capture) = client.GetService::<IAudioCaptureClient>() else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            if client.Start().is_err() {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }

            let mut low = OnePole::new(150.0, sample_rate);
            let mut mid_low = OnePole::new(500.0, sample_rate);
            let mut mid_high = OnePole::new(2000.0, sample_rate);

            let mut halus = [0.0f32; 4];
            let mut started = true;

            while !stop.load(Ordering::Relaxed) {
                if !active.load(Ordering::Relaxed) {
                    if started {
                        let _ = client.Stop();
                        let _ = client.Reset();
                        started = false;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
                if !started {
                    if client.Start().is_err() {
                        break;
                    }
                    started = true;
                }

                std::thread::sleep(Duration::from_millis(28));

                let mut jumlah_paket = match capture.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(_) => break,
                };

                let mut energi = [0.0f32; 4];
                let mut sampel = 0u32;

                while jumlah_paket > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    let mut pos = 0u64;
                    let mut qpc = 0u64;

                    if capture
                        .GetBuffer(
                            &mut data,
                            &mut frames,
                            &mut flags,
                            Some(&mut pos as *mut u64),
                            Some(&mut qpc as *mut u64),
                        )
                        .is_err()
                    {
                        break;
                    }

                    // AUDCLNT_BUFFERFLAGS_SILENT = 0x2
                    if flags & 0x2 == 0 && !data.is_null() && frames > 0 {
                        let total = frames as usize * channels;

                        for i in 0..frames as usize {
                            let mut mono = 0.0f32;
                            for c in 0..channels {
                                let idx = i * channels + c;
                                if idx >= total {
                                    break;
                                }
                                let p = data.add(idx * bytes_per_sample);
                                let s = match sample_fmt {
                                    SampleFmt::Float32 => {
                                        let v = std::ptr::read_unaligned(p as *const f32);
                                        if v.is_finite() { v } else { 0.0 }
                                    }
                                    SampleFmt::Pcm32 => {
                                        std::ptr::read_unaligned(p as *const i32) as f32 / 2_147_483_648.0
                                    }
                                    SampleFmt::Pcm24 => {
                                        let b0 = *p as i32;
                                        let b1 = *p.add(1) as i32;
                                        let b2 = *p.add(2) as i8 as i32;
                                        ((b2 << 16) | (b1 << 8) | b0) as f32 / 8_388_608.0
                                    }
                                    SampleFmt::Pcm16 => {
                                        std::ptr::read_unaligned(p as *const i16) as f32 / 32_768.0
                                    }
                                    SampleFmt::Pcm8 => (*p as f32 - 128.0) / 128.0,
                                    SampleFmt::Unsupported => 0.0,
                                };
                                mono += s;
                            }
                            mono /= channels as f32;

                            let b0 = low.step(mono);
                            let b1_full = mid_low.step(mono);
                            let b2_full = mid_high.step(mono);

                            let bands = [b0, b1_full - b0, b2_full - b1_full, mono - b2_full];
                            for k in 0..4 {
                                energi[k] += bands[k] * bands[k];
                            }
                            sampel += 1;
                        }
                    }

                    let _ = capture.ReleaseBuffer(frames);
                    jumlah_paket = match capture.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(_) => break,
                    };
                }

                let n = sampel.max(1) as f32;
                for k in 0..4 {
                    let rms = (energi[k] / n).sqrt();
                    let nilai = (rms * 9.0).clamp(0.0, 1.0);
                    let lama = halus[k];
                    halus[k] = if nilai > lama {
                        lama + (nilai - lama) * 0.65
                    } else {
                        lama + (nilai - lama) * 0.18
                    };
                }

                if tx.send(halus).is_err() {
                    let _ = client.Stop();
                    if com_ok {
                        CoUninitialize();
                    }
                    return;
                }
                ctx.request_repaint();
            }

            let _ = client.Stop();
            if !stop.load(Ordering::Relaxed) {
                // Kemungkinan endpoint audio berganti (headset dicolok/dicabut) — re-init endpoint baru.
                std::thread::sleep(Duration::from_millis(500));
            }
        }

        if com_ok {
            CoUninitialize();
        }
    }
}

#[cfg(windows)]
unsafe fn read_device_id_from_enumerator(
    enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
) -> Option<String> {
    use windows::Win32::Media::Audio::{eConsole, eRender};
    use windows::Win32::System::Com::CoTaskMemFree;

    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
    let id_pwstr = device.GetId().ok()?;
    let id = id_pwstr.to_string().ok();
    CoTaskMemFree(Some(id_pwstr.0 as *const core::ffi::c_void));
    id
}

#[cfg(windows)]
fn run_device_monitor(
    ctx: egui::Context,
    tx: std::sync::mpsc::Sender<String>,
    enabled: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let mut enumerator =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let mut last_id: Option<String> = None;

        while !stop.load(Ordering::Relaxed) {
            if !enabled.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }

            if enumerator.is_none() {
                enumerator =
                    CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .ok();
            }

            if let Some(ref enum_ref) = enumerator {
                if let Some(cur_id) = read_device_id_from_enumerator(enum_ref) {
                    if last_id.as_deref() != Some(cur_id.as_str()) {
                        last_id = Some(cur_id.clone());
                        if tx.send(cur_id).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                } else {
                    enumerator = None;
                }
            }

            std::thread::sleep(Duration::from_secs(3));
        }

        if com_ok {
            CoUninitialize();
        }
    }
}

/// Mendapatkan ID perangkat output audio default saat ini untuk mendeteksi perubahan headset/speaker.
#[cfg(windows)]
#[allow(dead_code)]
pub fn get_default_render_device_id() -> Option<String> {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        read_device_id_from_enumerator(&enumerator)
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn get_default_render_device_id() -> Option<String> {
    None
}
