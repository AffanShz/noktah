//! Parser dan model data kalender lokal (.ics / RFC 5545).
//!
//! Dirancang fail-safe dan murni Rust tanpa ketergantungan GUI, menggunakan `chrono`
//! dan `chrono-tz` untuk resolusi zona waktu IANA (`TZID`) dan tanggal all-day lokal,
//! agar dapat mengimpor agenda lokal dari berkas kalender Outlook, Google Calendar export,
//! Thunderbird, maupun Apple Calendar tanpa telemetri atau OAuth cloud.

use crate::i18n;
use crate::settings::Lang;
use chrono::{Datelike, Days, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Batas iterasi maksimum untuk ekspansi RRULE agar kebal terhadap aturan patologis/DoS.
const MAX_RECURRENCE_STEPS: usize = 50_000;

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
    /// Bernilai `true` jika agenda memiliki `RRULE` yang belum didukung parser
    /// (mis. `MONTHLY`, `YEARLY`, `BYDAY` ordinal, `INTERVAL=0`, atau sintaks rusak).
    #[serde(default)]
    pub recurrence_unsupported: bool,
    /// Unix epoch seconds (UTC) dari `RECURRENCE-ID` (atau waktu mulai occurrence master
    /// pada agenda berulang yang diekspansi) untuk deduplikasi dan identitas occurrence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence_id: Option<i64>,
    /// URL rapat tervalidasi (`https://` saja) hasil ekstraksi dari `X-GOOGLE-CONFERENCE`,
    /// `CONFERENCE`, `URL`, `LOCATION`, atau `DESCRIPTION`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_url: Option<String>,
}

impl CalendarEvent {
    /// Waktu selesai efektif (memakai durasi default 24 jam untuk all-day dan 30 menit lainnya).
    pub fn end_or_default(&self) -> i64 {
        self.end_timestamp.unwrap_or_else(|| {
            self.start_timestamp
                .saturating_add(if self.all_day { 86_400 } else { 1_800 })
        })
    }

    /// Kunci unik per occurrence rapat; ikut berubah jika rapat dijadwal ulang (`start_timestamp`).
    pub fn occurrence_key(&self) -> String {
        format!(
            "{}@{}@{}",
            self.uid,
            self.recurrence_id.unwrap_or(0),
            self.start_timestamp
        )
    }

    /// Apakah acara sedang berlangsung pada detik `now_sec`.
    pub fn is_ongoing(&self, now_sec: i64) -> bool {
        now_sec >= self.start_timestamp && now_sec < self.end_or_default()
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

fn parse_naive_datetime_ics(s: &str) -> Option<NaiveDateTime> {
    if s.len() == 15
        && s.bytes()
            .enumerate()
            .all(|(i, b)| if i == 8 { b == b'T' } else { b.is_ascii_digit() })
    {
        let y: i32 = s[0..4].parse().ok()?;
        let m: u32 = s[4..6].parse().ok()?;
        let d: u32 = s[6..8].parse().ok()?;
        let h: u32 = s[9..11].parse().ok()?;
        let min: u32 = s[11..13].parse().ok()?;
        let sec: u32 = s[13..15].parse().ok()?;
        let nd = NaiveDate::from_ymd_opt(y, m, d)?;
        nd.and_hms_opt(h, min, sec)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventTz {
    Utc,
    Iana(chrono_tz::Tz),
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParsedStart {
    ts: i64,
    all_day: bool,
    naive_dt: NaiveDateTime,
    event_tz: EventTz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartParseResult {
    Valid(ParsedStart),
    UnknownTimezone,
    Invalid,
}

fn resolve_event_naive<Tz: TimeZone>(
    event_tz: EventTz,
    local_tz: &Tz,
    ndt: NaiveDateTime,
) -> Option<i64> {
    match event_tz {
        EventTz::Utc => {
            Some(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(ndt, chrono::Utc).timestamp())
        }
        EventTz::Iana(tz) => resolve_naive_in_tz(&tz, ndt),
        EventTz::Floating => resolve_naive_in_tz(local_tz, ndt),
    }
}

fn parse_dtstart_detailed<Tz: TimeZone>(
    val: &str,
    params: &str,
    local_tz: &Tz,
) -> StartParseResult {
    let clean = val.trim();
    let dt_params = parse_dt_params(params);

    if let Some(nd) = parse_date_yyyymmdd(clean) {
        let Some(ndt) = nd.and_hms_opt(0, 0, 0) else {
            return StartParseResult::Invalid;
        };
        return match resolve_naive_in_tz(local_tz, ndt) {
            Some(ts) => StartParseResult::Valid(ParsedStart {
                ts,
                all_day: true,
                naive_dt: ndt,
                event_tz: EventTz::Floating,
            }),
            None => StartParseResult::Invalid,
        };
    }

    if dt_params.is_date {
        return StartParseResult::Invalid;
    }

    let is_utc = clean.ends_with('Z');
    let s = clean.strip_suffix('Z').unwrap_or(clean);
    let Some(ndt) = parse_naive_datetime_ics(s) else {
        return StartParseResult::Invalid;
    };

    let event_tz = if is_utc {
        EventTz::Utc
    } else if let Some(tzid) = dt_params.tzid {
        let Ok(tz) = tzid.parse::<chrono_tz::Tz>() else {
            return StartParseResult::UnknownTimezone;
        };
        EventTz::Iana(tz)
    } else {
        EventTz::Floating
    };

    match resolve_event_naive(event_tz, local_tz, ndt) {
        Some(ts) => StartParseResult::Valid(ParsedStart {
            ts,
            all_day: false,
            naive_dt: ndt,
            event_tz,
        }),
        None => StartParseResult::Invalid,
    }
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
    if let Some(ndt) = parse_naive_datetime_ics(s) {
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

/// Memvalidasi dan menormalisasi URL rapat berbasis `https://` saja.
///
/// Menolak skema non-HTTPS (`http://`, `file://`, `javascript:`, `data:`, `mailto:`, `tel:`, dll.),
/// karakter kontrol, whitespace, `"`, `'`, `<`, `>`, `` ` ``, `\`, kredensial tertanam
/// (`user:pass@host`), host kosong, serta label host tidak valid.
pub fn validate_https_meeting_url(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\\')
    }) {
        return None;
    }

    let scheme = raw.get(..8)?;
    if !scheme.eq_ignore_ascii_case("https://") {
        return None;
    }
    let rest = &raw[8..];
    if rest.is_empty() {
        return None;
    }

    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    let host = if let Some((h, port_str)) = authority.split_once(':') {
        if port_str.is_empty()
            || !port_str.bytes().all(|b| b.is_ascii_digit())
            || port_str.parse::<u16>().ok().filter(|&p| p > 0).is_none()
        {
            return None;
        }
        h
    } else {
        authority
    };

    if !is_valid_host(host) {
        return None;
    }

    Some(format!("https://{rest}"))
}

fn is_valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    let mut has_alnum = false;
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return false;
        }
        if label.bytes().any(|b| b.is_ascii_alphanumeric()) {
            has_alnum = true;
        }
    }
    has_alnum
}

/// Mengambil domain lowercase (tanpa port dan tanpa awalan `www.`) dari URL rapat `https://` valid.
pub fn meeting_url_domain(url: &str) -> Option<String> {
    let normalized = validate_https_meeting_url(url)?;
    let rest = normalized.strip_prefix("https://")?;
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let host = authority
        .split_once(':')
        .map_or(authority, |(h, _)| h)
        .to_ascii_lowercase();
    let domain = host.strip_prefix("www.").unwrap_or(&host);
    if domain.is_empty() {
        None
    } else {
        Some(domain.to_string())
    }
}

fn extract_meeting_url_from_text(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let candidate = token
            .trim_start_matches(['(', '<', '[', '"', '\''])
            .trim_end_matches([')', '>', ',', '.', ';']);
        if let Some(url) = validate_https_meeting_url(candidate) {
            return Some(url);
        }
    }
    None
}

/// Status persistensi pengingat rapat kalender yang sudah dikirim.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarReminderState {
    #[serde(default)]
    pub notified: BTreeMap<String, i64>,
}

impl CalendarReminderState {
    /// Menghapus entri pengingat yang lebih tua dari `max_age_sec` terhadap `now_sec`.
    pub fn prune(&mut self, now_sec: i64, max_age_sec: i64) {
        let cutoff = now_sec.saturating_sub(max_age_sec.max(0));
        self.notified.retain(|_, &mut ts| ts >= cutoff);
    }
}

/// Mengembalikan daftar rapat yang sudah memasuki jendela pengingat dan belum dinotifikasi.
///
/// Mengembalikan kosong jika `lead_minutes == 0`. Melewatkan agenda `all_day`, agenda yang sudah
/// berakhir, dan `occurrence_key()` yang sudah tercatat di `state.notified`.
pub fn due_calendar_reminders<'a>(
    events: &'a [CalendarEvent],
    state: &CalendarReminderState,
    now_sec: i64,
    lead_minutes: u32,
) -> Vec<&'a CalendarEvent> {
    if lead_minutes == 0 {
        return Vec::new();
    }
    let lead_sec = (lead_minutes as i64).saturating_mul(60);
    let mut due: Vec<&'a CalendarEvent> = events
        .iter()
        .filter(|event| {
            if event.all_day || now_sec >= event.end_or_default() {
                return false;
            }
            let trigger_at = event.start_timestamp.saturating_sub(lead_sec);
            now_sec >= trigger_at && !state.notified.contains_key(&event.occurrence_key())
        })
        .collect();
    due.sort_by_key(|e| e.start_timestamp);
    due
}

/// Menghitung jeda tunggu (dalam milidetik) menuju pengingat rapat berikutnya yang belum dikirim.
pub fn next_calendar_reminder_wait_ms(
    events: &[CalendarEvent],
    state: &CalendarReminderState,
    now_sec: i64,
    lead_minutes: u32,
) -> Option<u64> {
    if lead_minutes == 0 {
        return None;
    }
    let lead_sec = (lead_minutes as i64).saturating_mul(60);
    events
        .iter()
        .filter(|event| {
            !event.all_day
                && now_sec < event.end_or_default()
                && !state.notified.contains_key(&event.occurrence_key())
        })
        .map(|event| {
            let trigger_at = event.start_timestamp.saturating_sub(lead_sec);
            trigger_at.saturating_sub(now_sec).max(0) as u64
        })
        .min()
        .map(|wait_sec| wait_sec.saturating_mul(1_000))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RruleFreq {
    Daily,
    Weekly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RruleUntil {
    Date(NaiveDate),
    Timestamp(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedRrule {
    freq: RruleFreq,
    interval: u32,
    count: Option<u32>,
    until: Option<RruleUntil>,
    byday: Vec<Weekday>,
    wkst: Weekday,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RruleParseResult {
    Supported(ParsedRrule),
    Unsupported,
}

fn parse_rrule_weekday(s: &str) -> Option<Weekday> {
    if s.len() != 2 {
        return None;
    }
    match s.to_ascii_uppercase().as_str() {
        "MO" => Some(Weekday::Mon),
        "TU" => Some(Weekday::Tue),
        "WE" => Some(Weekday::Wed),
        "TH" => Some(Weekday::Thu),
        "FR" => Some(Weekday::Fri),
        "SA" => Some(Weekday::Sat),
        "SU" => Some(Weekday::Sun),
        _ => None,
    }
}

fn days_from_wkst(day: Weekday, wkst: Weekday) -> i64 {
    (day.num_days_from_monday() as i64 - wkst.num_days_from_monday() as i64).rem_euclid(7)
}

fn parse_rrule<Tz: TimeZone>(
    raw: &str,
    event_tz: EventTz,
    local_tz: &Tz,
) -> RruleParseResult {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return RruleParseResult::Unsupported;
    }

    let mut freq: Option<RruleFreq> = None;
    let mut interval: Option<u32> = None;
    let mut count: Option<u32> = None;
    let mut until: Option<RruleUntil> = None;
    let mut byday: Option<Vec<Weekday>> = None;
    let mut wkst: Option<Weekday> = None;

    for part in trimmed.split(';') {
        let part = part.trim();
        if part.is_empty() {
            return RruleParseResult::Unsupported;
        }
        let Some((k, v)) = part.split_once('=') else {
            return RruleParseResult::Unsupported;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            return RruleParseResult::Unsupported;
        }

        if key.eq_ignore_ascii_case("FREQ") {
            if freq.is_some() {
                return RruleParseResult::Unsupported;
            }
            freq = if val.eq_ignore_ascii_case("DAILY") {
                Some(RruleFreq::Daily)
            } else if val.eq_ignore_ascii_case("WEEKLY") {
                Some(RruleFreq::Weekly)
            } else {
                return RruleParseResult::Unsupported;
            };
        } else if key.eq_ignore_ascii_case("INTERVAL") {
            if interval.is_some() {
                return RruleParseResult::Unsupported;
            }
            if !val.bytes().all(|b| b.is_ascii_digit()) {
                return RruleParseResult::Unsupported;
            }
            let Ok(n) = val.parse::<u32>() else {
                return RruleParseResult::Unsupported;
            };
            if n == 0 {
                return RruleParseResult::Unsupported;
            }
            interval = Some(n);
        } else if key.eq_ignore_ascii_case("COUNT") {
            if count.is_some() {
                return RruleParseResult::Unsupported;
            }
            if !val.bytes().all(|b| b.is_ascii_digit()) {
                return RruleParseResult::Unsupported;
            }
            let Ok(n) = val.parse::<u32>() else {
                return RruleParseResult::Unsupported;
            };
            if n == 0 {
                return RruleParseResult::Unsupported;
            }
            count = Some(n);
        } else if key.eq_ignore_ascii_case("UNTIL") {
            if until.is_some() {
                return RruleParseResult::Unsupported;
            }
            if let Some(nd) = parse_date_yyyymmdd(val) {
                until = Some(RruleUntil::Date(nd));
            } else if let Some(utc_s) = val.strip_suffix('Z') {
                let Some(ndt) = parse_naive_datetime_ics(utc_s) else {
                    return RruleParseResult::Unsupported;
                };
                let ts =
                    chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(ndt, chrono::Utc)
                        .timestamp();
                until = Some(RruleUntil::Timestamp(ts));
            } else if let Some(ndt) = parse_naive_datetime_ics(val) {
                let Some(ts) = resolve_event_naive(event_tz, local_tz, ndt) else {
                    return RruleParseResult::Unsupported;
                };
                until = Some(RruleUntil::Timestamp(ts));
            } else {
                return RruleParseResult::Unsupported;
            }
        } else if key.eq_ignore_ascii_case("BYDAY") {
            if byday.is_some() {
                return RruleParseResult::Unsupported;
            }
            let mut days = Vec::new();
            for tok in val.split(',') {
                let Some(wd) = parse_rrule_weekday(tok.trim()) else {
                    return RruleParseResult::Unsupported;
                };
                if !days.contains(&wd) {
                    days.push(wd);
                }
            }
            if days.is_empty() {
                return RruleParseResult::Unsupported;
            }
            byday = Some(days);
        } else if key.eq_ignore_ascii_case("WKST") {
            if wkst.is_some() {
                return RruleParseResult::Unsupported;
            }
            let Some(wd) = parse_rrule_weekday(val) else {
                return RruleParseResult::Unsupported;
            };
            wkst = Some(wd);
        } else {
            // BYMONTHDAY, BYMONTH, BYSETPOS, BYHOUR, dll. belum didukung.
            return RruleParseResult::Unsupported;
        }
    }

    let Some(freq) = freq else {
        return RruleParseResult::Unsupported;
    };

    // RFC 5545 §3.3.10: UNTIL dan COUNT tidak boleh muncul bersamaan.
    if until.is_some() && count.is_some() {
        return RruleParseResult::Unsupported;
    }

    // BYDAY hanya didukung untuk WEEKLY.
    if freq != RruleFreq::Weekly && byday.is_some() {
        return RruleParseResult::Unsupported;
    }

    RruleParseResult::Supported(ParsedRrule {
        freq,
        interval: interval.unwrap_or(1),
        count,
        until,
        byday: byday.unwrap_or_default(),
        wkst: wkst.unwrap_or(Weekday::Mon),
    })
}

fn event_in_window(
    start: i64,
    end: Option<i64>,
    all_day: bool,
    window_start: i64,
    window_end: i64,
) -> bool {
    if window_start > window_end || start > window_end {
        return false;
    }
    let eff_end = end.unwrap_or_else(|| {
        if all_day {
            start.saturating_add(86_400)
        } else {
            start.saturating_add(1_800)
        }
    });
    eff_end > window_start || start >= window_start
}

fn resolve_occurrence_end<Tz: TimeZone>(
    occ_date: NaiveDate,
    occ_start: i64,
    all_day: bool,
    all_day_duration_days: Option<u64>,
    timed_duration_sec: Option<i64>,
    local_tz: &Tz,
) -> Option<i64> {
    if all_day {
        let days = all_day_duration_days.unwrap_or(1);
        occ_date
            .checked_add_days(Days::new(days))
            .and_then(|end_d| end_d.and_hms_opt(0, 0, 0))
            .and_then(|ndt| resolve_naive_in_tz(local_tz, ndt))
    } else {
        timed_duration_sec.map(|d| occ_start.saturating_add(d))
    }
}

struct RawVEvent {
    uid: String,
    summary: String,
    description: Option<String>,
    location: Option<String>,
    meeting_url: Option<String>,
    start: Option<ParsedStart>,
    end_ts: Option<i64>,
    end_date: Option<NaiveDate>,
    status_cancelled: bool,
    rrule_raw: Option<String>,
    rrule_count: usize,
    exdate_timestamps: HashSet<i64>,
    exdate_dates: HashSet<NaiveDate>,
    recurrence_id: Option<i64>,
    recurrence_id_date: Option<NaiveDate>,
}

impl RawVEvent {
    fn is_excluded(&self, occ_date: NaiveDate, occ_ts: i64) -> bool {
        self.exdate_timestamps.contains(&occ_ts) || self.exdate_dates.contains(&occ_date)
    }

    fn all_day_duration_days(&self) -> Option<u64> {
        let start = self.start?;
        if !start.all_day {
            return None;
        }
        if let Some(end_d) = self.end_date {
            let diff = end_d.signed_duration_since(start.naive_dt.date()).num_days();
            Some(diff.max(0) as u64)
        } else {
            Some(1)
        }
    }

    fn timed_duration_sec(&self) -> Option<i64> {
        let start = self.start?;
        if start.all_day {
            return None;
        }
        self.end_ts.map(|end| end.saturating_sub(start.ts))
    }

    fn make_event(
        &self,
        uid: String,
        start_ts: i64,
        end_ts: Option<i64>,
        all_day: bool,
        recurrence_unsupported: bool,
        recurrence_id: Option<i64>,
    ) -> CalendarEvent {
        CalendarEvent {
            uid,
            // Simpan string kosong apa adanya agar fallback UI mengikuti bahasa aktif.
            summary: self.summary.clone(),
            description: self.description.clone(),
            location: self.location.clone(),
            start_timestamp: start_ts,
            end_timestamp: end_ts,
            all_day,
            recurrence_unsupported,
            recurrence_id,
            meeting_url: self.meeting_url.clone(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_recurring_master<Tz: TimeZone>(
    raw: &RawVEvent,
    uid: &str,
    start: ParsedStart,
    rule: &ParsedRrule,
    local_tz: &Tz,
    window_start: i64,
    window_end: i64,
    override_keys: &HashSet<(String, i64)>,
    override_date_keys: &HashSet<(String, NaiveDate)>,
    out: &mut Vec<CalendarEvent>,
) {
    if window_start > window_end {
        return;
    }

    let start_date = start.naive_dt.date();
    let start_time: NaiveTime = start.naive_dt.time();
    let all_day_dur_days = raw.all_day_duration_days();
    let timed_dur_sec = raw.timed_duration_sec();
    let dur_days = if start.all_day {
        all_day_dur_days.unwrap_or(1) as i64
    } else {
        timed_dur_sec.unwrap_or(0).max(0) / 86_400
    };
    let buffer_days = 3i64.saturating_add(dur_days);

    let mut steps = 0usize;
    let mut count_seen = 0u32;

    let mut process_candidate = |cand_date: NaiveDate| -> bool {
        if steps >= MAX_RECURRENCE_STEPS {
            return false;
        }
        steps += 1;

        let occ_ndt = cand_date.and_time(start_time);
        let Some(occ_ts) = resolve_event_naive(start.event_tz, local_tz, occ_ndt) else {
            return true;
        };

        if let Some(until) = rule.until {
            match until {
                RruleUntil::Date(u_date) => {
                    if cand_date > u_date {
                        return false;
                    }
                }
                RruleUntil::Timestamp(u_ts) => {
                    if occ_ts > u_ts {
                        return false;
                    }
                }
            }
        }

        if occ_ts > window_end {
            return false;
        }

        // RFC 5545 §3.8.5.3: COUNT menghitung setiap occurrence termasuk yang di-EXDATE / di-override.
        count_seen = count_seen.saturating_add(1);

        let is_overridden = override_keys.contains(&(uid.to_string(), occ_ts))
            || (start.all_day && override_date_keys.contains(&(uid.to_string(), cand_date)));
        if !raw.is_excluded(cand_date, occ_ts) && !is_overridden {
            let occ_end_ts = resolve_occurrence_end(
                cand_date,
                occ_ts,
                start.all_day,
                all_day_dur_days,
                timed_dur_sec,
                local_tz,
            );
            if event_in_window(occ_ts, occ_end_ts, start.all_day, window_start, window_end) {
                out.push(raw.make_event(
                    uid.to_string(),
                    occ_ts,
                    occ_end_ts,
                    start.all_day,
                    false,
                    Some(occ_ts),
                ));
            }
        }

        if let Some(max_c) = rule.count {
            if count_seen >= max_c {
                return false;
            }
        }

        true
    };

    match rule.freq {
        RruleFreq::Daily => {
            let interval_i64 = rule.interval as i64;
            let mut idx = 0i64;
            if rule.count.is_none() {
                let approx_days = window_start.saturating_sub(start.ts) / 86_400;
                if approx_days > buffer_days {
                    let safe_days = approx_days.saturating_sub(buffer_days);
                    idx = safe_days / interval_i64;
                }
            }
            loop {
                let Some(offset_days) = idx
                    .checked_mul(interval_i64)
                    .and_then(|d| u64::try_from(d).ok())
                else {
                    break;
                };
                let Some(cand_date) = start_date.checked_add_days(Days::new(offset_days)) else {
                    break;
                };
                if !process_candidate(cand_date) {
                    break;
                }
                idx = match idx.checked_add(1) {
                    Some(next) => next,
                    None => break,
                };
            }
        }
        RruleFreq::Weekly => {
            let start_wd = start_date.weekday();
            let mut day_offsets: Vec<i64> = if rule.byday.is_empty() {
                vec![days_from_wkst(start_wd, rule.wkst)]
            } else {
                rule.byday
                    .iter()
                    .map(|&wd| days_from_wkst(wd, rule.wkst))
                    .collect()
            };
            day_offsets.sort_unstable();
            day_offsets.dedup();

            let start_wd_offset = days_from_wkst(start_wd, rule.wkst);
            let Some(week_start_0) =
                start_date.checked_sub_days(Days::new(start_wd_offset as u64))
            else {
                return;
            };
            let start_in_byday = day_offsets.contains(&start_wd_offset);

            let interval_days = (rule.interval as i64).saturating_mul(7);
            let mut week_idx = 0i64;
            if rule.count.is_none() {
                let approx_days = window_start.saturating_sub(start.ts) / 86_400;
                if approx_days > buffer_days {
                    let safe_days = approx_days.saturating_sub(buffer_days);
                    week_idx = safe_days / interval_days;
                }
            }

            'outer: loop {
                let Some(week_offset_days) = week_idx
                    .checked_mul(interval_days)
                    .and_then(|d| u64::try_from(d).ok())
                else {
                    break;
                };
                let Some(week_start) = week_start_0.checked_add_days(Days::new(week_offset_days))
                else {
                    break;
                };

                // RFC 5545 §3.8.5.3: DTSTART selalu menjadi occurrence pertama pada minggu ke-0.
                if week_idx == 0 && !start_in_byday && !process_candidate(start_date) {
                    break 'outer;
                }

                for &off in &day_offsets {
                    let Some(cand_date) = week_start.checked_add_days(Days::new(off as u64)) else {
                        break 'outer;
                    };
                    if week_idx == 0 && cand_date < start_date {
                        continue;
                    }
                    if !process_candidate(cand_date) {
                        break 'outer;
                    }
                }

                week_idx = match week_idx.checked_add(1) {
                    Some(next) => next,
                    None => break,
                };
            }
        }
    }
}

/// Parse isi berkas kalender .ics menjadi daftar `CalendarEvent` menggunakan zona waktu lokal perangkat.
///
/// Tidak mengekspansi `RRULE` secara tak terbatas; untuk menampilkan occurrence berulang dalam
/// jendela waktu tertentu (mis. 48 jam ke depan), gunakan [`parse_ics_in_window`].
pub fn parse_ics(content: &str) -> Vec<CalendarEvent> {
    parse_ics_with_tz(content, &chrono::Local)
}

/// Parse isi berkas kalender .ics menjadi daftar `CalendarEvent` dengan zona waktu lokal eksplisit
/// (untuk resolusi `VALUE=DATE`, waktu floating, dan pengujian deterministik).
///
/// Tidak mengekspansi `RRULE` secara tak terbatas; gunakan [`parse_ics_in_window`] untuk ekspansi
/// event berulang dalam `[window_start, window_end]`.
pub fn parse_ics_with_tz<Tz: TimeZone>(content: &str, local_tz: &Tz) -> Vec<CalendarEvent> {
    parse_ics_internal(content, local_tz, None)
}

/// Parse isi berkas kalender .ics dan ekspansi occurrence event berulang (`RRULE` `DAILY`/`WEEKLY`)
/// yang berada di dalam atau tumpang tindih dengan jendela waktu `[window_start, window_end]`.
///
/// - Mendukung `INTERVAL`, `COUNT` (termasuk occurrence yang di-`EXDATE`/di-override),
///   `UNTIL` (inklusif), `BYDAY` (tanpa ordinal untuk `WEEKLY`), `EXDATE`, dan `RECURRENCE-ID`.
/// - Ekspansi dilakukan pada waktu naive zona sumber lalu di-resolve ulang via `resolve_naive_in_tz`
///   agar aman terhadap transisi DST.
/// - Pola `RRULE` yang belum didukung ditandai dengan `recurrence_unsupported = true`.
pub fn parse_ics_in_window<Tz: TimeZone>(
    content: &str,
    local_tz: &Tz,
    window_start: i64,
    window_end: i64,
) -> Vec<CalendarEvent> {
    parse_ics_internal(content, local_tz, Some((window_start, window_end)))
}

fn parse_ics_internal<Tz: TimeZone>(
    content: &str,
    local_tz: &Tz,
    window: Option<(i64, i64)>,
) -> Vec<CalendarEvent> {
    let lines = unfold_lines(content);
    let mut raw_events: Vec<RawVEvent> = Vec::new();

    let mut in_event = false;
    let mut valarm_depth = 0usize;
    let mut uid = String::new();
    let mut summary = String::new();
    let mut description: Option<String> = None;
    let mut location: Option<String> = None;
    let mut x_google_conference_url: Option<String> = None;
    let mut conference_url: Option<String> = None;
    let mut url_prop: Option<String> = None;
    let mut start: Option<ParsedStart> = None;
    let mut end_ts: Option<i64> = None;
    let mut end_date: Option<NaiveDate> = None;
    let mut status_cancelled = false;
    let mut skip_unknown_tz = false;
    let mut rrule_raw: Option<String> = None;
    let mut rrule_count = 0usize;
    let mut exdate_timestamps: HashSet<i64> = HashSet::new();
    let mut exdate_dates: HashSet<NaiveDate> = HashSet::new();
    let mut recurrence_id: Option<i64> = None;
    let mut recurrence_id_date: Option<NaiveDate> = None;

    for line in lines {
        let line_trimmed = line.trim();
        if line_trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            valarm_depth = 0;
            uid.clear();
            summary.clear();
            description = None;
            location = None;
            x_google_conference_url = None;
            conference_url = None;
            url_prop = None;
            start = None;
            end_ts = None;
            end_date = None;
            status_cancelled = false;
            skip_unknown_tz = false;
            rrule_raw = None;
            rrule_count = 0;
            exdate_timestamps.clear();
            exdate_dates.clear();
            recurrence_id = None;
            recurrence_id_date = None;
            continue;
        }

        if line_trimmed.eq_ignore_ascii_case("END:VEVENT") {
            if in_event && !skip_unknown_tz {
                let keep_cancelled_override =
                    status_cancelled && !uid.is_empty() && recurrence_id.is_some();
                if keep_cancelled_override || (!status_cancelled && start.is_some()) {
                    let resolved_meeting_url = x_google_conference_url
                        .take()
                        .or_else(|| conference_url.take())
                        .or_else(|| url_prop.take())
                        .or_else(|| location.as_deref().and_then(extract_meeting_url_from_text))
                        .or_else(|| description.as_deref().and_then(extract_meeting_url_from_text));
                    raw_events.push(RawVEvent {
                        uid: std::mem::take(&mut uid),
                        summary: std::mem::take(&mut summary),
                        description: description.take(),
                        location: location.take(),
                        meeting_url: resolved_meeting_url,
                        start: start.take(),
                        end_ts: end_ts.take(),
                        end_date: end_date.take(),
                        status_cancelled,
                        rrule_raw: rrule_raw.take(),
                        rrule_count,
                        exdate_timestamps: std::mem::take(&mut exdate_timestamps),
                        exdate_dates: std::mem::take(&mut exdate_dates),
                        recurrence_id: recurrence_id.take(),
                        recurrence_id_date: recurrence_id_date.take(),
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
        } else if key_name.eq_ignore_ascii_case("X-GOOGLE-CONFERENCE") {
            if x_google_conference_url.is_none() {
                x_google_conference_url = validate_https_meeting_url(val.trim());
            }
        } else if key_name.eq_ignore_ascii_case("CONFERENCE") {
            if conference_url.is_none() {
                conference_url = validate_https_meeting_url(val.trim());
            }
        } else if key_name.eq_ignore_ascii_case("URL") {
            if url_prop.is_none() {
                url_prop = validate_https_meeting_url(val.trim());
            }
        } else if key_name.eq_ignore_ascii_case("STATUS") {
            if val.trim().eq_ignore_ascii_case("CANCELLED") {
                status_cancelled = true;
            }
        } else if key_name.eq_ignore_ascii_case("DTSTART") {
            match parse_dtstart_detailed(val, params_str, local_tz) {
                StartParseResult::Valid(ps) => {
                    start = Some(ps);
                }
                StartParseResult::UnknownTimezone => {
                    skip_unknown_tz = true;
                }
                StartParseResult::Invalid => {}
            }
        } else if key_name.eq_ignore_ascii_case("DTEND") {
            match parse_ics_datetime_with_params(val, params_str, local_tz) {
                ParsedDateTime::Valid(ts, is_ad) => {
                    end_ts = Some(ts);
                    end_date = if is_ad {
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
        } else if key_name.eq_ignore_ascii_case("RRULE") {
            rrule_count += 1;
            rrule_raw = Some(val.trim().to_string());
        } else if key_name.eq_ignore_ascii_case("EXDATE") {
            for item in val.split(',') {
                let item_trimmed = item.trim();
                if item_trimmed.is_empty() {
                    continue;
                }
                if let ParsedDateTime::Valid(ts, is_ad) =
                    parse_ics_datetime_with_params(item_trimmed, params_str, local_tz)
                {
                    exdate_timestamps.insert(ts);
                    if is_ad {
                        if let Some(nd) = parse_date_yyyymmdd(item_trimmed) {
                            exdate_dates.insert(nd);
                        }
                    }
                }
            }
        } else if key_name.eq_ignore_ascii_case("RECURRENCE-ID") {
            match parse_ics_datetime_with_params(val, params_str, local_tz) {
                ParsedDateTime::Valid(ts, is_ad) => {
                    recurrence_id = Some(ts);
                    recurrence_id_date = if is_ad {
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
        }
    }

    // Kumpulkan semua RECURRENCE-ID override (termasuk STATUS:CANCELLED) agar menekan occurrence master
    // walaupun blok override muncul sebelum master di berkas .ics.
    let mut override_keys: HashSet<(String, i64)> = HashSet::new();
    let mut override_date_keys: HashSet<(String, NaiveDate)> = HashSet::new();
    let mut override_index: HashMap<(String, i64), usize> = HashMap::new();
    let mut override_slots: Vec<Option<CalendarEvent>> = Vec::new();
    let mut fallback_idx = 0usize;

    for raw in &raw_events {
        if let Some(rec_id) = raw.recurrence_id {
            let eff_uid = if raw.uid.is_empty() {
                let id = format!("evt-{fallback_idx}");
                fallback_idx += 1;
                id
            } else {
                raw.uid.clone()
            };

            if !raw.uid.is_empty() {
                override_keys.insert((eff_uid.clone(), rec_id));
                if let Some(rec_d) = raw.recurrence_id_date {
                    override_date_keys.insert((eff_uid.clone(), rec_d));
                }
            }

            let key = (eff_uid.clone(), rec_id);
            let slot = if raw.status_cancelled {
                Some(None)
            } else if let Some(start) = raw.start {
                let final_end_ts = if raw.end_ts.is_some() {
                    raw.end_ts
                } else {
                    resolve_occurrence_end(
                        start.naive_dt.date(),
                        start.ts,
                        start.all_day,
                        raw.all_day_duration_days(),
                        raw.timed_duration_sec(),
                        local_tz,
                    )
                };
                Some(Some(raw.make_event(
                    eff_uid,
                    start.ts,
                    final_end_ts,
                    start.all_day,
                    false,
                    Some(rec_id),
                )))
            } else {
                None
            };
            if let Some(entry) = slot {
                if let Some(&idx) = override_index.get(&key) {
                    override_slots[idx] = entry;
                } else {
                    override_index.insert(key, override_slots.len());
                    override_slots.push(entry);
                }
            }
        }
    }

    let mut events: Vec<CalendarEvent> = Vec::new();
    for ev in override_slots.into_iter().flatten() {
        let keep = match window {
            Some((win_start, win_end)) => {
                event_in_window(ev.start_timestamp, ev.end_timestamp, ev.all_day, win_start, win_end)
            }
            None => true,
        };
        if keep {
            events.push(ev);
        }
    }

    for raw in &raw_events {
        if raw.recurrence_id.is_some() || raw.status_cancelled {
            continue;
        }
        let Some(start) = raw.start else {
            continue;
        };
        let eff_uid = if raw.uid.is_empty() {
            let id = format!("evt-{}", events.len() + fallback_idx);
            fallback_idx += 1;
            id
        } else {
            raw.uid.clone()
        };

        let master_end_ts = if raw.end_ts.is_some() {
            raw.end_ts
        } else {
            resolve_occurrence_end(
                start.naive_dt.date(),
                start.ts,
                start.all_day,
                raw.all_day_duration_days(),
                raw.timed_duration_sec(),
                local_tz,
            )
        };

        if let Some(rrule_str) = raw.rrule_raw.as_deref() {
            let parsed = if raw.rrule_count > 1 {
                RruleParseResult::Unsupported
            } else {
                parse_rrule(rrule_str, start.event_tz, local_tz)
            };

            match parsed {
                RruleParseResult::Unsupported => {
                    let start_date = start.naive_dt.date();
                    let is_overridden = override_keys.contains(&(eff_uid.clone(), start.ts))
                        || (start.all_day
                            && override_date_keys.contains(&(eff_uid.clone(), start_date)));
                    if !raw.is_excluded(start_date, start.ts) && !is_overridden {
                        events.push(raw.make_event(
                            eff_uid,
                            start.ts,
                            master_end_ts,
                            start.all_day,
                            true,
                            None,
                        ));
                    }
                }
                RruleParseResult::Supported(rule) => {
                    if let Some((win_start, win_end)) = window {
                        expand_recurring_master(
                            raw,
                            &eff_uid,
                            start,
                            &rule,
                            local_tz,
                            win_start,
                            win_end,
                            &override_keys,
                            &override_date_keys,
                            &mut events,
                        );
                    } else {
                        let start_date = start.naive_dt.date();
                        let is_overridden = override_keys.contains(&(eff_uid.clone(), start.ts))
                            || (start.all_day
                                && override_date_keys.contains(&(eff_uid.clone(), start_date)));
                        if !raw.is_excluded(start_date, start.ts) && !is_overridden {
                            events.push(raw.make_event(
                                eff_uid,
                                start.ts,
                                master_end_ts,
                                start.all_day,
                                false,
                                Some(start.ts),
                            ));
                        }
                    }
                }
            }
        } else {
            events.push(raw.make_event(
                eff_uid,
                start.ts,
                master_end_ts,
                start.all_day,
                false,
                None,
            ));
        }
    }

    // Deduplikasi berdasarkan (uid, recurrence_id_or_start); override sudah masuk lebih dulu
    // sehingga memiliki prioritas atas occurrence master.
    let mut seen_keys: HashSet<(String, i64)> = HashSet::with_capacity(events.len());
    events.retain(|e| {
        let key = (e.uid.clone(), e.recurrence_id.unwrap_or(e.start_timestamp));
        seen_keys.insert(key)
    });

    // Urutkan berdasarkan waktu mulai (kronologis); sort_by_key stabil sehingga
    // urutan input untuk agenda dengan DTSTART yang sama tetap terjaga.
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
            recurrence_unsupported: false,
            recurrence_id: None,
            meeting_url: None,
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
            recurrence_unsupported: false,
            recurrence_id: None,
            meeting_url: None,
        };
        assert!(manual.is_ongoing(100_000 + 86_399));
        assert!(!manual.is_ongoing(100_000 + 86_400));
    }

    #[test]
    fn test_issue_46_rrule_daily_intervals_and_48h_window() {
        let utc = chrono::Utc;
        // 48h window: [2026-12-15T00:00:00Z, 2026-12-17T00:00:00Z]
        let win_start = utc_ts(2026, 12, 15, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 17, 0, 0, 0);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:daily-1
SUMMARY:Daily Every Day
DTSTART:20261210T090000Z
DTEND:20261210T093000Z
RRULE:FREQ=DAILY;INTERVAL=1
END:VEVENT
BEGIN:VEVENT
UID:daily-2
SUMMARY:Daily Every Two Days
DTSTART:20261210T100000Z
DTEND:20261210T110000Z
RRULE:FREQ=DAILY;INTERVAL=2
END:VEVENT
BEGIN:VEVENT
UID:daily-far-past
SUMMARY:Far Past Daily
DTSTART:20250101T080000Z
DTEND:20250101T083000Z
RRULE:FREQ=DAILY;INTERVAL=1
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);

        let daily1: Vec<_> = events.iter().filter(|e| e.uid == "daily-1").collect();
        assert_eq!(daily1.len(), 2);
        assert_eq!(daily1[0].start_timestamp, utc_ts(2026, 12, 15, 9, 0, 0));
        assert_eq!(daily1[0].end_timestamp, Some(utc_ts(2026, 12, 15, 9, 30, 0)));
        assert_eq!(daily1[0].recurrence_id, Some(utc_ts(2026, 12, 15, 9, 0, 0)));
        assert!(!daily1[0].recurrence_unsupported);
        assert_eq!(daily1[1].start_timestamp, utc_ts(2026, 12, 16, 9, 0, 0));
        assert_eq!(daily1[1].end_timestamp, Some(utc_ts(2026, 12, 16, 9, 30, 0)));

        // DTSTART=Dec 10, INTERVAL=2 -> Dec 10, 12, 14, 16, 18 -> only Dec 16 inside 48h window
        let daily2: Vec<_> = events.iter().filter(|e| e.uid == "daily-2").collect();
        assert_eq!(daily2.len(), 1);
        assert_eq!(daily2[0].start_timestamp, utc_ts(2026, 12, 16, 10, 0, 0));
        assert_eq!(daily2[0].end_timestamp, Some(utc_ts(2026, 12, 16, 11, 0, 0)));
        assert!(!daily2[0].recurrence_unsupported);

        // Far-past master uses fast-forward jump and still produces exact 48h slice
        let far: Vec<_> = events.iter().filter(|e| e.uid == "daily-far-past").collect();
        assert_eq!(far.len(), 2);
        assert_eq!(far[0].start_timestamp, utc_ts(2026, 12, 15, 8, 0, 0));
        assert_eq!(far[1].start_timestamp, utc_ts(2026, 12, 16, 8, 0, 0));

        // Strict upper bound: 1 second before occurrence excludes it; exact timestamp includes it
        let strict_before = parse_ics_in_window(
            ics,
            &utc,
            utc_ts(2026, 12, 16, 0, 0, 0),
            utc_ts(2026, 12, 17, 8, 59, 59),
        );
        assert_eq!(
            strict_before
                .iter()
                .filter(|e| e.uid == "daily-1")
                .map(|e| e.start_timestamp)
                .collect::<Vec<_>>(),
            vec![utc_ts(2026, 12, 16, 9, 0, 0)]
        );
        let exact_end = parse_ics_in_window(
            ics,
            &utc,
            utc_ts(2026, 12, 16, 0, 0, 0),
            utc_ts(2026, 12, 17, 9, 0, 0),
        );
        assert_eq!(
            exact_end
                .iter()
                .filter(|e| e.uid == "daily-1")
                .map(|e| e.start_timestamp)
                .collect::<Vec<_>>(),
            vec![
                utc_ts(2026, 12, 16, 9, 0, 0),
                utc_ts(2026, 12, 17, 9, 0, 0),
            ]
        );
    }

    #[test]
    fn test_issue_46_rrule_weekly_byday_intervals() {
        let utc = chrono::Utc;
        // 2026-12-07 is Monday
        assert_eq!(
            NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().weekday(),
            Weekday::Mon
        );
        let win_start = utc_ts(2026, 12, 7, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 27, 23, 59, 59);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:weekly-1
SUMMARY:Standup MWF
DTSTART:20261207T090000Z
RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,WE,FR
END:VEVENT
BEGIN:VEVENT
UID:weekly-2
SUMMARY:Biweekly MWF
DTSTART:20261207T100000Z
RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,FR
END:VEVENT
BEGIN:VEVENT
UID:weekly-dtstart-outside-byday
SUMMARY:Starts Tuesday
DTSTART:20261208T110000Z
RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,WE,FR;COUNT=4
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);

        let w1: Vec<i64> = events
            .iter()
            .filter(|e| e.uid == "weekly-1")
            .map(|e| e.start_timestamp)
            .collect();
        assert_eq!(
            w1,
            vec![
                utc_ts(2026, 12, 7, 9, 0, 0),  // Mon W0
                utc_ts(2026, 12, 9, 9, 0, 0),  // Wed W0
                utc_ts(2026, 12, 11, 9, 0, 0), // Fri W0
                utc_ts(2026, 12, 14, 9, 0, 0), // Mon W1
                utc_ts(2026, 12, 16, 9, 0, 0), // Wed W1
                utc_ts(2026, 12, 18, 9, 0, 0), // Fri W1
                utc_ts(2026, 12, 21, 9, 0, 0), // Mon W2
                utc_ts(2026, 12, 23, 9, 0, 0), // Wed W2
                utc_ts(2026, 12, 25, 9, 0, 0), // Fri W2
            ]
        );

        let w2: Vec<i64> = events
            .iter()
            .filter(|e| e.uid == "weekly-2")
            .map(|e| e.start_timestamp)
            .collect();
        assert_eq!(
            w2,
            vec![
                utc_ts(2026, 12, 7, 10, 0, 0),  // Mon W0
                utc_ts(2026, 12, 9, 10, 0, 0),  // Wed W0
                utc_ts(2026, 12, 11, 10, 0, 0), // Fri W0
                utc_ts(2026, 12, 21, 10, 0, 0), // Mon W2 (W1 skipped)
                utc_ts(2026, 12, 23, 10, 0, 0), // Wed W2
                utc_ts(2026, 12, 25, 10, 0, 0), // Fri W2
            ]
        );

        // RFC 5545 §3.8.5.3: DTSTART (Tue Dec 8) is included as first occurrence even though not in BYDAY
        let outside: Vec<i64> = events
            .iter()
            .filter(|e| e.uid == "weekly-dtstart-outside-byday")
            .map(|e| e.start_timestamp)
            .collect();
        assert_eq!(
            outside,
            vec![
                utc_ts(2026, 12, 8, 11, 0, 0),  // Tue (DTSTART)
                utc_ts(2026, 12, 9, 11, 0, 0),  // Wed
                utc_ts(2026, 12, 11, 11, 0, 0), // Fri
                utc_ts(2026, 12, 14, 11, 0, 0), // Mon W1
            ]
        );
    }

    #[test]
    fn test_issue_46_rrule_count_includes_exdate_and_override() {
        let utc = chrono::Utc;
        let win_start = utc_ts(2026, 12, 9, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 20, 0, 0, 0);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:count-exdate
SUMMARY:Count With Exdate
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;COUNT=4
EXDATE:20261210T090000Z,20261211T090000Z
END:VEVENT
BEGIN:VEVENT
UID:count-cancelled-override
SUMMARY:Count With Cancelled Override
DTSTART:20261210T100000Z
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
BEGIN:VEVENT
UID:count-cancelled-override
RECURRENCE-ID:20261211T100000Z
STATUS:CANCELLED
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);

        // COUNT=4 covers Dec 10, 11, 12, 13; Dec 10 and 11 excluded -> only Dec 12 and 13 emitted
        let ex: Vec<i64> = events
            .iter()
            .filter(|e| e.uid == "count-exdate")
            .map(|e| e.start_timestamp)
            .collect();
        assert_eq!(
            ex,
            vec![
                utc_ts(2026, 12, 12, 9, 0, 0),
                utc_ts(2026, 12, 13, 9, 0, 0),
            ]
        );

        // COUNT=3 covers Dec 10, 11, 12; Dec 11 cancelled via override -> only Dec 10 and 12 emitted
        let ov: Vec<i64> = events
            .iter()
            .filter(|e| e.uid == "count-cancelled-override")
            .map(|e| e.start_timestamp)
            .collect();
        assert_eq!(
            ov,
            vec![
                utc_ts(2026, 12, 10, 10, 0, 0),
                utc_ts(2026, 12, 12, 10, 0, 0),
            ]
        );
    }

    #[test]
    fn test_issue_46_rrule_until_inclusive_date_and_utc() {
        let utc = chrono::Utc;
        let win_start = utc_ts(2026, 12, 9, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 20, 0, 0, 0);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:until-date-allday
SUMMARY:All Day Until
DTSTART;VALUE=DATE:20261210
RRULE:FREQ=DAILY;UNTIL=20261212
END:VEVENT
BEGIN:VEVENT
UID:until-date-timed
SUMMARY:Timed Until Date
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;UNTIL=20261212
END:VEVENT
BEGIN:VEVENT
UID:until-utc-exact
SUMMARY:Until Exact Z
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;UNTIL=20261212T090000Z
END:VEVENT
BEGIN:VEVENT
UID:until-utc-before
SUMMARY:Until 1s Before Z
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;UNTIL=20261212T085959Z
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);
        let starts_for = |uid: &str| -> Vec<i64> {
            events
                .iter()
                .filter(|e| e.uid == uid)
                .map(|e| e.start_timestamp)
                .collect()
        };

        assert_eq!(
            starts_for("until-date-allday"),
            vec![
                utc_ts(2026, 12, 10, 0, 0, 0),
                utc_ts(2026, 12, 11, 0, 0, 0),
                utc_ts(2026, 12, 12, 0, 0, 0),
            ]
        );
        assert_eq!(
            starts_for("until-date-timed"),
            vec![
                utc_ts(2026, 12, 10, 9, 0, 0),
                utc_ts(2026, 12, 11, 9, 0, 0),
                utc_ts(2026, 12, 12, 9, 0, 0),
            ]
        );
        assert_eq!(
            starts_for("until-utc-exact"),
            vec![
                utc_ts(2026, 12, 10, 9, 0, 0),
                utc_ts(2026, 12, 11, 9, 0, 0),
                utc_ts(2026, 12, 12, 9, 0, 0),
            ]
        );
        assert_eq!(
            starts_for("until-utc-before"),
            vec![
                utc_ts(2026, 12, 10, 9, 0, 0),
                utc_ts(2026, 12, 11, 9, 0, 0),
            ]
        );
    }

    #[test]
    fn test_issue_46_rrule_exdate_variants() {
        let ny = chrono_tz::America::New_York;
        let win_start = utc_ts(2026, 12, 9, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 20, 0, 0, 0);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:ex-single
SUMMARY:Single EXDATE
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;COUNT=3
EXDATE:20261211T090000Z
END:VEVENT
BEGIN:VEVENT
UID:ex-multi-line
SUMMARY:Multi-line EXDATE
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;COUNT=4
EXDATE:20261211T090000Z
EXDATE:20261213T090000Z
END:VEVENT
BEGIN:VEVENT
UID:ex-csv-ts
SUMMARY:CSV Timestamp EXDATE
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;COUNT=4
EXDATE:20261210T090000Z,20261212T090000Z
END:VEVENT
BEGIN:VEVENT
UID:ex-csv-date
SUMMARY:CSV Date EXDATE
DTSTART;VALUE=DATE:20261210
RRULE:FREQ=DAILY;COUNT=4
EXDATE;VALUE=DATE:20261211,20261213
END:VEVENT
BEGIN:VEVENT
UID:ex-tzid
SUMMARY:TZID EXDATE
DTSTART;TZID=America/New_York:20261210T090000
RRULE:FREQ=DAILY;COUNT=3
EXDATE;TZID=America/New_York:20261211T090000
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &ny, win_start, win_end);
        let starts_for = |uid: &str| -> Vec<i64> {
            events
                .iter()
                .filter(|e| e.uid == uid)
                .map(|e| e.start_timestamp)
                .collect()
        };

        assert_eq!(
            starts_for("ex-single"),
            vec![
                utc_ts(2026, 12, 10, 9, 0, 0),
                utc_ts(2026, 12, 12, 9, 0, 0),
            ]
        );
        assert_eq!(
            starts_for("ex-multi-line"),
            vec![
                utc_ts(2026, 12, 10, 9, 0, 0),
                utc_ts(2026, 12, 12, 9, 0, 0),
            ]
        );
        assert_eq!(
            starts_for("ex-csv-ts"),
            vec![
                utc_ts(2026, 12, 11, 9, 0, 0),
                utc_ts(2026, 12, 13, 9, 0, 0),
            ]
        );
        // America/New_York EST = UTC-5 -> 00:00 local = 05:00Z
        assert_eq!(
            starts_for("ex-csv-date"),
            vec![
                utc_ts(2026, 12, 10, 5, 0, 0),
                utc_ts(2026, 12, 12, 5, 0, 0),
            ]
        );
        // America/New_York EST = UTC-5 -> 09:00 local = 14:00Z
        assert_eq!(
            starts_for("ex-tzid"),
            vec![
                utc_ts(2026, 12, 10, 14, 0, 0),
                utc_ts(2026, 12, 12, 14, 0, 0),
            ]
        );
    }

    #[test]
    fn test_issue_46_recurrence_id_override_and_cancel() {
        let utc = chrono::Utc;
        let win_start = utc_ts(2026, 12, 9, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 15, 0, 0, 0);

        // Include override appearing BEFORE its master, rescheduled override, and cancelled override
        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:series-move
SUMMARY:Moved Instance
RECURRENCE-ID:20261211T090000Z
DTSTART:20261211T113000Z
DTEND:20261211T123000Z
END:VEVENT
BEGIN:VEVENT
UID:series-move
SUMMARY:Regular Standup
DTSTART:20261210T090000Z
DTEND:20261210T093000Z
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
BEGIN:VEVENT
UID:series-cancel
SUMMARY:Daily Sync
DTSTART:20261210T140000Z
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
BEGIN:VEVENT
UID:series-cancel
RECURRENCE-ID:20261211T140000Z
STATUS:CANCELLED
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);

        let moved: Vec<_> = events.iter().filter(|e| e.uid == "series-move").collect();
        assert_eq!(moved.len(), 3, "override must replace master without duplication");
        assert_eq!(moved[0].summary, "Regular Standup");
        assert_eq!(moved[0].start_timestamp, utc_ts(2026, 12, 10, 9, 0, 0));
        assert_eq!(moved[1].summary, "Moved Instance");
        assert_eq!(moved[1].start_timestamp, utc_ts(2026, 12, 11, 11, 30, 0));
        assert_eq!(moved[1].end_timestamp, Some(utc_ts(2026, 12, 11, 12, 30, 0)));
        assert_eq!(moved[1].recurrence_id, Some(utc_ts(2026, 12, 11, 9, 0, 0)));
        assert_eq!(moved[2].summary, "Regular Standup");
        assert_eq!(moved[2].start_timestamp, utc_ts(2026, 12, 12, 9, 0, 0));

        let cancelled: Vec<_> = events.iter().filter(|e| e.uid == "series-cancel").collect();
        assert_eq!(cancelled.len(), 2, "STATUS:CANCELLED override must suppress only that occurrence");
        assert_eq!(cancelled[0].start_timestamp, utc_ts(2026, 12, 10, 14, 0, 0));
        assert_eq!(cancelled[1].start_timestamp, utc_ts(2026, 12, 12, 14, 0, 0));
    }

    #[test]
    fn test_issue_46_rrule_dst_spring_forward_and_fall_back_wall_clock() {
        use chrono::Timelike;
        let ny = chrono_tz::America::New_York;

        // Spring-forward: 2026-03-08 in America/New_York (EST UTC-5 -> EDT UTC-4)
        let spring_ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:ny-spring
SUMMARY:NY Daily Spring
DTSTART;TZID=America/New_York:20260307T090000
DTEND;TZID=America/New_York:20260307T100000
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
END:VCALENDAR";
        let spring = parse_ics_in_window(
            spring_ics,
            &ny,
            utc_ts(2026, 3, 6, 0, 0, 0),
            utc_ts(2026, 3, 11, 0, 0, 0),
        );
        assert_eq!(spring.len(), 3);
        assert_eq!(spring[0].start_timestamp, utc_ts(2026, 3, 7, 14, 0, 0));
        assert_eq!(spring[1].start_timestamp, utc_ts(2026, 3, 8, 13, 0, 0));
        assert_eq!(spring[2].start_timestamp, utc_ts(2026, 3, 9, 13, 0, 0));
        assert_eq!(spring[1].start_timestamp - spring[0].start_timestamp, 23 * 3600);
        for ev in &spring {
            let local_dt = ny.timestamp_opt(ev.start_timestamp, 0).unwrap();
            assert_eq!(local_dt.hour(), 9);
            assert_eq!(local_dt.minute(), 0);
            assert_eq!(ev.end_timestamp.unwrap() - ev.start_timestamp, 3600);
        }

        // Fall-back: 2026-11-01 in America/New_York (EDT UTC-4 -> EST UTC-5)
        let fall_ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:ny-fall
SUMMARY:NY Daily Fall
DTSTART;TZID=America/New_York:20261031T090000
DTEND;TZID=America/New_York:20261031T100000
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
END:VCALENDAR";
        let fall = parse_ics_in_window(
            fall_ics,
            &ny,
            utc_ts(2026, 10, 30, 0, 0, 0),
            utc_ts(2026, 11, 4, 0, 0, 0),
        );
        assert_eq!(fall.len(), 3);
        assert_eq!(fall[0].start_timestamp, utc_ts(2026, 10, 31, 13, 0, 0));
        assert_eq!(fall[1].start_timestamp, utc_ts(2026, 11, 1, 14, 0, 0));
        assert_eq!(fall[2].start_timestamp, utc_ts(2026, 11, 2, 14, 0, 0));
        assert_eq!(fall[1].start_timestamp - fall[0].start_timestamp, 25 * 3600);
        for ev in &fall {
            let local_dt = ny.timestamp_opt(ev.start_timestamp, 0).unwrap();
            assert_eq!(local_dt.hour(), 9);
            assert_eq!(local_dt.minute(), 0);
            assert_eq!(ev.end_timestamp.unwrap() - ev.start_timestamp, 3600);
        }
    }

    #[test]
    fn test_issue_46_rrule_all_day_across_dst() {
        let ny = chrono_tz::America::New_York;

        let spring_ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:ad-spring
SUMMARY:All Day Spring
DTSTART;VALUE=DATE:20260307
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
END:VCALENDAR";
        let spring = parse_ics_in_window(
            spring_ics,
            &ny,
            utc_ts(2026, 3, 6, 0, 0, 0),
            utc_ts(2026, 3, 11, 0, 0, 0),
        );
        assert_eq!(spring.len(), 3);
        assert!(spring.iter().all(|e| e.all_day));
        // Mar 7: 24h (05:00Z -> 05:00Z)
        assert_eq!(spring[0].start_timestamp, utc_ts(2026, 3, 7, 5, 0, 0));
        assert_eq!(spring[0].end_timestamp, Some(utc_ts(2026, 3, 8, 5, 0, 0)));
        assert_eq!(spring[0].end_timestamp.unwrap() - spring[0].start_timestamp, 24 * 3600);
        // Mar 8: 23h (05:00Z -> 04:00Z)
        assert_eq!(spring[1].start_timestamp, utc_ts(2026, 3, 8, 5, 0, 0));
        assert_eq!(spring[1].end_timestamp, Some(utc_ts(2026, 3, 9, 4, 0, 0)));
        assert_eq!(spring[1].end_timestamp.unwrap() - spring[1].start_timestamp, 23 * 3600);
        // Mar 9: 24h (04:00Z -> 04:00Z)
        assert_eq!(spring[2].start_timestamp, utc_ts(2026, 3, 9, 4, 0, 0));
        assert_eq!(spring[2].end_timestamp, Some(utc_ts(2026, 3, 10, 4, 0, 0)));
        assert_eq!(spring[2].end_timestamp.unwrap() - spring[2].start_timestamp, 24 * 3600);

        let fall_ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:ad-fall
SUMMARY:All Day Fall
DTSTART;VALUE=DATE:20261031
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
END:VCALENDAR";
        let fall = parse_ics_in_window(
            fall_ics,
            &ny,
            utc_ts(2026, 10, 30, 0, 0, 0),
            utc_ts(2026, 11, 4, 0, 0, 0),
        );
        assert_eq!(fall.len(), 3);
        assert!(fall.iter().all(|e| e.all_day));
        // Oct 31: 24h (04:00Z -> 04:00Z)
        assert_eq!(fall[0].start_timestamp, utc_ts(2026, 10, 31, 4, 0, 0));
        assert_eq!(fall[0].end_timestamp, Some(utc_ts(2026, 11, 1, 4, 0, 0)));
        assert_eq!(fall[0].end_timestamp.unwrap() - fall[0].start_timestamp, 24 * 3600);
        // Nov 1: 25h (04:00Z -> 05:00Z)
        assert_eq!(fall[1].start_timestamp, utc_ts(2026, 11, 1, 4, 0, 0));
        assert_eq!(fall[1].end_timestamp, Some(utc_ts(2026, 11, 2, 5, 0, 0)));
        assert_eq!(fall[1].end_timestamp.unwrap() - fall[1].start_timestamp, 25 * 3600);
        // Nov 2: 24h (05:00Z -> 05:00Z)
        assert_eq!(fall[2].start_timestamp, utc_ts(2026, 11, 2, 5, 0, 0));
        assert_eq!(fall[2].end_timestamp, Some(utc_ts(2026, 11, 3, 5, 0, 0)));
        assert_eq!(fall[2].end_timestamp.unwrap() - fall[2].start_timestamp, 24 * 3600);
    }

    #[test]
    fn test_issue_46_rrule_unsupported_patterns_flagged_without_panic() {
        let utc = chrono::Utc;
        let win_start = utc_ts(2026, 12, 1, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 31, 23, 59, 59);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:unsup-monthly
SUMMARY:Monthly
DTSTART:20261205T090000Z
RRULE:FREQ=MONTHLY
END:VEVENT
BEGIN:VEVENT
UID:unsup-yearly
SUMMARY:Yearly
DTSTART:20261206T090000Z
RRULE:FREQ=YEARLY
END:VEVENT
BEGIN:VEVENT
UID:unsup-ordinal-byday
SUMMARY:Second Monday
DTSTART:20261207T090000Z
RRULE:FREQ=WEEKLY;BYDAY=2MO
END:VEVENT
BEGIN:VEVENT
UID:unsup-bymonthday
SUMMARY:ByMonthDay
DTSTART:20261208T090000Z
RRULE:FREQ=DAILY;BYMONTHDAY=15
END:VEVENT
BEGIN:VEVENT
UID:unsup-interval-zero
SUMMARY:Zero Interval
DTSTART:20261209T090000Z
RRULE:FREQ=DAILY;INTERVAL=0
END:VEVENT
BEGIN:VEVENT
UID:unsup-count-and-until
SUMMARY:Count Plus Until
DTSTART:20261210T090000Z
RRULE:FREQ=DAILY;COUNT=3;UNTIL=20261220T090000Z
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_in_window(ics, &utc, win_start, win_end);
        let expected_uids = [
            "unsup-monthly",
            "unsup-yearly",
            "unsup-ordinal-byday",
            "unsup-bymonthday",
            "unsup-interval-zero",
            "unsup-count-and-until",
        ];

        assert_eq!(events.len(), expected_uids.len());
        for uid in expected_uids {
            let matches: Vec<_> = events.iter().filter(|e| e.uid == uid).collect();
            assert_eq!(matches.len(), 1, "{uid} must appear exactly once");
            assert!(
                matches[0].recurrence_unsupported,
                "{uid} must set recurrence_unsupported == true"
            );
        }
    }

    #[test]
    fn test_issue_46_rrule_deduplication_and_deterministic_ordering() {
        let utc = chrono::Utc;
        let win_start = utc_ts(2026, 12, 9, 0, 0, 0);
        let win_end = utc_ts(2026, 12, 13, 0, 0, 0);

        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:late-event
SUMMARY:Late
DTSTART:20261212T150000Z
END:VEVENT
BEGIN:VEVENT
UID:same-time-a
SUMMARY:Same Time A
DTSTART:20261210T090000Z
END:VEVENT
BEGIN:VEVENT
UID:dup-event
SUMMARY:Dup First
DTSTART:20261210T100000Z
END:VEVENT
BEGIN:VEVENT
UID:dup-event
SUMMARY:Dup Second
DTSTART:20261210T100000Z
END:VEVENT
BEGIN:VEVENT
UID:same-time-b
SUMMARY:Same Time B
DTSTART:20261210T090000Z
END:VEVENT
BEGIN:VEVENT
UID:rec-dedup
SUMMARY:Master
DTSTART:20261211T090000Z
RRULE:FREQ=DAILY;COUNT=2
END:VEVENT
BEGIN:VEVENT
UID:rec-dedup
SUMMARY:Override First
RECURRENCE-ID:20261211T090000Z
DTSTART:20261211T090000Z
END:VEVENT
BEGIN:VEVENT
UID:rec-dedup
SUMMARY:Override Winner
RECURRENCE-ID:20261211T090000Z
DTSTART:20261211T090000Z
END:VEVENT
END:VCALENDAR";

        let run1 = parse_ics_in_window(ics, &utc, win_start, win_end);
        let run2 = parse_ics_in_window(ics, &utc, win_start, win_end);
        assert_eq!(run1, run2, "output ordering must be deterministic across runs");

        // Monotonic non-decreasing start_timestamp
        for pair in run1.windows(2) {
            assert!(pair[0].start_timestamp <= pair[1].start_timestamp);
        }

        // No duplicate (uid, recurrence_id_or_start) keys
        let mut keys = HashSet::new();
        for ev in &run1 {
            let key = (ev.uid.clone(), ev.recurrence_id.unwrap_or(ev.start_timestamp));
            assert!(keys.insert(key), "duplicate event key found for {}", ev.uid);
        }

        let summary_seq: Vec<(&str, &str)> = run1
            .iter()
            .map(|e| (e.uid.as_str(), e.summary.as_str()))
            .collect();
        assert_eq!(
            summary_seq,
            vec![
                ("same-time-a", "Same Time A"),
                ("same-time-b", "Same Time B"),
                ("dup-event", "Dup First"),
                ("rec-dedup", "Override Winner"),
                ("rec-dedup", "Master"),
                ("late-event", "Late"),
            ]
        );
    }

    fn make_test_event(
        uid: &str,
        start_timestamp: i64,
        end_timestamp: Option<i64>,
        all_day: bool,
        recurrence_id: Option<i64>,
    ) -> CalendarEvent {
        CalendarEvent {
            uid: uid.into(),
            summary: format!("Meeting {uid}"),
            description: None,
            location: None,
            start_timestamp,
            end_timestamp,
            all_day,
            recurrence_unsupported: false,
            recurrence_id,
            meeting_url: None,
        }
    }

    #[test]
    fn test_issue_50_meeting_url_priority_and_valarm_ignored() {
        let ics = "\
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:prio-1
SUMMARY:All Sources
X-GOOGLE-CONFERENCE:https://meet.google.com/aaa-bbbb-ccc
CONFERENCE;VALUE=URI;FEATURE=VIDEO:https://zoom.us/j/111
URL;VALUE=URI:https://teams.microsoft.com/l/meetup-join/1
LOCATION:https://webex.com/meet/loc
DESCRIPTION:https://jitsi.org/desc
DTSTART:20261220T090000Z
END:VEVENT
BEGIN:VEVENT
UID:prio-2
SUMMARY:Conference Beats Url
X-GOOGLE-CONFERENCE:http://insecure.google.com/skip
CONFERENCE;FEATURE=PHONE:tel:+1234567890
CONFERENCE;VALUE=URI;FEATURE=VIDEO:https://zoom.us/j/222
URL:https://teams.microsoft.com/l/meetup-join/2
LOCATION:https://webex.com/meet/loc2
DESCRIPTION:https://jitsi.org/desc2
DTSTART:20261220T100000Z
END:VEVENT
BEGIN:VEVENT
UID:prio-3
SUMMARY:Url Beats Location
URL:https://teams.microsoft.com/l/meetup-join/3
LOCATION:https://webex.com/meet/loc3
DESCRIPTION:https://jitsi.org/desc3
DTSTART:20261220T110000Z
END:VEVENT
BEGIN:VEVENT
UID:prio-4
SUMMARY:Location Beats Description
LOCATION:Room 4 (https://webex.com/meet/loc4), bring laptop
DESCRIPTION:Backup https://jitsi.org/desc4
DTSTART:20261220T120000Z
END:VEVENT
BEGIN:VEVENT
UID:prio-5
SUMMARY:Description Fallback
DESCRIPTION:Join via <https://jitsi.org/desc5>; notes follow.
DTSTART:20261220T130000Z
END:VEVENT
BEGIN:VEVENT
UID:no-link
SUMMARY:In Person
LOCATION:Ruang Nusantara
DESCRIPTION:Offline sync only, skip http://insecure.local/room
BEGIN:VALARM
X-GOOGLE-CONFERENCE:https://meet.google.com/alarm-only
CONFERENCE:https://zoom.us/j/alarm
URL:https://teams.microsoft.com/alarm
LOCATION:https://webex.com/alarm
DESCRIPTION:https://jitsi.org/alarm
END:VALARM
DTSTART:20261220T140000Z
END:VEVENT
END:VCALENDAR";

        let events = parse_ics_with_tz(ics, &chrono::Utc);
        let url_of = |uid: &str| {
            events
                .iter()
                .find(|e| e.uid == uid)
                .unwrap()
                .meeting_url
                .as_deref()
        };

        assert_eq!(url_of("prio-1"), Some("https://meet.google.com/aaa-bbbb-ccc"));
        assert_eq!(url_of("prio-2"), Some("https://zoom.us/j/222"));
        assert_eq!(
            url_of("prio-3"),
            Some("https://teams.microsoft.com/l/meetup-join/3")
        );
        assert_eq!(url_of("prio-4"), Some("https://webex.com/meet/loc4"));
        assert_eq!(url_of("prio-5"), Some("https://jitsi.org/desc5"));
        assert_eq!(url_of("no-link"), None);
    }

    #[test]
    fn test_issue_50_validate_https_meeting_url_strict() {
        assert_eq!(
            validate_https_meeting_url("https://meet.google.com/abc-defg-hij"),
            Some("https://meet.google.com/abc-defg-hij".into())
        );
        assert_eq!(
            validate_https_meeting_url("HTTPS://Zoom.US/j/12345?pwd=AbC"),
            Some("https://Zoom.US/j/12345?pwd=AbC".into())
        );
        assert_eq!(
            validate_https_meeting_url("https://meet.example.com:8443/room#top"),
            Some("https://meet.example.com:8443/room#top".into())
        );

        for rejected in [
            "",
            "http://meet.google.com/abc",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "data:text/html,<script>alert(1)</script>",
            "mailto:user@example.com",
            "tel:+62812345678",
            "https://user:pass@meet.google.com/abc",
            "https://user@meet.google.com/abc",
            "https://meet.google.com/a b",
            "https://meet.google.com/a\tb",
            "https://meet.google.com/a\nb",
            " https://meet.google.com/abc",
            "https://meet.google.com/abc\"x",
            "https://meet.google.com/abc'x",
            "https://meet.google.com/abc<x",
            "https://meet.google.com/abc>x",
            "https://meet.google.com/abc`x",
            "https://meet.google.com/abc\\x",
            "https://",
            "https:///path",
            "https://...",
            "https://.",
            "https://---",
            "https://foo..bar/room",
            "https://-bad.example.com/room",
            "https://bad-.example.com/room",
            "https://example.com:/room",
            "https://example.com:0/room",
            "https://example.com:65536/room",
        ] {
            assert_eq!(
                validate_https_meeting_url(rejected),
                None,
                "expected rejection for {rejected:?}"
            );
        }

        // Trailing prose punctuation trimmed when extracting from free text
        assert_eq!(
            extract_meeting_url_from_text("See (https://meet.google.com/abc-def)."),
            Some("https://meet.google.com/abc-def".into())
        );
        assert_eq!(
            extract_meeting_url_from_text("<https://zoom.us/j/999>,;"),
            Some("https://zoom.us/j/999".into())
        );
    }

    #[test]
    fn test_issue_50_meeting_url_domain() {
        assert_eq!(
            meeting_url_domain("https://www.Zoom.US:443/j/123?pwd=xyz#join"),
            Some("zoom.us".into())
        );
        assert_eq!(
            meeting_url_domain("https://meet.google.com/abc-def-ghi"),
            Some("meet.google.com".into())
        );
        assert_eq!(
            meeting_url_domain("HTTPS://WWW.Teams.Microsoft.com/l/meetup-join/1"),
            Some("teams.microsoft.com".into())
        );
        assert_eq!(meeting_url_domain("http://www.zoom.us/j/123"), None);
        assert_eq!(meeting_url_domain("https://user:pass@zoom.us/j/123"), None);
    }

    #[test]
    fn test_issue_50_occurrence_key_and_end_or_default() {
        let ev1 = make_test_event("standup", 1_000, None, false, Some(1_000));
        let ev2 = make_test_event("standup", 87_400, None, false, Some(87_400));
        let ev_rescheduled = make_test_event("standup", 2_800, None, false, Some(1_000));
        let all_day = make_test_event("holiday", 1_000, None, true, None);
        let explicit = make_test_event("sync", 1_000, Some(4_600), false, None);

        assert_ne!(ev1.occurrence_key(), ev2.occurrence_key());
        assert_ne!(ev1.occurrence_key(), ev_rescheduled.occurrence_key());
        assert_eq!(ev1.occurrence_key(), "standup@1000@1000");
        assert_eq!(ev_rescheduled.occurrence_key(), "standup@1000@2800");
        assert_eq!(all_day.occurrence_key(), "holiday@0@1000");

        assert_eq!(ev1.end_or_default(), 2_800);
        assert_eq!(all_day.end_or_default(), 87_400);
        assert_eq!(explicit.end_or_default(), 4_600);
    }

    #[test]
    fn test_issue_50_due_calendar_reminders_wait_and_prune() {
        let now = 10_000;
        let soon_b = make_test_event("soon-b", now + 240, Some(now + 2_040), false, None);
        let soon_a = make_test_event("soon-a", now + 60, Some(now + 1_860), false, None);
        let all_day = make_test_event("all-day", now, None, true, None);
        let ended = make_test_event("ended", now - 2_000, Some(now), false, None);
        let already = make_test_event("already", now + 120, Some(now + 1_920), false, None);
        let later = make_test_event("later", now + 600, Some(now + 2_400), false, None);

        let events = vec![soon_b.clone(), all_day, ended, already.clone(), soon_a.clone(), later];
        let mut state = CalendarReminderState::default();
        state.notified.insert(already.occurrence_key(), now - 60);

        // lead_minutes == 0 disables reminders and wait calculation
        assert!(due_calendar_reminders(&events, &state, now, 0).is_empty());
        assert_eq!(next_calendar_reminder_wait_ms(&events, &state, now, 0), None);

        // Both closely spaced meetings are returned sorted by start_timestamp
        let due = due_calendar_reminders(&events, &state, now, 5);
        let due_uids: Vec<&str> = due.iter().map(|e| e.uid.as_str()).collect();
        assert_eq!(due_uids, vec!["soon-a", "soon-b"]);
        assert_eq!(next_calendar_reminder_wait_ms(&events, &state, now, 5), Some(0));

        // Once both are notified, next wait points to `later` (starts in 600s, lead 300s => wait 300s)
        state.notified.insert(soon_a.occurrence_key(), now);
        state.notified.insert(soon_b.occurrence_key(), now);
        assert!(due_calendar_reminders(&events, &state, now, 5).is_empty());
        assert_eq!(
            next_calendar_reminder_wait_ms(&events, &state, now, 5),
            Some(300_000)
        );

        // Rescheduled meeting with same uid/recurrence_id re-fires cleanly
        let rescheduled = [make_test_event("soon-a", now + 180, Some(now + 1_980), false, None)];
        let rescheduled_due = due_calendar_reminders(&rescheduled, &state, now, 5);
        assert_eq!(rescheduled_due.len(), 1);

        // Prune removes entries older than max_age_sec (7 days)
        let seven_days = 7 * 86_400;
        let old_key = "old@0@1".to_string();
        let edge_key = "edge@0@2".to_string();
        state.notified.insert(old_key.clone(), now - seven_days - 1);
        state.notified.insert(edge_key.clone(), now - seven_days);
        state.prune(now, seven_days);
        assert!(!state.notified.contains_key(&old_key));
        assert!(state.notified.contains_key(&edge_key));
        assert!(state.notified.contains_key(&soon_a.occurrence_key()));
    }
}
