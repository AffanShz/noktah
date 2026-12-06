//! Jembatan ke SMTC (Global System Media Transport Controls).
//!
//! Berjalan di thread sendiri karena panggilan WinRT bersifat blocking.
//! Hasilnya dikirim lewat channel; UI tidak pernah menunggu.

use noktah_core::model::MediaState;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

#[cfg(windows)]
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as SmtcSession,
    GlobalSystemMediaTransportControlsSessionManager,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCandidate {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub duration_ms: i64,
    pub is_current: bool,
}

pub(crate) fn is_browser_source(source: &str) -> bool {
    let s = source.to_ascii_lowercase();
    [
        "chrome",
        "msedge",
        "edge",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "arc",
        "waterfox",
        "zen",
    ]
    .iter()
    .any(|b| s.contains(b))
}

pub(crate) fn is_dedicated_player(source: &str) -> bool {
    let s = source.to_ascii_lowercase();
    [
        "spotify",
        "applemusic",
        "music.ui",
        "zune",
        "tidal",
        "cider",
        "foobar2000",
        "musicbee",
        "aimp",
        "vlc",
        "potplayer",
        "mpv",
        "youtube music",
        "ytmd",
        "itunes",
        "deezer",
        "qobuz",
    ]
    .iter()
    .any(|p| s.contains(p))
}

/// Memilih sesi SMTC terbaik agar pemutar musik aktif (mis. Spotify) tidak direbut
/// tab browser yang memutar klip feed pendek tanpa artis (mis. Threads/X/ads).
pub(crate) fn select_best_session_index(
    candidates: &[SessionCandidate],
    last_source: &str,
) -> Option<usize> {
    let any_playing = candidates
        .iter()
        .any(|c| !c.title.trim().is_empty() && c.playing);

    let mut best: Option<(i32, usize)> = None;
    for (idx, c) in candidates.iter().enumerate() {
        if c.title.trim().is_empty() {
            continue;
        }
        let mut score: i32 = 0;
        if c.playing {
            score += 10_000;
        }
        if is_dedicated_player(&c.source) {
            score += 400;
        } else if !is_browser_source(&c.source) {
            score += 200;
        }
        let has_artist = !c.artist.trim().is_empty();
        if has_artist {
            score += 150;
        }
        if c.duration_ms > 0 && c.duration_ms < 25_000 && !has_artist {
            score -= 250;
        } else if c.duration_ms >= 30_000 {
            score += 50;
        }
        let is_sticky = !last_source.is_empty() && c.source.eq_ignore_ascii_case(last_source);
        if any_playing {
            if is_sticky && c.playing {
                score += 100;
            }
            if c.is_current {
                score += 10;
            }
        } else {
            if is_sticky {
                score += 300;
            }
            if c.is_current {
                score += 200;
            }
        }
        if best.map(|(b_score, _)| score > b_score).unwrap_or(true) {
            best = Some((score, idx));
        }
    }
    best.map(|(_, idx)| idx)
}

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
    let mut last_source = String::new();
    // Membuat manager SMTC setiap 250 ms itu mahal: tiap panggilan melakukan
    // aktivasi WinRT penuh. Dibuat sekali, dipakai ulang.
    let mut manager = Manager::RequestAsync().ok().and_then(|op| op.get().ok());
    let mut gagal = 0u32;
    let mut transient_empty = 0u32;

    let mut last_state: Option<MediaState> = None;

    loop {
        std::thread::sleep(Duration::from_millis(500));

        // Perintah dari UI dikerjakan lebih dulu supaya terasa responsif.
        loop {
            match rx.try_recv() {
                Ok(cmd) => {
                    unsafe { apply_cmd(&manager, &last_source, cmd) };
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }

        let (state_opt, has_any_sessions) = unsafe { read_best_state(manager.as_ref(), &last_source) };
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
            if has_any_sessions && !last_track.is_empty() && transient_empty < 3 {
                transient_empty += 1;
                continue;
            }
            transient_empty = 0;
            if !last_track.is_empty() || last_state.is_some() {
                let kosong = MediaState::default();
                if tx
                    .send(Update {
                        state: kosong,
                        art: None,
                        track_id: String::new(),
                    })
                    .is_err()
                {
                    return;
                }
                last_track.clear();
                last_source.clear();
                last_art_for.clear();
                last_state = None;
                ctx.request_repaint();
            }
            continue;
        };
        transient_empty = 0;

        let track_id = format!("{}|{}", state.title, state.artist);
        let art = if state.active && track_id != last_art_for {
            let decoded = unsafe { read_art(manager.as_ref(), &state.source) }
                .and_then(|bytes| decode_art_bytes(&bytes));
            if decoded.is_some() {
                last_art_for = track_id.clone();
            }
            decoded
        } else {
            None
        };

        let changed = last_state.as_ref() != Some(&state) || art.is_some();
        let is_playing = state.playing;
        last_source = state.source.clone();
        last_track = track_id.clone();
        if changed {
            last_state = Some(state.clone());
            if tx
                .send(Update {
                    state,
                    art,
                    track_id,
                })
                .is_err()
            {
                return;
            }
            ctx.request_repaint();
        } else if is_playing {
            ctx.request_repaint();
        }
    }
}

#[cfg(windows)]
unsafe fn find_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    preferred_source: &str,
) -> Option<SmtcSession> {
    if !preferred_source.is_empty() {
        if let Ok(sessions) = manager.GetSessions() {
            if let Ok(count) = sessions.Size() {
                for i in 0..count {
                    if let Ok(s) = sessions.GetAt(i) {
                        let src = s
                            .SourceAppUserModelId()
                            .map(|v| v.to_string_lossy())
                            .unwrap_or_default();
                        if src.eq_ignore_ascii_case(preferred_source) {
                            return Some(s);
                        }
                    }
                }
            }
        }
    }
    manager.GetCurrentSession().ok()
}

#[cfg(windows)]
unsafe fn apply_cmd(
    manager: &Option<GlobalSystemMediaTransportControlsSessionManager>,
    preferred_source: &str,
    cmd: Cmd,
) {
    let Some(manager) = manager else { return };
    let Some(session) = find_session(manager, preferred_source) else {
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
unsafe fn read_session_state(session: &SmtcSession) -> Option<MediaState> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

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
                unix_now_ticks().saturating_sub(updated).max(0)
            } else {
                0
            };

            let raw_pos = pos.saturating_add(elapsed);
            let clamped_pos = if end > 0 { raw_pos.clamp(0, end) } else { raw_pos.max(0) };
            (clamped_pos / 10_000, end.max(0) / 10_000)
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
unsafe fn read_best_state(
    manager: Option<&GlobalSystemMediaTransportControlsSessionManager>,
    last_source: &str,
) -> (Option<MediaState>, bool) {
    let Some(manager) = manager else {
        return (None, false);
    };

    let current_source = manager
        .GetCurrentSession()
        .ok()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let Ok(sessions) = manager.GetSessions() else {
        let state = manager
            .GetCurrentSession()
            .ok()
            .and_then(|s| read_session_state(&s));
        let active = state.as_ref().map(|s| s.active).unwrap_or(false);
        return (state, active);
    };

    let count = sessions.Size().unwrap_or(0);
    if count == 0 {
        return (None, false);
    }

    let mut states = Vec::with_capacity(count as usize);
    let mut candidates = Vec::with_capacity(count as usize);
    for i in 0..count {
        let Ok(session) = sessions.GetAt(i) else {
            continue;
        };
        let Some(st) = read_session_state(&session) else {
            continue;
        };
        candidates.push(SessionCandidate {
            source: st.source.clone(),
            title: st.title.clone(),
            artist: st.artist.clone(),
            playing: st.playing,
            duration_ms: st.duration_ms,
            is_current: !current_source.is_empty() && st.source.eq_ignore_ascii_case(&current_source),
        });
        states.push(st);
    }

    if let Some(best_idx) = select_best_session_index(&candidates, last_source) {
        return (Some(states.swap_remove(best_idx)), true);
    }

    (None, true)
}

#[cfg(windows)]
unsafe fn read_art(
    manager: Option<&GlobalSystemMediaTransportControlsSessionManager>,
    preferred_source: &str,
) -> Option<Vec<u8>> {
    use windows::Storage::Streams::DataReader;

    let manager = manager?;
    let session = find_session(manager, preferred_source)?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb = props.Thumbnail().ok()?;

    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size_u64 = stream.Size().ok()?;
    if size_u64 == 0 || size_u64 > 8 * 1024 * 1024 {
        return None;
    }
    let size = size_u64 as u32;

    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.get().ok()?;
    if loaded == 0 {
        return None;
    }

    let mut buffer = vec![0u8; loaded as usize];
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

    #[test]
    fn select_best_session_menjaga_spotify_dari_klip_browser_pendek() {
        let candidates = vec![
            SessionCandidate {
                source: "Spotify.exe".into(),
                title: "Sahabat Kecil".into(),
                artist: "Ipang Lazuardi".into(),
                playing: true,
                duration_ms: 240_000,
                is_current: false,
            },
            SessionCandidate {
                source: "Chrome".into(),
                title: "(4) Beranda • Threads".into(),
                artist: String::new(),
                playing: true,
                duration_ms: 6_710,
                is_current: true,
            },
        ];
        assert_eq!(select_best_session_index(&candidates, "Spotify.exe"), Some(0));
        assert_eq!(select_best_session_index(&candidates, ""), Some(0));
    }

    #[test]
    fn select_best_session_beralih_ke_browser_saat_pemutar_musik_dijeda() {
        let candidates = vec![
            SessionCandidate {
                source: "Spotify.exe".into(),
                title: "Sahabat Kecil".into(),
                artist: "Ipang Lazuardi".into(),
                playing: false,
                duration_ms: 240_000,
                is_current: false,
            },
            SessionCandidate {
                source: "Chrome".into(),
                title: "YouTube Song".into(),
                artist: "Channel".into(),
                playing: true,
                duration_ms: 195_000,
                is_current: true,
            },
        ];
        assert_eq!(select_best_session_index(&candidates, "Spotify.exe"), Some(1));
    }

    #[test]
    fn select_best_session_menahan_sesi_terakhir_saat_semua_dijeda() {
        let candidates = vec![
            SessionCandidate {
                source: "Spotify.exe".into(),
                title: "Sahabat Kecil".into(),
                artist: "Ipang Lazuardi".into(),
                playing: false,
                duration_ms: 240_000,
                is_current: false,
            },
            SessionCandidate {
                source: "Chrome".into(),
                title: "(4) Beranda • Threads".into(),
                artist: String::new(),
                playing: false,
                duration_ms: 6_710,
                is_current: true,
            },
        ];
        assert_eq!(select_best_session_index(&candidates, "Spotify.exe"), Some(0));
    }
}
