//! Logika murni Noktah.
//!
//! Tidak ada `egui` dan tidak ada `windows` di sini, supaya seluruh aturan
//! permainan bisa diuji di mesin apa pun tanpa membuka jendela.

pub mod calendar;
pub mod format;
pub mod i18n;
pub mod lrc;
pub mod lyric_prefs;
pub mod lyrics;
pub mod model;
pub mod pill;
pub mod reminders;
pub mod settings;
pub mod theme_preset;
pub mod tile;
pub mod translit;

pub use calendar::{
    due_calendar_reminders, meeting_url_domain, next_calendar_reminder_wait_ms,
    validate_https_meeting_url, CalendarEvent, CalendarReminderState,
};
pub use lyric_prefs::{LyricPrefsStore, LyricSource, PinnedLyric, TrackLyricPrefs};
pub use model::{
    ChatMessage, FocusTaskSummary, MediaState, PomodoroMode, PomodoroPrompt, PomodoroState,
    Scratchpad, Todo, WaterState, WeatherNow, SLEEP_GAP_THRESHOLD_SECS,
};
pub use reminders::{ReminderHistoryEntry, ReminderOutcome, MAX_REMINDER_HISTORY};
pub use settings::{
    Accent, DefaultPage, HomeWidget, Lang, LyricTranslateTarget, MiniPreset, MonitorMode, Provider,
    Settings,
};
pub use theme_preset::ThemePreset;
pub use tile::{CustomTile, TileStore, TileTone};
