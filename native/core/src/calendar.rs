//! Parser dan model data kalender lokal (.ics / RFC 5545).
//!
//! Dirancang fail-safe dan murni Rust tanpa ketergantungan GUI, menggunakan `chrono`
//! dan `chrono-tz` untuk resolusi zona waktu IANA (`TZID`) dan tanggal all-day lokal,
//! agar dapat mengimpor agenda lokal dari berkas kalender Outlook, Google Calendar export,
//! Thunderbird, maupun Apple Calendar tanpa telemetri atau OAuth cloud.

use crate::i18n;
use crate::settings::Lang;
use chrono::{LocalResult, NaiveDate, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};

/// Agenda atau rapat dari berkas kalender .ics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub uid: String,
    pub summary: String,
    pub description: Option<String>,
    pub location: Option<String>,
    /// Waktu mulai dalam Unix epoch seconds (UTC).
    pub start_timestamp: i64,
    /// Waktu selesai dalam Unix epoch seconds (UTC), jika tersedia.
    pub end_timestamp: Option<i64>,
    /// Apakah acara ini berlaku sepanjang hari (all-day).
    pub all_day: bool,
}

impl CalendarEvent {
    /// Apakah acara sedang berlangsung pada detik `now_sec`.
    pub fn is_ongoing(&self, now_sec: i64) -> bool {
        if let Some(end) = self.end_timestamp {
            now_sec >= self.start_timestamp && now_sec < end
        } else if self.all_day {
            now_sec >= self.start_timestamp
                && now_sec < self.start_timestamp.saturating_add(86_400)
        } else {
            // Jika tidak ada end, asumsikan durasi 30 menit
            now_sec >= self.start_timestamp && now_sec < self.start_timestamp.saturating_add(1800)
        }
    }

    /// Apakah acara masih di masa depan terhadap detik `now_sec`.
    pub fn is_future(&self, now_sec: i64) -> bool {
        self.start_timestamp > now_sec
    }

    /// Format teks ringkas status waktu (mis. "15 mnt lagi", "Sedang berlangsung", "in 1 hour").
    pub fn relative_time_label(&self, now_sec: i64, lang: Lang) -> String {
        if self.is_ongoing(now_sec) {
            return i18n::t(lang, "calendar.ongoing").to_string();
        }

        let selisih = self.start_timestamp.saturating_sub(now_sec);
        if selisih < 0 {
            return i18n::t(lang, "calendar.ended").to_string();
        }

        let menit = selisih / 60;
        let jam = menit / 60;

        if menit < 60 {
            let m = menit.max(1);
            match lang {
                Lang::Id => format!("{m} mnt lagi"),
                Lang::En => format!("in {m} min"),
            }
        } else if jam < 24 {
            let sisa_menit = menit % 60;
            if sisa_menit > 0 {
                match lang {
                    Lang::Id => format!("{jam}j {sisa_menit}m lagi"),
                    Lang::En => format!("in {jam}h {sisa_menit}m"),
                }
            } else {
                match lang {
                    Lang::Id => format!("{jam} jam lagi"),
                    Lang::En => {
                        if jam == 1 {
                            "in 1 hour".into()
                        } else {
                            format!("in {jam} hours")
                        }
                    }
                }
            }
        } else {
            let hari = jam / 24;
            match lang {
                Lang::Id => format!("{hari} hari lagi"),
                Lang::En => {
                    if hari == 1 {
                        "in 1 day".into()
                    } else {
                        format!("in {hari} days")
                    }
                }
            }
        }
    }
}

/// Menyatukan baris-baris terlipat (RFC 5545 unfolding).
/// Baris lanjutan yang diawali spasi (' ') atau tab ('\t') digabungkan ke baris sebelumnya.
fn unfold_lines(raw: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed_cr = line.trim_end_matches('\r');
        if (trimmed_cr.starts_with(' ') || trimmed_cr.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(&trimmed_cr[1..]);
            }
        } else if !trimmed_cr.is_empty() {
            lines.push(trimmed_cr.to_string());
        }
    }
    lines
}

/// Hasil parsing nilai tanggal-waktu iCalendar beserta parameternya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedDateTime {
    /// Berhasil di-parse menjadi `(unix_timestamp_utc, is_all_day)`.
    Valid(i64, bool),
    /// Parameter `TZID` ada, tetapi tidak dikenali oleh basis data zona waktu IANA.
    UnknownTimezone,
    /// Format tanggal/waktu tidak valid.
    Invalid,
}

#[derive(Debug, Default)]
struct DtParams<'a> {
    tzid: Option<&'a str>,
    is_date: bool,
}

/// Memecah daftar parameter RFC 5545 pada `;` sambil mengabaikan `;` di dalam tanda kutip.
fn split_ics_params(params: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut start = 0usize;
    for (idx, ch) in params.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                let seg = params[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = params[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn parse_dt_params(params: &str) -> DtParams<'_> {
    let mut out = DtParams::default();
    for seg in split_ics_params(params) {
        let Some((name, raw_val)) = seg.split_once('=') else {
            continue;
        };
        let key = name.trim();
        let trimmed_val = raw_val.trim();
        let val = trimmed_val
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(trimmed_val)
            .trim();
        if key.eq_ignore_ascii_case("TZID") {
            if !val.is_empty() {
                out.tzid = Some(val);
            }
        } else if key.eq_ignore_ascii_case("VALUE") && val.eq_ignore_ascii_case("DATE") {
            out.is_date = true;
        }
    }
    out
}

fn parse_date_yyyymmdd(clean: &str) -> Option<NaiveDate> {
    if clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_digit()) {
        let year: i32 = clean[0..4].parse().ok()?;
        let month: u32 = clean[4..6].parse().ok()?;
        let day: u32 = clean[6..8].parse().ok()?;
        return NaiveDate::from_ymd_opt(year, month, day);
    }
    None
}

/// Mengubah waktu lokal naive menjadi Unix epoch seconds di zona `tz`.
/// - `Single` langsung digunakan.
/// - `Ambiguous` (DST fall-back) memilih kemunculan paling awal.
/// - `None` (DST spring-forward gap) melangkah maju per menit hingga +180 menit
///   ke instan valid pertama secara deterministik.
fn resolve_naive_in_tz<Tz: TimeZone>(tz: &Tz, ndt: NaiveDateTime) -> Option<i64> {
    match tz.from_local_datetime(&ndt) {
        LocalResult::Single(dt) => Some(dt.timestamp()),
        LocalResult::Ambiguous(early, _) => Some(early.timestamp()),
        LocalResult::None => {
            for offset_min in 1..=180i64 {
                let candidate = ndt.checked_add_signed(chrono::Duration::minutes(offset_min))?;
                match tz.from_local_datetime(&candidate) {
                    LocalResult::Single(dt) => return Some(dt.timestamp()),
                    LocalResult::Ambiguous(early, _) => return Some(early.timestamp()),
                    LocalResult::None => continue,
                }
            }
            None
        }
    }
}

/// Parse tanggal-waktu iCalendar beserta string parameternya (mis. `TZID="Asia/Tokyo"`, `VALUE=DATE`).
///
/// Prioritas resolusi untuk `YYYYMMDDTHHMMSS`:
/// 1. Akhiran `Z` -> UTC (walaupun baris malformed juga menyertakan `TZID`).
/// 2. `TZID` ada -> resolusi melalui `chrono_tz::Tz`; jika tidak dikenal, mengembalikan
///    `ParsedDateTime::UnknownTimezone` tanpa fallback diam-diam ke `local_tz`.
/// 3. Tanpa `Z` dan tanpa `TZID` (floating) -> resolusi di `local_tz`.
///
/// Untuk tanggal saja (`YYYYMMDD` atau `VALUE=DATE`), selalu dihitung sebagai `00:00:00` di `local_tz`.
pub fn parse_ics_datetime_with_params<Tz: TimeZone>(
    val: &str,
    params: &str,
    local_tz: &Tz,
) -> ParsedDateTime {
    let clean = val.trim();
    let dt_params = parse_dt_params(params);

    // Format tanggal saja (all-day): YYYYMMDD (8 digit ASCII)
    if let Some(nd) = parse_date_yyyymmdd(clean) {
        let Some(ndt) = nd.and_hms_opt(0, 0, 0) else {
            return ParsedDateTime::Invalid;
        };
        return match resolve_naive_in_tz(local_tz, ndt) {
            Some(ts) => ParsedDateTime::Valid(ts, true),
            None => ParsedDateTime::Invalid,
        };
    }

    if dt_params.is_date {
        return ParsedDateTime::Invalid;
    }

    // Format tanggal-waktu: YYYYMMDDTHHMMSS atau YYYYMMDDTHHMMSSZ
    let is_utc = clean.ends_with('Z');
    let s = clean.strip_suffix('Z').unwrap_or(clean);
    if s.len() == 15
        && s.bytes()
            .enumerate()
            .all(|(i, b)| if i == 8 { b == b'T' } else { b.is_ascii_digit() })
    {
        let (Ok(y), Ok(m), Ok(d), Ok(h), Ok(min), Ok(sec)) = (
            s[0..4].parse::<i32>(),
            s[4..6].parse::<u32>(),
            s[6..8].parse::<u32>(),
            s[9..11].parse::<u32>(),
            s[11..13].parse::<u32>(),
            s[13..15].parse::<u32>(),
        ) else {
            return ParsedDateTime::Invalid;
        };

        let Some(nd) = NaiveDate::from_ymd_opt(y, m, d) else {
            return ParsedDateTime::Invalid;
        };
        let Some(ndt) = nd.and_hms_opt(h, min, sec) else {
            return ParsedDateTime::Invalid;
        };

        if is_utc {
            let dt = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(ndt, chrono::Utc);
            return ParsedDateTime::Valid(dt.timestamp(), false);
        }

        if let Some(tzid) = dt_params.tzid {
            let Ok(tz) = tzid.parse::<chrono_tz::Tz>() else {
                return ParsedDateTime::UnknownTimezone;
            };
            return match resolve_naive_in_tz(&tz, ndt) {
                Some(ts) => ParsedDateTime::Valid(ts, false),
                None => ParsedDateTime::Invalid,
            };
        }

        return match resolve_naive_in_tz(local_tz, ndt) {
            Some(ts) => ParsedDateTime::Valid(ts, false),
            None => ParsedDateTime::Invalid,
        };
    }

    ParsedDateTime::Invalid
}

/// Parse tanggal-waktu iCalendar string (mis. "20261119T140000Z", "20261119T140000", "20261119")
/// ke Unix epoch seconds menggunakan zona waktu lokal perangkat. Fail-safe tanpa panic.
pub fn parse_ics_datetime(val: &str) -> Option<(i64, bool)> {
    match parse_ics_datetime_with_params(val, "", &chrono::Local) {
        ParsedDateTime::Valid(ts, all_day) => Some((ts, all_day)),
        ParsedDateTime::UnknownTimezone | ParsedDateTime::Invalid => None,
    }
}

/// Menghapus escape character standar .ics (\n, \N, \,, \;, \\) dalam satu pass.
fn unescape_ics_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse isi berkas kalender .ics menjadi daftar `CalendarEvent` menggunakan zona waktu lokal perangkat.
pub fn parse_ics(content: &str) -> Vec<CalendarEvent> {
    parse_ics_with_tz(content, &chrono::Local)
}

/// Parse isi berkas kalender .ics menjadi daftar `CalendarEvent` dengan zona waktu lokal eksplisit
/// (untuk resolusi `VALUE=DATE`, waktu floating, dan pengujian deterministik).
pub fn parse_ics_with_tz<Tz: TimeZone>(content: &str, local_tz: &Tz) -> Vec<CalendarEvent> {
    let lines = unfold_lines(content);
    let mut events = Vec::new();

    let mut in_event = false;
    let mut valarm_depth = 0usize;
    let mut uid = String::new();
    let mut summary = String::new();
    let mut description: Option<String> = None;
    let mut location: Option<String> = None;
    let mut start_ts: Option<i64> = None;
    let mut start_date: Option<NaiveDate> = None;
    let mut end_ts: Option<i64> = None;
    let mut all_day = false;
    let mut status_cancelled = false;
    let mut skip_unknown_tz = false;

    for line in lines {
        let line_trimmed = line.trim();
        if line_trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            valarm_depth = 0;
            uid.clear();
            summary.clear();
            description = None;
            location = None;
            start_ts = None;
            start_date = None;
            end_ts = None;
            all_day = false;
            status_cancelled = false;
            skip_unknown_tz = false;
            continue;
        }

        if line_trimmed.eq_ignore_ascii_case("END:VEVENT") {
            if in_event && !status_cancelled && !skip_unknown_tz {
                if let Some(sts) = start_ts {
                    let final_end_ts = if end_ts.is_some() {
                        end_ts
                    } else if all_day {
                        start_date
                            .and_then(|d| d.succ_opt())
                            .and_then(|next_d| next_d.and_hms_opt(0, 0, 0))
                            .and_then(|ndt| resolve_naive_in_tz(local_tz, ndt))
                    } else {
                        None
                    };
                    events.push(CalendarEvent {
                        uid: if uid.is_empty() {
                            format!("evt-{}", events.len())
                        } else {
                            uid.clone()
                        },
                        // Simpan string kosong apa adanya agar fallback UI mengikuti bahasa aktif.
                        summary: summary.clone(),
                        description: description.clone(),
                        location: location.clone(),
                        start_timestamp: sts,
                        end_timestamp: final_end_ts,
                        all_day,
                    });
                }
            }
            in_event = false;
            valarm_depth = 0;
            continue;
        }

        if !in_event {
            continue;
        }

        if line_trimmed.eq_ignore_ascii_case("BEGIN:VALARM") {
            valarm_depth += 1;
            continue;
        }
        if line_trimmed.eq_ignore_ascii_case("END:VALARM") {
            valarm_depth = valarm_depth.saturating_sub(1);
            continue;
        }
        if valarm_depth > 0 {
            continue;
        }

        // Pisahkan key dan value: misal "DTSTART;TZID=Asia/Tokyo:20261215T090000"
        // -> key_part="DTSTART;TZID=Asia/Tokyo", val="20261215T090000"
        let Some((key_part, val)) = line_trimmed.split_once(':') else {
            continue;
        };

        let (key_name, params_str) = match key_part.split_once(';') {
            Some((k, p)) => (k.trim(), p),
            None => (key_part.trim(), ""),
        };

        if key_name.eq_ignore_ascii_case("UID") {
            uid = val.trim().to_string();
        } else if key_name.eq_ignore_ascii_case("SUMMARY") {
            summary = unescape_ics_text(val.trim());
        } else if key_name.eq_ignore_ascii_case("DESCRIPTION") {
            description = Some(unescape_ics_text(val.trim()));
        } else if key_name.eq_ignore_ascii_case("LOCATION") {
            location = Some(unescape_ics_text(val.trim()));
        } else if key_name.eq_ignore_ascii_case("STATUS") {
            if val.trim().eq_ignore_ascii_case("CANCELLED") {
                status_cancelled = true;
            }
        } else if key_name.eq_ignore_ascii_case("DTSTART") {
            match parse_ics_datetime_with_params(val, params_str, local_tz) {
                ParsedDateTime::Valid(ts, is_ad) => {
                    start_ts = Some(ts);
                    all_day = is_ad;
                    start_date = if is_ad {
                        parse_date_yyyymmdd(val.trim())
                    } else {
                        None
                    };
                }
                ParsedDateTime::UnknownTimezone => {
                    skip_unknown_tz = true;
                }
                ParsedDateTime::Invalid => {}
            }
        } else if key_name.eq_ignore_ascii_case("DTEND") {
            match parse_ics_datetime_with_params(val, params_str, local_tz) {
                ParsedDateTime::Valid(ts, _) => {
                    end_ts = Some(ts);
                }
                ParsedDateTime::UnknownTimezone => {
                    skip_unknown_tz = true;
                }
                ParsedDateTime::Invalid => {}
            }
        }
    }

    // Urutkan berdasarkan waktu mulai (kronologis)
    events.sort_by_key(|e| e.start_timestamp);
    events
}

/// Mengambil agenda aktif dan agenda terdekat (maksimal `limit` item).
pub fn upcoming_events<'a>(
    events: &'a [CalendarEvent],
    now_sec: i64,
    limit: usize,
) -> Vec<&'a CalendarEvent> {
    events
        .iter()
        .filter(|e| {
            // Tampilkan jika sedang berlangsung atau dimulai dalam 48 jam ke depan
            e.is_ongoing(now_sec)
                || (e.is_future(now_sec) && e.start_timestamp.saturating_sub(now_sec) <= 172800)
        })
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ICS: &str = r#"BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Noktah Test//ID
BEGIN:VEVENT
UID:evt-001@noktah
SUMMARY:Rapat Koordinasi v1.4.0
DESCRIPTION:Membahas arsitektur multi-monitor\ndan fitur drop shelf.
LOCATION:Ruang Rapat Utama
DTSTART:20261119T080000Z
DTEND:20261119T090000Z
STATUS:CONFIRMED
END:VEVENT
BEGIN:VEVENT
UID:evt-cancelled@noktah
SUMMARY:Sesi Dibatalkan
DTSTART:20261119T100000Z
STATUS:CANCELLED
END:VEVENT
BEGIN:VEVENT
UID:evt-002@noktah
SUMMARY:All-Day Release Day
DTSTART;VALUE=DATE:20261120
END:VEVENT
END:VCALENDAR"#;

    #[test]
    fn test_parse_ics_sample() {
        let events = parse_ics(SAMPLE_ICS);
        assert_eq!(events.len(), 2, "Acara yang dibatalkan harus dilewati");

        let first = &events[0];
        assert_eq!(first.uid, "evt-001@noktah");
        assert_eq!(first.summary, "Rapat Koordinasi v1.4.0");
        assert_eq!(first.location.as_deref(), Some("Ruang Rapat Utama"));
        assert!(first.description.as_ref().unwrap().contains('\n'));
        assert!(!first.all_day);

        let second = &events[1];
        assert_eq!(second.summary, "All-Day Release Day");
        assert!(second.all_day);
    }

    fn utc_ts(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> i64 {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, s)
            .unwrap()
            .and_utc()
            .timestamp()
    }

    #[test]
    fn test_relative_time_label() {
        let evt = CalendarEvent {
            uid: "1".into(),
            summary: "Sprint".into(),
            description: None,
            location: None,
            start_timestamp: 100_000,
            end_timestamp: Some(101_000),
            all_day: false,
        };

        assert_eq!(evt.relative_time_label(100_500, Lang::Id), "Sedang berlangsung");
        assert_eq!(evt.relative_time_label(100_500, Lang::En), "Ongoing");

        assert_eq!(evt.relative_time_label(101_500, Lang::Id), "Selesai");
        assert_eq!(evt.relative_time_label(101_500, Lang::En), "Ended");

        assert_eq!(evt.relative_time_label(100_000 - 600, Lang::Id), "10 mnt lagi");
        assert_eq!(evt.relative_time_label(100_000 - 600, Lang::En), "in 10 min");

        // < 1 minute clamps to 1 min
        assert_eq!(evt.relative_time_label(100_000 - 20, Lang::Id), "1 mnt lagi");
        assert_eq!(evt.relative_time_label(100_000 - 20, Lang::En), "in 1 min");

        // 1 hour vs 2 hours
        assert_eq!(evt.relative_time_label(100_000 - 3_600, Lang::Id), "1 jam lagi");
        assert_eq!(evt.relative_time_label(100_000 - 3_600, Lang::En), "in 1 hour");
        assert_eq!(evt.relative_time_label(100_000 - 7_200, Lang::Id), "2 jam lagi");
        assert_eq!(evt.relative_time_label(100_000 - 7_200, Lang::En), "in 2 hours");

        // 1h 30m
        assert_eq!(evt.relative_time_label(100_000 - 5_400, Lang::Id), "1j 30m lagi");
        assert_eq!(evt.relative_time_label(100_000 - 5_400, Lang::En), "in 1h 30m");

        // 1 day vs 2 days
        assert_eq!(evt.relative_time_label(100_000 - 86_400, Lang::Id), "1 hari lagi");
        assert_eq!(evt.relative_time_label(100_000 - 86_400, Lang::En), "in 1 day");
        assert_eq!(evt.relative_time_label(100_000 - 172_800, Lang::Id), "2 hari lagi");
        assert_eq!(evt.relative_time_label(100_000 - 172_800, Lang::En), "in 2 days");
    }

    #[test]
    fn test_unfold_long_lines() {
        let folded = "SUMMARY:Ini adalah judul yang sang\r\n at panjang sekali dan ter\r\n lipat";
        let unfolded = unfold_lines(folded);
        assert_eq!(unfolded.len(), 1);
        assert_eq!(
            unfolded[0],
            "SUMMARY:Ini adalah judul yang sangat panjang sekali dan terlipat"
        );
    }

    #[test]
    fn test_ics_edge_cases_utf8_valarm_unescape_allday() {
        assert!(parse_ics_datetime("123🔥aT000000").is_none());
        assert_eq!(
            parse_ics_datetime_with_params("20261215T090000ZZ", "", &chrono_tz::Asia::Jakarta),
            ParsedDateTime::Invalid
        );
        assert_eq!(unescape_ics_text(r"C:\\new\nline"), "C:\\new\nline");

        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:u1\nSUMMARY:Rapat Asli\nDESCRIPTION:Agenda\nBEGIN:VALARM\nSUMMARY:Reminder\nDESCRIPTION:Alarm Desc\nEND:VALARM\nDTSTART;VALUE=DATE:20261120\nEND:VEVENT\nEND:VCALENDAR";
        let events = parse_ics_with_tz(ics, &chrono_tz::Asia::Jakarta);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].summary, "Rapat Asli");
        assert_eq!(events[0].description.as_deref(), Some("Agenda"));
        assert!(events[0].is_ongoing(events[0].start_timestamp + 43_200));
    }

    #[test]
    fn test_issue_43_tzid_parsing_and_precedence() {
        let jakarta = chrono_tz::Asia::Jakarta;
        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:tokyo-01
SUMMARY:Tokyo Standup
DTSTART;TZID=Asia/Tokyo:20261215T090000
DTEND;TZID=Asia/Tokyo:20261215T103000
END:VEVENT
BEGIN:VEVENT
UID:tokyo-quoted
SUMMARY:Quoted TZID
DTSTART;VALUE=DATE-TIME;tzid=\"Asia/Tokyo\":20261215T110000
DTEND;tzid=\"Asia/Tokyo\";VALUE=DATE-TIME:20261215T120000
END:VEVENT
BEGIN:VEVENT
UID:utc-beats-tzid
SUMMARY:Z Precedence
DTSTART;TZID=Asia/Tokyo:20261215T090000Z
END:VEVENT
BEGIN:VEVENT
UID:floating
SUMMARY:Floating Local
DTSTART:20261215T090000
END:VEVENT
BEGIN:VEVENT
UID:dst-winter
SUMMARY:NY Winter
DTSTART;TZID=America/New_York:20260115T090000
END:VEVENT
BEGIN:VEVENT
UID:dst-summer
SUMMARY:NY Summer
DTSTART;TZID=America/New_York:20260715T090000
END:VEVENT
BEGIN:VEVENT
UID:unknown-start-tz
SUMMARY:Mars Meeting
DTSTART;TZID=Mars/Olympus_Mons:20261215T090000
END:VEVENT
BEGIN:VEVENT
UID:unknown-end-tz
SUMMARY:Valid Start Bad End
DTSTART;TZID=Asia/Tokyo:20261215T150000
DTEND;TZID=Mars/Olympus_Mons:20261215T160000
END:VEVENT
BEGIN:VEVENT
UID:empty-title
DTSTART:20261215T200000Z
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_with_tz(ics, &jakarta);
        let by_uid = |uid: &str| {
            events
                .iter()
                .find(|e| e.uid == uid)
                .unwrap_or_else(|| panic!("event {uid} missing"))
        };

        // Unknown TZID events must be skipped cleanly without fallback to local_tz
        assert!(events.iter().all(|e| e.uid != "unknown-start-tz"));
        assert!(events.iter().all(|e| e.uid != "unknown-end-tz"));
        assert_eq!(events.len(), 7);

        // Asia/Tokyo 09:00 = 00:00Z (07:00 WIB)
        let tokyo = by_uid("tokyo-01");
        assert_eq!(tokyo.start_timestamp, utc_ts(2026, 12, 15, 0, 0, 0));
        assert_eq!(tokyo.end_timestamp, Some(utc_ts(2026, 12, 15, 1, 30, 0)));
        assert!(!tokyo.all_day);

        // Quoted TZID + param ordering + case-insensitive param name
        let quoted = by_uid("tokyo-quoted");
        assert_eq!(quoted.start_timestamp, utc_ts(2026, 12, 15, 2, 0, 0));
        assert_eq!(quoted.end_timestamp, Some(utc_ts(2026, 12, 15, 3, 0, 0)));

        // Trailing Z beats TZID
        let z_evt = by_uid("utc-beats-tzid");
        assert_eq!(z_evt.start_timestamp, utc_ts(2026, 12, 15, 9, 0, 0));

        // Floating resolves in local_tz (Asia/Jakarta UTC+7 -> 02:00Z)
        let floating = by_uid("floating");
        assert_eq!(floating.start_timestamp, utc_ts(2026, 12, 15, 2, 0, 0));

        // DST winter (EST UTC-5 -> 14:00Z) vs summer (EDT UTC-4 -> 13:00Z)
        let ny_winter = by_uid("dst-winter");
        let ny_summer = by_uid("dst-summer");
        assert_eq!(ny_winter.start_timestamp, utc_ts(2026, 1, 15, 14, 0, 0));
        assert_eq!(ny_summer.start_timestamp, utc_ts(2026, 7, 15, 13, 0, 0));

        // Empty summary stays "" (no hardcoded Indonesian fallback)
        let empty = by_uid("empty-title");
        assert_eq!(empty.summary, "");

        // Unknown TZID helper returns UnknownTimezone directly
        assert_eq!(
            parse_ics_datetime_with_params(
                "20261215T090000",
                "TZID=Mars/Olympus_Mons",
                &jakarta
            ),
            ParsedDateTime::UnknownTimezone
        );

        // Trailing Z with unknown TZID still resolves as UTC per precedence rule 1
        assert_eq!(
            parse_ics_datetime_with_params(
                "20261215T090000Z",
                "TZID=Mars/Olympus_Mons",
                &jakarta
            ),
            ParsedDateTime::Valid(utc_ts(2026, 12, 15, 9, 0, 0), false)
        );
    }

    #[test]
    fn test_issue_43_dst_gap_and_ambiguous() {
        let ny = chrono_tz::America::New_York;
        // Spring-forward gap: 2026-03-08 02:30 does not exist in NY (02:00 EST -> 03:00 EDT = 07:00Z)
        assert_eq!(
            parse_ics_datetime_with_params("20260308T023000", "TZID=America/New_York", &ny),
            ParsedDateTime::Valid(utc_ts(2026, 3, 8, 7, 0, 0), false)
        );

        // Fall-back ambiguous: 2026-11-01 01:30 occurs twice (05:30Z EDT, 06:30Z EST) -> pick early
        assert_eq!(
            parse_ics_datetime_with_params("20261101T013000", "TZID=America/New_York", &ny),
            ParsedDateTime::Valid(utc_ts(2026, 11, 1, 5, 30, 0), false)
        );
    }

    #[test]
    fn test_issue_44_all_day_local_midnight_and_dst_boundaries() {
        let jakarta = chrono_tz::Asia::Jakarta;
        let ny = chrono_tz::America::New_York;

        // 1. Positive offset (Asia/Jakarta UTC+7), single all-day without DTEND
        let ics_id = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:ad-id\nSUMMARY:All Day\nDTSTART;VALUE=DATE:20261215\nEND:VEVENT\nEND:VCALENDAR";
        let events = parse_ics_with_tz(ics_id, &jakarta);
        assert_eq!(events.len(), 1);
        let e = &events[0];
        assert!(e.all_day);
        assert_eq!(e.start_timestamp, utc_ts(2026, 12, 14, 17, 0, 0));
        assert_eq!(e.end_timestamp, Some(utc_ts(2026, 12, 15, 17, 0, 0)));
        // 23:59 previous day WIB (16:59Z) -> false
        assert!(!e.is_ongoing(utc_ts(2026, 12, 14, 16, 59, 0)));
        // 00:30 local WIB (17:30Z) -> true
        assert!(e.is_ongoing(utc_ts(2026, 12, 14, 17, 30, 0)));
        // 00:00 next day WIB (17:00Z on Dec 15) -> false (exclusive)
        assert!(!e.is_ongoing(utc_ts(2026, 12, 15, 17, 0, 0)));

        // 2. Negative offset (America/New_York EST UTC-5)
        let events_ny = parse_ics_with_tz(ics_id, &ny);
        let e_ny = &events_ny[0];
        assert_eq!(e_ny.start_timestamp, utc_ts(2026, 12, 15, 5, 0, 0));
        assert_eq!(e_ny.end_timestamp, Some(utc_ts(2026, 12, 16, 5, 0, 0)));
        assert!(!e_ny.is_ongoing(utc_ts(2026, 12, 15, 4, 59, 0)));
        assert!(e_ny.is_ongoing(utc_ts(2026, 12, 15, 5, 30, 0)));
        assert!(!e_ny.is_ongoing(utc_ts(2026, 12, 16, 5, 0, 0)));

        // 3. Exclusive DTEND single-day and multi-day
        let ics_multi = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:single-dtend
SUMMARY:One Day
DTSTART;VALUE=DATE:20261215
DTEND;VALUE=DATE:20261216
END:VEVENT
BEGIN:VEVENT
UID:multi-dtend
SUMMARY:Three Days
DTSTART;VALUE=DATE:20261215
DTEND;VALUE=DATE:20261218
END:VEVENT
END:VCALENDAR";
        let multi = parse_ics_with_tz(ics_multi, &jakarta);
        assert_eq!(multi[0].end_timestamp, Some(utc_ts(2026, 12, 15, 17, 0, 0)));
        assert!(!multi[0].is_ongoing(utc_ts(2026, 12, 15, 17, 0, 0)));
        assert_eq!(multi[1].end_timestamp, Some(utc_ts(2026, 12, 17, 17, 0, 0)));
        assert!(multi[1].is_ongoing(utc_ts(2026, 12, 17, 16, 59, 0)));
        assert!(!multi[1].is_ongoing(utc_ts(2026, 12, 17, 17, 0, 0)));

        // 4. Month/year boundary (2026-12-31)
        let ics_nye = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:nye\nSUMMARY:NYE\nDTSTART;VALUE=DATE:20261231\nEND:VEVENT\nEND:VCALENDAR";
        let nye = parse_ics_with_tz(ics_nye, &jakarta);
        assert_eq!(nye[0].start_timestamp, utc_ts(2026, 12, 30, 17, 0, 0));
        assert_eq!(nye[0].end_timestamp, Some(utc_ts(2026, 12, 31, 17, 0, 0)));

        // 5. DST 23-hour spring-forward day (2026-03-08 in America/New_York)
        let ics_spring = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:spring\nSUMMARY:Spring\nDTSTART;VALUE=DATE:20260308\nEND:VEVENT\nEND:VCALENDAR";
        let spring = parse_ics_with_tz(ics_spring, &ny);
        assert_eq!(spring[0].start_timestamp, utc_ts(2026, 3, 8, 5, 0, 0));
        assert_eq!(spring[0].end_timestamp, Some(utc_ts(2026, 3, 9, 4, 0, 0)));
        assert_eq!(
            spring[0].end_timestamp.unwrap() - spring[0].start_timestamp,
            23 * 3600
        );

        // 6. DST 25-hour fall-back day (2026-11-01 in America/New_York)
        let ics_fall = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:fall\nSUMMARY:Fall\nDTSTART;VALUE=DATE:20261101\nEND:VEVENT\nEND:VCALENDAR";
        let fall = parse_ics_with_tz(ics_fall, &ny);
        assert_eq!(fall[0].start_timestamp, utc_ts(2026, 11, 1, 4, 0, 0));
        assert_eq!(fall[0].end_timestamp, Some(utc_ts(2026, 11, 2, 5, 0, 0)));
        assert_eq!(
            fall[0].end_timestamp.unwrap() - fall[0].start_timestamp,
            25 * 3600
        );

        // 7. Manual CalendarEvent with all_day=true and end_timestamp=None keeps 86_400 fallback
        let manual = CalendarEvent {
            uid: "manual".into(),
            summary: "Manual".into(),
            description: None,
            location: None,
            start_timestamp: 100_000,
            end_timestamp: None,
            all_day: true,
        };
        assert!(manual.is_ongoing(100_000 + 86_399));
        assert!(!manual.is_ongoing(100_000 + 86_400));
    }
}
