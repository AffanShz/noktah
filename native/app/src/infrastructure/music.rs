//! Jembatan ke SMTC (Global System Media Transport Controls).
//!
//! Berjalan di thread sendiri karena panggilan WinRT bersifat blocking.
//! Hasilnya dikirim lewat channel; UI tidak pernah menunggu.

use noktah_core::model::MediaState;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

#[cfg(windows)]
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;

pub enum Cmd {
    PlayPause,
    Next,
    Prev,
    Seek(i64),
}

#[derive(Clone)]
pub struct DecodedArt {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub dominant: Option<[u8; 3]>,
}

pub struct Update {
    pub state: MediaState,
    pub art: Option<DecodedArt>,
    /// Penanda lagu, supaya artwork hanya diambil sekali per lagu.
    pub track_id: String,
}

/// Dekode byte sampul SMTC, resize maksimal 256×256, dan ekstraksi warna dominan
/// di background worker agar UI thread tidak memblokir saat pergantian lagu.
pub fn decode_art_bytes(bytes: &[u8]) -> Option<DecodedArt> {
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(256, 256)
        .to_rgba8();
    let dominant = extract_vibrant_rgb(&img);
    let width = img.width() as usize;
    let height = img.height() as usize;
    Some(DecodedArt {
        width,
        height,
        rgba: img.into_raw(),
        dominant,
    })
}

/// Ekstraksi warna aksen paling hidup dari sampul album (Mochy-Music AlbumGradient).
pub fn extract_vibrant_rgb(img: &image::RgbaImage) -> Option<[u8; 3]> {
    let mut best_score = 0.0_f32;
    let mut best_color = None;

    for pixel in img.pixels().step_by(4) {
        let r = pixel[0] as f32 / 255.0;
        let g = pixel[1] as f32 / 255.0;
        let b = pixel[2] as f32 / 255.0;
        let a = pixel[3] as f32 / 255.0;
        if a < 0.6 {
            continue;
        }

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let v = max;
        let s = if max > 0.0 { delta / max } else { 0.0 };

        if v < 0.28 || s < 0.28 || v > 0.98 {
            continue;
        }

        let score = s * 1.8 + (v - 0.55).abs().mul_add(-0.6, 0.8);
        if score > best_score {
            best_score = score;
            best_color = Some([pixel[0], pixel[1], pixel[2]]);
        }
    }

    best_color
}

pub struct MusicHandle {
    pub rx: Receiver<Update>,
    pub tx: Sender<Cmd>,
}

impl MusicHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (_, rx) = channel();
        let (tx, _) = channel();
        Self { rx, tx }
    }
}

pub fn spawn(ctx: egui::Context) -> MusicHandle {
    let (tx_update, rx_update) = channel();
    let (tx_cmd, rx_cmd) = channel();

    let _ = std::thread::Builder::new()
        .name("noktah-smtc".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            #[cfg(windows)]
            run(ctx, tx_update, rx_cmd);

            #[cfg(not(windows))]
            {
                let _ = (ctx, tx_update, rx_cmd);
            }
        });

    MusicHandle {
        rx: rx_update,
        tx: tx_cmd,
    }
}

#[cfg(windows)]
fn run(ctx: egui::Context, tx: Sender<Update>, rx: Receiver<Cmd>) {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut last_track = String::new();
    let mut last_art_for = String::new();
    // Membuat manager SMTC setiap 250 ms itu mahal: tiap panggilan melakukan
    // aktivasi WinRT penuh. Dibuat sekali, dipakai ulang.
    let mut manager = Manager::RequestAsync().ok().and_then(|op| op.get().ok());
    let mut gagal = 0u32;

    loop {
        std::thread::sleep(Duration::from_millis(500));

        // Perintah dari UI dikerjakan lebih dulu supaya terasa responsif.
        while let Ok(cmd) = rx.try_recv() {
            // Perintah dan pembacaan memakai manager yang sama supaya objek
            // WinRT di bawahnya konsisten. Manager dibuat ulang otomatis saat
            // gagal 20x (lihat bawah).
            unsafe { apply_cmd(&manager, cmd) };
            ctx.request_repaint();
        }

        let state_opt = unsafe { read_state(manager.as_ref()) };
        if state_opt.is_none() {
            gagal += 1;
            if gagal >= 20 {
                gagal = 0;
                manager = Manager::RequestAsync().ok().and_then(|op| op.get().ok());
            }
        } else {
            gagal = 0;
        }

        let Some(state) = state_opt else {
            let kosong = MediaState::default();
            let _ = tx.send(Update {
                state: kosong,
                art: None,
                track_id: String::new(),
            });
            last_track.clear();
            ctx.request_repaint();
            continue;
        };

        let track_id = format!("{}|{}", state.title, state.artist);
        let art = if state.active && track_id != last_art_for {
            last_art_for = track_id.clone();
            unsafe { read_art(manager.as_ref()) }.and_then(|bytes| decode_art_bytes(&bytes))
        } else {
            None
        };

        let berubah = track_id != last_track;
        last_track = track_id.clone();

        let _ = tx.send(Update {
            state,
            art,
            track_id,
        });

        // Selalu minta repaint: posisi lagu bergerak terus.
        if berubah || true {
            ctx.request_repaint();
        }
    }
}

#[cfg(windows)]
unsafe fn apply_cmd(
    manager: &Option<GlobalSystemMediaTransportControlsSessionManager>,
    cmd: Cmd,
) {
    let Some(manager) = manager else { return };
    let Some(session) = manager.GetCurrentSession().ok() else {
        return;
    };

    match cmd {
        Cmd::PlayPause => {
            let _ = session.TryTogglePlayPauseAsync().and_then(|op| op.get());
        }
        Cmd::Next => {
            let _ = session.TrySkipNextAsync().and_then(|op| op.get());
        }
        Cmd::Prev => {
            let _ = session.TrySkipPreviousAsync().and_then(|op| op.get());
        }
        Cmd::Seek(ms) => {
            // `TryChangePlaybackPositionAsync` adalah operasi WinRT async:
            // tanpa `.get()` hasilnya di-queue dan bisa gugur sebelum sempat
            // berjalan. Menunggu hasil di sini membuat seek benar-benar
            // dieksekusi, dan memberi waktu ekstra bagi SMTC agar posisinya
            // berubah sebelum pembacaan berikutnya.
            let _ = session
                .TryChangePlaybackPositionAsync(ms * 10_000)
                .and_then(|op| op.get());
        }
    }
}

/// Waktu sekarang dalam satuan 100 ns sejak 1601, sama seperti `DateTime`.
#[cfg(windows)]
fn unix_now_ticks() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    const EPOCH_DIFF: i64 = 116_444_736_000_000_000;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    EPOCH_DIFF + (now.as_nanos() / 100) as i64
}

#[cfg(windows)]
unsafe fn read_state(
    manager: Option<&windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager>,
) -> Option<MediaState> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

    let manager = manager?;
    let session = manager.GetCurrentSession().ok()?;

    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    let artist = props
        .Artist()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let album = props
        .AlbumTitle()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map(|s| s == Status::Playing)
        .unwrap_or(false);

    // Posisi dari SMTC adalah nilai saat `LastUpdatedTime`, bukan saat ini.
    // Tanpa ekstrapolasi, lirik selalu tertinggal sejauh umur pembacaan itu.
    let (position_ms, duration_ms) = session
        .GetTimelineProperties()
        .map(|t| {
            let pos = t.Position().map(|v| v.Duration).unwrap_or(0);
            let end = t.EndTime().map(|v| v.Duration).unwrap_or(0);
            let updated = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);

            let elapsed = if playing && updated > 0 {
                (unix_now_ticks() - updated).max(0)
            } else {
                0
            };

            ((pos + elapsed) / 10_000, end / 10_000)
        })
        .unwrap_or((0, 0));

    let source = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    Some(MediaState {
        active: !title.is_empty(),
        title,
        artist,
        album,
        source,
        playing,
        position_ms,
        duration_ms,
    })
}

#[cfg(windows)]
unsafe fn read_art(
    manager: Option<&windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager>,
) -> Option<Vec<u8>> {
    use windows::Storage::Streams::DataReader;

    let manager = manager?;
    let session = manager.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb = props.Thumbnail().ok()?;

    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }

    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.get().ok()?;

    let mut buffer = vec![0u8; size as usize];
    reader.ReadBytes(&mut buffer).ok()?;
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_art_bytes_mengekstrak_rgba_dan_warna_dominan() {
        let mut img = image::RgbaImage::new(400, 400);
        for px in img.pixels_mut() {
            *px = image::Rgba([0x20, 0x90, 0xE0, 0xFF]);
        }
        let mut png_bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut png_bytes, image::ImageFormat::Png)
            .unwrap();

        let decoded = decode_art_bytes(&png_bytes.into_inner()).expect("PNG harus terdekode");
        assert!(decoded.width <= 256 && decoded.height <= 256);
        assert_eq!(decoded.rgba.len(), decoded.width * decoded.height * 4);
        assert_eq!(decoded.dominant, Some([0x20, 0x90, 0xE0]));
    }
}
