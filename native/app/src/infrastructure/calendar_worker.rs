//! Worker latar belakang untuk membaca dan mem-parse berkas kalender `.ics`.
//!
//! Memindahkan `std::fs::read_to_string` dan `noktah_core::calendar::parse_ics`
//! keluar dari UI thread agar path jaringan (UNC), cloud placeholder, atau berkas
//! besar tidak membekukan frame rendering.

use crate::infrastructure::{logger, store};
use eframe::egui;
use noktah_core::CalendarEvent;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Rentang jendela ekspansi event berulang terhadap `now_sec`:
/// 24 jam ke belakang (untuk event yang sedang berlangsung) dan 48 jam ke depan.
pub const CALENDAR_WINDOW_LOOKBACK_SEC: i64 = 86_400;
pub const CALENDAR_WINDOW_FORWARD_SEC: i64 = 172_800;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarReq {
    pub path: String,
    pub default_dir: Option<PathBuf>,
    /// Timestamp acuan (Unix epoch seconds UTC) untuk jendela ekspansi `RRULE`.
    pub now_sec: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalendarUpdate {
    pub path_key: String,
    pub events: Vec<CalendarEvent>,
    pub error: Option<String>,
}

pub struct CalendarHandle {
    pub tx: Sender<CalendarReq>,
    pub rx: Receiver<CalendarUpdate>,
    pub default_dir: Option<PathBuf>,
}

impl CalendarHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (tx, _) = channel();
        let (_, rx) = channel();
        Self {
            tx,
            rx,
            default_dir: None,
        }
    }
}

pub fn spawn(ctx: egui::Context) -> CalendarHandle {
    spawn_with_default_dir(ctx, None)
}

pub fn spawn_with_default_dir(
    ctx: egui::Context,
    default_dir: Option<PathBuf>,
) -> CalendarHandle {
    let (tx_req, rx_req) = channel::<CalendarReq>();
    let (tx_upd, rx_upd) = channel::<CalendarUpdate>();

    let _ = std::thread::Builder::new()
        .name("noktah-calendar".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            while let Ok(mut req) = rx_req.recv() {
                // Coalesce permintaan beruntun agar hanya path terbaru yang diproses.
                while let Ok(newer) = rx_req.try_recv() {
                    req = newer;
                }
                let upd = load_ics(&req);
                let _ = tx_upd.send(upd);
                ctx.request_repaint();
            }
        });

    CalendarHandle {
        tx: tx_req,
        rx: rx_upd,
        default_dir,
    }
}

pub(crate) fn load_ics(req: &CalendarReq) -> CalendarUpdate {
    load_ics_at(req, req.now_sec)
}

pub(crate) fn load_ics_at(req: &CalendarReq, now_sec: i64) -> CalendarUpdate {
    const MAX_ICS_BYTES: u64 = 5 * 1024 * 1024;
    let window_start = now_sec.saturating_sub(CALENDAR_WINDOW_LOOKBACK_SEC);
    let window_end = now_sec.saturating_add(CALENDAR_WINDOW_FORWARD_SEC);
    let trimmed = req.path.trim().to_string();
    if !trimmed.is_empty() {
        if let Ok(meta) = std::fs::metadata(&trimmed) {
            if meta.len() > MAX_ICS_BYTES {
                return CalendarUpdate {
                    path_key: trimmed,
                    events: Vec::new(),
                    error: Some("Calendar file exceeds 5 MB limit".into()),
                };
            }
        }
        match std::fs::read_to_string(&trimmed) {
            Ok(content) => CalendarUpdate {
                path_key: trimmed,
                events: noktah_core::calendar::parse_ics_in_window(
                    &content,
                    &chrono::Local,
                    window_start,
                    window_end,
                ),
                error: None,
            },
            Err(err) => {
                let msg = err.to_string();
                logger::warn(
                    "calendar",
                    &format!("Failed to read custom .ics '{}': {}", trimmed, msg),
                );
                CalendarUpdate {
                    path_key: trimmed,
                    events: Vec::new(),
                    error: Some(msg),
                }
            }
        }
    } else {
        let default_path = if let Some(ref dir) = req.default_dir {
            Some(dir.join("calendar.ics"))
        } else if cfg!(test) {
            None
        } else {
            std::env::var_os("APPDATA")
                .map(|appdata| PathBuf::from(appdata).join("Noktah").join("calendar.ics"))
                .or_else(|| Some(store::data_dir().join("calendar.ics")))
        };

        let events = default_path
            .and_then(|path| std::fs::read_to_string(&path).ok())
            .map(|content| {
                noktah_core::calendar::parse_ics_in_window(
                    &content,
                    &chrono::Local,
                    window_start,
                    window_end,
                )
            })
            .unwrap_or_default();

        CalendarUpdate {
            path_key: String::new(),
            events,
            error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_ics_memparse_berkas_valid_dan_laporkan_hilang() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_dir = std::env::temp_dir().join(format!(
            "noktah_cal_worker_test_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let valid_ics = tmp_dir.join("valid.ics");
        std::fs::write(
            &valid_ics,
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:w1\r\nSUMMARY:Worker Event\r\nDTSTART:20261127T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        )
        .unwrap();

        let ok_upd = load_ics(&CalendarReq {
            path: valid_ics.to_string_lossy().into_owned(),
            default_dir: Some(tmp_dir.clone()),
            now_sec: 1_795_773_600,
        });
        assert!(ok_upd.error.is_none());
        assert_eq!(ok_upd.events.len(), 1);
        assert_eq!(ok_upd.events[0].summary, "Worker Event");

        let missing_ics = tmp_dir.join("missing.ics");
        let err_upd = load_ics(&CalendarReq {
            path: missing_ics.to_string_lossy().into_owned(),
            default_dir: Some(tmp_dir.clone()),
            now_sec: 1_795_773_600,
        });
        assert!(err_upd.error.is_some());
        assert!(err_upd.events.is_empty());

        let rrule_ics = tmp_dir.join("rrule.ics");
        std::fs::write(
            &rrule_ics,
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:rw1\r\nSUMMARY:Daily Standup\r\nDTSTART:20261201T090000Z\r\nDTEND:20261201T093000Z\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        )
        .unwrap();
        let now_sec = chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let rrule_upd = load_ics_at(
            &CalendarReq {
                path: rrule_ics.to_string_lossy().into_owned(),
                default_dir: Some(tmp_dir.clone()),
                now_sec,
            },
            now_sec,
        );
        assert!(rrule_upd.error.is_none());
        // Window [Dec 9 12:00Z, Dec 12 12:00Z] includes Dec 10, Dec 11, Dec 12 at 09:00Z
        assert_eq!(rrule_upd.events.len(), 3);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
