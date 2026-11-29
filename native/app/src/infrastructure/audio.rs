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
    let flag = active.clone();
    let dev_flag = device_hud_enabled.clone();
    let dev_ctx = ctx.clone();

    let _ = std::thread::Builder::new()
        .name("noktah-audio".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            #[cfg(windows)]
            run(ctx, tx, flag);

            #[cfg(not(windows))]
            let _ = (ctx, tx, flag);
        });

    let _ = std::thread::Builder::new()
        .name("noktah-audio-dev".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            #[cfg(windows)]
            run_device_monitor(dev_ctx, dev_tx, dev_flag);

            #[cfg(not(windows))]
            let _ = (dev_ctx, dev_tx, dev_flag);
        });

    AudioHandle {
        rx,
        active,
        device_rx: dev_rx,
        device_hud_enabled,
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
fn run(ctx: egui::Context, tx: std::sync::mpsc::Sender<Bands>, active: Arc<AtomicBool>) {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return;
        };
        let Ok(client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
            return;
        };
        let Ok(format_ptr) = client.GetMixFormat() else {
            return;
        };

        let format: WAVEFORMATEX = *format_ptr;
        let sample_rate = format.nSamplesPerSec as f32;
        let channels = format.nChannels.max(1) as usize;
        let bits = format.wBitsPerSample as usize;

        // 200 ms buffer, tanpa periodicity (mode loopback mengabaikannya).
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
            return;
        }

        let Ok(capture) = client.GetService::<IAudioCaptureClient>() else {
            return;
        };
        if client.Start().is_err() {
            return;
        }

        let mut low = OnePole::new(150.0, sample_rate);
        let mut mid_low = OnePole::new(500.0, sample_rate);
        let mut mid_high = OnePole::new(2000.0, sample_rate);

        let mut halus = [0.0f32; 4];

        loop {
            // Tidak ada yang menampilkan equalizer: tidur panjang. Buffer
            // loopback menumpuk, jadi saat bangun isinya dibuang dulu —
            // lebih baik sepi sekejap daripada meledak dengan data lama.
            if !active.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1000));
                let _ = capture.GetNextPacketSize();
                continue;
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
                            mono += if bits == 32 {
                                let p = data as *const f32;
                                *p.add(idx)
                            } else {
                                let p = data as *const i16;
                                *p.add(idx) as f32 / 32768.0
                            };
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
                // RMS, lalu diskalakan agar terlihat; akar kuadrat membuat
                // perbedaan keras-pelan lebih terasa.
                let rms = (energi[k] / n).sqrt();
                let nilai = (rms * 9.0).clamp(0.0, 1.0);

                // Naik cepat, turun pelan — seperti meteran audio sungguhan.
                let lama = halus[k];
                halus[k] = if nilai > lama {
                    lama + (nilai - lama) * 0.65
                } else {
                    lama + (nilai - lama) * 0.18
                };
            }

            let _ = tx.send(halus);
            ctx.request_repaint();
        }

        let _ = client.Stop();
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
) {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut enumerator =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let mut last_id: Option<String> = None;

        loop {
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
