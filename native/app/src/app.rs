//! Keadaan utama aplikasi Noktah dan definisi struktur data.
//!
//! Logika per-metode telah didelegasikan ke submodul di `crate::presentation::shell`:
//! - `persistence`: sinkronisasi berkas data & penyimpanan ter-debounce
//! - `sync`: polling worker SMTC, AI, lirik, cuaca
//! - `render`: shell notch, panel, jendela setelan
//! - `frame`: siklus hidup per-frame (`eframe::App`)

use crate::infrastructure::ai::{self, AiHandle};
use crate::infrastructure::audio::AudioHandle;
use crate::infrastructure::lyrics_client::{self, LyricsHandle};
use crate::infrastructure::music::{self, MusicHandle};
use crate::infrastructure::platform::Hover;
use crate::infrastructure::secret;
use crate::infrastructure::store;
use crate::infrastructure::sys::SysSampler;
use crate::infrastructure::weather::{self, WeatherHandle};
use crate::presentation::icons;
use crate::presentation::spring::*;
use crate::presentation::theme::Theme;
use eframe::egui;
use noktah_core::{
    i18n, lrc,
    lyric_prefs::{self, LyricPrefsStore, LyricSource, PinnedLyric, TrackLyricPrefs},
    model::{ChatMessage, MediaState, PomodoroState, Scratchpad, Todo},
    settings::{DefaultPage, Lang, Settings},
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

/// Permintaan izin tool dari satu sesi agent yang mengantre secara FIFO.
pub struct QueuedPermission {
    pub request: noktah_core::model::PermissionRequest,
    pub responder: std::sync::mpsc::SyncSender<noktah_core::model::PermissionDecision>,
}

/// Pengingat tugas yang sedang ditampilkan di banner/toast Notch.
#[derive(Clone, Debug)]
pub struct ActiveReminder {
    pub task_id: String,
    pub text: String,
    pub shown_at: Instant,
}

/// Sub-tampilan aktif di dalam halaman Tugas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TasksView {
    #[default]
    Tasks,
    History,
    Notes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    General,
    Display,
    Appearance,
    Music,
    Todo,
    Pomodoro,
    Ai,
    About,
}

pub struct Noktah {
    pub open: Spring,
    /// Tinggi punya pegas sendiri yang lebih lambat — inilah yang membuat
    /// bentuknya terasa melar dan mengendur, bukan kaku seperti satu kotak.
    pub open_h: Spring,
    pub(crate) hovered: bool,
    pub hover: Arc<Hover>,
    pub renderer: String,
    pub frames: u32,
    pub(crate) last_frame: Instant,
    pub anim: Instant,
    /// Target seek yang belum dikonfirmasi SMTC. `Some((target_ms, saat))`:
    /// slider ditahan di target ini supaya tidak memantul ke posisi lama
    /// sebelum update posisi baru datang (siklus SMTC ≤ 500 ms).
    pub seek_at: Option<(i64, std::time::Instant)>,

    pub settings: Settings,
    pub theme: Theme,

    pub sys: SysSampler,
    pub(crate) stats_at: Instant,

    pub todos: Vec<Todo>,
    pub todo_input: String,
    pub scratchpad: Scratchpad,
    pub(crate) notes_save_at: Option<Instant>,
    pub(crate) tasks_view: TasksView,
    pub selected_task_id: Option<String>,

    pub media: MediaState,
    /// Waktu sejak sesi media aktif mulai berstatus pause (`!playing`), untuk
    /// meredam jeda singkat `< 350 ms` saat lompat lagu (`Next`/`Prev`).
    pub(crate) media_paused_since: Option<Instant>,
    pub lyrics: Vec<lrc::LrcLine>,
    pub lyrics_synced: bool,
    pub lyrics_status: LyricsStatus,
    pub lyrics_provider: String,
    pub lyric_prefs: LyricPrefsStore,
    pub(crate) lyric_prefs_save_at: Option<Instant>,
    pub(crate) music_menu_open: bool,
    pub(crate) music_pins_open: bool,
    pub(crate) local_lrc_path_input: String,
    pub music: MusicHandle,
    pub lyrics_client: LyricsHandle,
    pub art: Option<egui::TextureHandle>,
    pub(crate) art_for: String,
    pub(crate) lyrics_for: String,
    pub(crate) lyrics_req_gen: u64,
    pub chat: Vec<ChatMessage>,
    pub chat_input: String,
    pub ai: AiHandle,
    pub api_key: String,
    pub api_key_input: String,
    pub ai_busy: bool,
    pub weather: WeatherHandle,
    pub weather_now: Option<noktah_core::model::WeatherNow>,
    pub(crate) weather_city: String,
    /// Kuota Antigravity dari 9Router. `None` sampai pembacaan pertama selesai
    /// — dibedakan dari snapshot kosong, yang berarti "sudah dibaca, gagal".
    pub quota: Option<crate::infrastructure::quota::QuotaSnapshot>,
    pub quota_worker: crate::infrastructure::quota::QuotaHandle,
    pub updater: crate::infrastructure::updater::UpdaterHandle,
    pub update_status: crate::infrastructure::updater::UpdateStatus,
    pub reduce_motion: bool,
    /// 0 = baris minimized biasa, 1 = garis tipis. Dianimasikan, bukan boolean,
    /// supaya transisi antar-lagu bisa mengecil lalu membesar kembali.
    pub minimal_mix: Spring,
    /// Kapan transisi antar-lagu mulai. `None` = tidak sedang transisi.
    pub(crate) transisi_at: Option<Instant>,
    /// Sneak peek: sampai kapan pill ditahan menampilkan lagu baru.
    /// `None` = tidak sedang peek.
    pub(crate) peek_until: Option<Instant>,
    /// Kapan kursor mulai diam di atas notch. `None` = tidak hover.
    /// Hover intent: panel hanya membuka setelah jeda ini terpenuhi —
    /// keluhan #1 pengguna aplikasi notch adalah expand tidak sengaja.
    pub(crate) hover_since: Option<Instant>,
    pub(crate) glass_tex: Option<egui::TextureHandle>,
    pub(crate) blur_worker: crate::infrastructure::blur::BlurHandle,
    pub(crate) glass_has_capture: bool,
    pub(crate) glass_in_flight: bool,
    pub(crate) glass_gen: u64,
    pub(crate) glass_dirty: bool,
    pub(crate) custom_accent_input: String,
    /// Kapan pengguna terakhir menggeser atau memilih lirik.
    pub lyric_manual_at: Instant,
    pub album_accent: Option<egui::Color32>,
    pub scrubber_expand: Spring,
    pub lyrics_anim: Spring,
    /// Halaman yang terakhir digambar; beda dengan `current_page` = baru berganti.
    pub(crate) page_shown: Option<NotchPage>,
    /// Halaman yang sedang bergeser keluar, dengan arah geser (+1 = halaman
    /// baru datang dari kanan).
    pub(crate) page_leaving: Option<(NotchPage, f32)>,
    /// Arah paksa untuk pergantian berikutnya (chevron yang memutar dari
    /// halaman terakhir ke pertama tetap bergeser searah tombolnya).
    pub(crate) page_dir_hint: Option<f32>,
    /// Simpangan halaman aktif dari tempatnya, dalam satuan lebar halaman.
    pub(crate) page_slide: Spring,
    /// Posisi garis penanda navbar, dalam satuan indeks tab.
    pub(crate) nav_bar_pos: Spring,
    /// Detik berjalan di dalam baris lirik aktif, untuk menggulir lirik panjang
    /// di baris minimized. Maju per frame supaya koreksi posisi SMTC yang kecil
    /// tidak membuat teks tersendat.
    pub(crate) mini_lyric_clock: f32,
    /// 0 = pemutar + lirik, 1 = lirik memenuhi halaman Musik.
    pub lyrics_full_anim: Spring,
    /// Lebar baris minimized ikut dianimasikan: saat lagu mulai diputar
    /// isinya bertambah dan lebarnya melompat 193 → 489 px. Tanpa pegas,
    /// lompatan itu terlihat kasar.
    pub pill: Spring,
    pub last_active_lyric: Option<usize>,
    pub lyric_line_active_at: Instant,
    pub lyric_scroll_pos: f32,
    pub lyric_target_scroll: f32,
    /// Posisi baris aktif lirik sebagai indeks pecahan (mis. 6.3 = 30% dari
    /// baris 6 menuju baris 7). Menggantikan lompatan t_trans karena spring
    /// membawa kecepatan: posisi mengalir lewat batas baris, sehingga pusat
    /// kolom dan target gulir ikut bergerak mulus.
    pub lyric_anim_pos: Spring,
    pub mini_prev_lyric: Option<String>,
    pub mini_curr_lyric: Option<String>,
    pub mini_lyric_at: Instant,
    pub(crate) bands: AudioHandle,
    pub levels: [f32; 4],

    pub banner: Option<(String, Instant)>,
    pub reminder_queue: VecDeque<String>,
    pub active_reminder: Option<ActiveReminder>,
    pub reminder_history: Vec<noktah_core::ReminderHistoryEntry>,
    pub(crate) dnd_was_active: bool,
    pub pending_dnd_summary: Vec<String>,
    pub(crate) save_at: Option<Instant>,
    pub(crate) settings_epoch: u64,
    pub(crate) ask_epoch: u64,
    pub(crate) persist_gen: u64,
    pub(crate) shutdown_snapshot_gen: u64,
    pub(crate) shutdown_attempt_id: u64,
    pub(crate) active_shutdown_attempt: Option<u64>,
    pub(crate) shutdown_pending: bool,
    pub(crate) shutdown_staged_restart: bool,
    pub(crate) shutdown_started_at: Option<Instant>,
    pub(crate) shutdown_gate: Option<Arc<crate::infrastructure::bg_io::ShutdownGate>>,
    pub(crate) quit_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(crate) allow_force_quit_until: Option<Instant>,
    pub lang: Lang,
    /// Buka jendela/screen setelan baru sekunder.
    pub show_settings: bool,
    pub(crate) settings_tab: SettingsTab,
    /// 0 = dock menganggur (tiga garis), 1 = dock terbuka penuh.
    ///
    /// Dianimasikan, bukan boolean: tinggi menu navigasi tumbuh ke bawah
    /// dari shell dasar tanpa menggeser atau menyempitkan isi halaman.
    pub dock_open: Spring,
    /// Kapan kursor mulai masuk ke daerah dock. `None` = tidak hover.
    pub(crate) dock_hover_since: Option<Instant>,
    /// Kapan kursor terakhir terlihat di daerah dock. Dipakai menahan dock
    /// tetap terbuka selama kursor bergerak dari strip menuju ikon.
    pub(crate) dock_linger: Instant,
    /// Halaman aktif di notch (mengikuti varian `NotchPage`: Home, Music, Pomodoro, Tasks, System, Ask, Agent).
    pub current_page: NotchPage,
    pub pomodoro: PomodoroState,
    pub is_charging: bool,
    pub battery_pct: u8,
    pub last_power_check: Instant,
    pub last_pomodoro_tick: Instant,
    pub last_pomodoro_wall_sec: i64,
    pub focus_recap_mode: bool,
    pub(crate) idle_since: Option<Instant>,
    pub(crate) trimmed: bool,
    pub(crate) suppress_hover: bool,
    pub(crate) notch_drag: crate::infrastructure::platform::NotchDragPhase,
    pub(crate) drag_suppress_click: bool,
    pub(crate) confirm_reset_at: Option<Instant>,
    pub(crate) show_diag_logs: bool,
    pub(crate) diag_logs_cache: String,
    pub agent: noktah_core::model::AgentState,
    pub mascot: crate::presentation::mascot::MascotState,
    pub pending_permissions: VecDeque<QueuedPermission>,
    pub ipc: crate::infrastructure::ipc::IpcHandle,
    pub calendar_events: Vec<noktah_core::CalendarEvent>,
    pub calendar_error: Option<String>,
    pub(crate) calendar_path: String,
    pub last_calendar_check: Instant,
    pub(crate) calendar_worker: crate::infrastructure::calendar_worker::CalendarHandle,
    pub(crate) calendar_debounce_at: Option<Instant>,
    pub calendar_reminders: noktah_core::CalendarReminderState,
    pub calendar_reminder_queue: VecDeque<(String, String)>,
    pub active_calendar_reminder: Option<(String, String, Instant)>,
    pub file_shelf: Vec<crate::presentation::widgets::ShelfFile>,
    pub last_audio_dev_name: Option<String>,
    pub custom_tiles: noktah_core::TileStore,
    pub(crate) system_tiles_mode: bool,
    pub(crate) bg_io: crate::infrastructure::bg_io::BgIoHandle,
    pub(crate) hook_path_cached: Option<bool>,
    pub(crate) hook_path_checking: bool,
    pub(crate) hook_path_busy: bool,
    pub(crate) cjk_fonts_rx: Option<std::sync::mpsc::Receiver<Vec<(String, Vec<u8>)>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotchPage {
    Home = 0,
    Music = 1,
    Pomodoro = 2,
    Tasks = 3,
    System = 4,
    Ask = 5,
    Agent = 6,
}

impl NotchPage {
    /// Semua halaman dalam urutan enum (bukan urutan navbar yang bisa diatur).
    pub(crate) const ALL: [NotchPage; 7] = [
        NotchPage::Home,
        NotchPage::Music,
        NotchPage::Pomodoro,
        NotchPage::Tasks,
        NotchPage::System,
        NotchPage::Ask,
        NotchPage::Agent,
    ];

    /// Halaman yang bisa dicapai lewat tombol chevron, **dalam urutan yang
    /// sama persis dengan ikon di bilah bawah**.
    ///
    /// Sebelumnya ada dua sumber urutan yang berbeda: bilah bawah menampilkan
    /// Music, Focus, Tasks, System, Ask sementara `prev()`/`next()` memutar
    /// Music, Tasks, Pomodoro, System. Menekan chevron kanan dari Music
    /// melompati Focus dan mendarat di Tasks — terlihat seperti tombol yang
    /// mengacak urutan. Satu daftar, satu sumber kebenaran.
    #[cfg(test)]
    pub const SWITCHER: [NotchPage; 7] = [
        NotchPage::Home,
        NotchPage::Music,
        NotchPage::Pomodoro,
        NotchPage::Tasks,
        NotchPage::System,
        NotchPage::Ask,
        NotchPage::Agent,
    ];

    /// Jumlah halaman yang ikut siklus chevron.
    #[cfg(test)]
    pub const COUNT: usize = Self::SWITCHER.len();

    pub fn icon(&self) -> icons::Icon {
        match self {
            NotchPage::Music => icons::Icon::Music,
            NotchPage::Tasks => icons::Icon::Tasks,
            NotchPage::Pomodoro => icons::Icon::Focus,
            NotchPage::System => icons::Icon::System,
            NotchPage::Home => icons::Icon::Home,
            NotchPage::Ask => icons::Icon::AI,
            NotchPage::Agent => icons::Icon::Bolt,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LyricsStatus {
    Idle,
    Searching,
    Found,
    NotFound,
}

impl Noktah {
    /// Mengembalikan daftar halaman navigasi yang diaktifkan oleh pengguna di setelan.
    /// Selalu menjamin minimal 1 halaman aktif (fallback ke Home).
    pub fn active_nav_pages(&self) -> Vec<NotchPage> {
        let mut pages = Vec::with_capacity(7);
        if self.settings.nav_home {
            pages.push(NotchPage::Home);
        }
        if self.settings.nav_music {
            pages.push(NotchPage::Music);
        }
        if self.settings.nav_pomodoro {
            pages.push(NotchPage::Pomodoro);
        }
        if self.settings.nav_tasks {
            pages.push(NotchPage::Tasks);
        }
        if self.settings.nav_system {
            pages.push(NotchPage::System);
        }
        if self.settings.nav_ask {
            pages.push(NotchPage::Ask);
        }
        if self.settings.nav_agent {
            pages.push(NotchPage::Agent);
        }

        if pages.is_empty() {
            pages.push(NotchPage::Home);
        }
        pages
    }

    /// Halaman sebelumnya dalam siklus navigasi aktif.
    pub fn prev_nav_page(&self) -> NotchPage {
        let pages = self.active_nav_pages();
        if let Some(pos) = pages.iter().position(|p| *p == self.current_page) {
            if pos == 0 {
                pages[pages.len() - 1]
            } else {
                pages[pos - 1]
            }
        } else {
            pages[0]
        }
    }

    /// Halaman berikutnya dalam siklus navigasi aktif.
    pub fn next_nav_page(&self) -> NotchPage {
        let pages = self.active_nav_pages();
        if let Some(pos) = pages.iter().position(|p| *p == self.current_page) {
            if pos + 1 < pages.len() {
                pages[pos + 1]
            } else {
                pages[0]
            }
        } else {
            pages[0]
        }
    }

    pub fn is_lyrics_synced(&self) -> bool {
        !self.lyrics.is_empty() && (self.lyrics_synced || self.lyrics.iter().any(|l| l.time >= 0.0))
    }

    pub fn current_track_key(&self) -> Option<String> {
        if !self.media.active {
            return None;
        }
        if self.media.title.trim().is_empty() && self.media.artist.trim().is_empty() {
            return None;
        }
        Some(lyric_prefs::track_key(&self.media.title, &self.media.artist))
    }

    pub fn current_track_prefs(&self) -> Option<&TrackLyricPrefs> {
        let key = self.current_track_key()?;
        self.lyric_prefs.get(&key)
    }

    pub fn effective_lyric_offset_ms(&self) -> i64 {
        match self.current_track_key() {
            Some(key) => lyric_prefs::effective_offset_ms(
                &self.lyric_prefs,
                &key,
                self.settings.lyric_offset_ms,
            ),
            None => lyric_prefs::clamp_offset_ms(self.settings.lyric_offset_ms),
        }
    }

    pub fn set_track_offset_ms(&mut self, val: i64) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        let clamped = lyric_prefs::clamp_offset_ms(val);
        self.lyric_prefs.entry(key).or_default().offset_ms = Some(clamped);
        self.save_lyric_prefs();
    }

    pub fn reset_track_offset_ms(&mut self) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        if let Some(entry) = self.lyric_prefs.get_mut(&key) {
            entry.offset_ms = None;
            if entry.is_empty() {
                self.lyric_prefs.remove(&key);
            }
            self.save_lyric_prefs();
        }
    }

    pub(crate) fn clear_track_lyric_override(&mut self) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        let prev_source = match self.lyric_prefs.get_mut(&key) {
            Some(entry) => {
                let prev = entry.source;
                entry.offset_ms = None;
                entry.source = LyricSource::Auto;
                if entry.is_empty() {
                    self.lyric_prefs.remove(&key);
                }
                prev
            }
            None => return,
        };
        self.save_lyric_prefs();
        if prev_source != LyricSource::Auto && self.media.active && self.settings.lyrics_enabled {
            let track = format!("{}|{}", self.media.title, self.media.artist);
            self.lyrics_for = track.clone();
            self.lyrics_status = LyricsStatus::Searching;
            self.lyrics_provider.clear();
            self.lyrics.clear();
            self.lyrics_synced = false;
            self.lyric_scroll_pos = 0.0;
            self.lyric_target_scroll = 0.0;
            self.last_active_lyric = None;
            self.mini_prev_lyric = None;
            self.mini_curr_lyric = None;
            let req = self.build_lyrics_request(track);
            let _ = self.lyrics_client.tx.send(req);
        }
    }

    pub(crate) fn local_lrc_error_key(code: &'static str) -> &'static str {
        match code {
            "local_lrc_empty" => "music.lrc_err_empty",
            "local_lrc_too_large" => "music.lrc_err_too_large",
            "local_lrc_invalid" => "music.lrc_err_invalid",
            "local_lrc_not_lrc" => "music.lrc_err_not_lrc",
            "no_active_track" => "music.no_active_track",
            _ => "music.lrc_err_read",
        }
    }

    pub(crate) fn apply_local_lrc_lines(&mut self, mut lines: Vec<lrc::LrcLine>) {
        if self.settings.lyrics_romaji {
            lyrics_client::apply_local_romaji(&mut lines);
        }
        self.lyrics = lines;
        self.lyrics_synced = true;
        self.lyrics_status = LyricsStatus::Found;
        self.lyrics_provider = LyricSource::LocalLrc.provider_name().to_string();
        self.lyric_scroll_pos = 0.0;
        self.lyric_target_scroll = 0.0;
        self.last_active_lyric = None;
        self.mini_prev_lyric = None;
        self.mini_curr_lyric = None;
        // Naikkan generasi agar respons jaringan usang tidak menimpa lirik lokal.
        self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
        self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
    }

    pub fn set_track_lyric_source(&mut self, src: LyricSource) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        let local_raw = {
            let entry = self.lyric_prefs.entry(key.clone()).or_default();
            entry.source = src;
            let raw = entry.local_lrc_raw.clone();
            if entry.is_empty() {
                self.lyric_prefs.remove(&key);
            }
            raw
        };
        self.save_lyric_prefs();

        if src == LyricSource::LocalLrc {
            if let Some(raw) = local_raw {
                match lyric_prefs::parse_local_lrc_strict(&raw) {
                    Ok(lines) => {
                        self.lyrics_for = format!("{}|{}", self.media.title, self.media.artist);
                        self.apply_local_lrc_lines(lines);
                    }
                    Err(code) => {
                        self.banner = Some((
                            i18n::t(self.lang, Self::local_lrc_error_key(code)).to_string(),
                            Instant::now(),
                        ));
                    }
                }
            } else {
                self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
                self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
            }
        } else if self.media.active && self.settings.lyrics_enabled {
            let track = format!("{}|{}", self.media.title, self.media.artist);
            self.lyrics_for = track.clone();
            self.lyrics_status = LyricsStatus::Searching;
            self.lyrics_provider.clear();
            self.lyrics.clear();
            self.lyrics_synced = false;
            self.lyric_scroll_pos = 0.0;
            self.lyric_target_scroll = 0.0;
            self.last_active_lyric = None;
            self.mini_prev_lyric = None;
            self.mini_curr_lyric = None;
            let req = self.build_lyrics_request(track);
            let _ = self.lyrics_client.tx.send(req);
        }
    }

    pub fn import_local_lrc_raw(
        &mut self,
        label: impl Into<String>,
        raw: &str,
    ) -> Result<(), &'static str> {
        let Some(key) = self.current_track_key() else {
            self.banner = Some((
                i18n::t(self.lang, "music.no_active_track").to_string(),
                Instant::now(),
            ));
            return Err("no_active_track");
        };
        // Validasi ketat sebelum mengubah lirik aktif atau local_lrc_raw sebelumnya.
        let lines = match lyric_prefs::parse_local_lrc_strict(raw) {
            Ok(parsed) => parsed,
            Err(code) => {
                self.banner = Some((
                    i18n::t(self.lang, Self::local_lrc_error_key(code)).to_string(),
                    Instant::now(),
                ));
                return Err(code);
            }
        };
        let label = label.into();
        let entry = self.lyric_prefs.entry(key).or_default();
        entry.source = LyricSource::LocalLrc;
        entry.local_lrc_path = Some(label);
        entry.local_lrc_raw = Some(raw.to_string());
        self.save_lyric_prefs();
        self.lyrics_for = format!("{}|{}", self.media.title, self.media.artist);
        self.apply_local_lrc_lines(lines);
        self.banner = Some((
            i18n::t(self.lang, "music.lrc_imported").to_string(),
            Instant::now(),
        ));
        Ok(())
    }

    pub fn import_local_lrc_from_path(
        &mut self,
        path: &std::path::Path,
    ) -> Result<(), &'static str> {
        let is_lrc = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lrc"));
        if !is_lrc {
            self.banner = Some((
                i18n::t(self.lang, "music.lrc_err_not_lrc").to_string(),
                Instant::now(),
            ));
            return Err("local_lrc_not_lrc");
        }
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(_) => {
                self.banner = Some((
                    i18n::t(self.lang, "music.lrc_err_read").to_string(),
                    Instant::now(),
                ));
                return Err("local_lrc_read");
            }
        };
        if meta.len() > lyric_prefs::LOCAL_LRC_MAX_BYTES as u64 {
            self.banner = Some((
                i18n::t(self.lang, "music.lrc_err_too_large").to_string(),
                Instant::now(),
            ));
            return Err("local_lrc_too_large");
        }
        let raw = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(_) => {
                self.banner = Some((
                    i18n::t(self.lang, "music.lrc_err_read").to_string(),
                    Instant::now(),
                ));
                return Err("local_lrc_read");
            }
        };
        self.import_local_lrc_raw(path.to_string_lossy().to_string(), &raw)
    }

    pub fn set_local_remote_enrich(&mut self, allow: bool) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        let entry = self.lyric_prefs.entry(key.clone()).or_default();
        entry.allow_local_remote_enrich = allow;
        if entry.is_empty() {
            self.lyric_prefs.remove(&key);
        }
        self.save_lyric_prefs();
        if self
            .current_track_prefs()
            .is_some_and(|p| p.source == LyricSource::LocalLrc)
        {
            self.refresh_lyrics_enrichment();
        }
    }

    pub fn toggle_pin_lyric(&mut self, line: &lrc::LrcLine) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        let time_ms = lyric_prefs::line_time_ms(line);
        let source = self.lyrics_provider.clone();
        let entry = self.lyric_prefs.entry(key.clone()).or_default();
        if let Some(pos) = entry
            .pinned
            .iter()
            .position(|p| lyric_prefs::matches_pinned_line(p, &source, time_ms, &line.text))
        {
            entry.pinned.remove(pos);
        } else {
            entry.pinned.push(PinnedLyric {
                time_ms,
                text: line.text.clone(),
                source,
            });
        }
        if entry.is_empty() {
            self.lyric_prefs.remove(&key);
        }
        self.save_lyric_prefs();
    }

    pub fn unpin_lyric(&mut self, idx: usize) {
        let Some(key) = self.current_track_key() else {
            return;
        };
        if let Some(entry) = self.lyric_prefs.get_mut(&key) {
            if idx < entry.pinned.len() {
                entry.pinned.remove(idx);
                if entry.is_empty() {
                    self.lyric_prefs.remove(&key);
                }
                self.save_lyric_prefs();
            }
        }
    }

    /// Menentukan halaman tujuan berdasarkan `settings.default_page` dengan
    /// menghormati daftar halaman aktif (`active_nav_pages`). Mengembalikan `None`
    /// jika pengguna memilih mempertahankan halaman terakhir dibuka.
    pub fn resolve_default_page(&self) -> Option<NotchPage> {
        let desired = match self.settings.default_page {
            DefaultPage::LastOpened => return None,
            DefaultPage::Home => NotchPage::Home,
            DefaultPage::Music => NotchPage::Music,
            DefaultPage::Pomodoro => NotchPage::Pomodoro,
            DefaultPage::Tasks => NotchPage::Tasks,
            DefaultPage::System => NotchPage::System,
            DefaultPage::Ask => NotchPage::Ask,
            DefaultPage::Agent => NotchPage::Agent,
        };
        let active = self.active_nav_pages();
        if active.contains(&desired) {
            Some(desired)
        } else {
            Some(active[0])
        }
    }

    /// Apakah mode Fokus DND sedang menahan banner non-esensial.
    pub fn is_focus_dnd_active(&self) -> bool {
        self.settings.focus_dnd
            && self.pomodoro.running
            && self.pomodoro.mode == noktah_core::model::PomodoroMode::Focus
    }

    /// Teks banner pengingat aktif jika masih dalam jendela tampil `< 4.0s`,
    /// dilengkapi sufiks `(+N)` bila masih ada pengingat lain yang mengantre.
    pub fn active_reminder_banner(&self) -> Option<String> {
        let r = self.active_reminder.as_ref()?;
        if r.shown_at.elapsed().as_secs_f32() >= 4.0 {
            return None;
        }
        let base = format!("{}: {}", self.tr("tasks.reminder_title"), r.text);
        if self.reminder_queue.is_empty() {
            Some(base)
        } else {
            Some(format!("{} (+{})", base, self.reminder_queue.len()))
        }
    }

    /// Teks banner pengingat rapat kalender aktif jika masih dalam jendela tampil `< 4.0s`,
    /// dilengkapi sufiks `(+N)` bila masih ada pengingat rapat lain yang mengantre.
    pub fn active_calendar_reminder_banner(&self) -> Option<String> {
        let (_, msg, shown_at) = self.active_calendar_reminder.as_ref()?;
        if shown_at.elapsed().as_secs_f32() >= 4.0 {
            return None;
        }
        let base = format!("{}: {}", self.tr("calendar.reminder_title"), msg);
        if self.calendar_reminder_queue.is_empty() {
            Some(base)
        } else {
            Some(format!("{} (+{})", base, self.calendar_reminder_queue.len()))
        }
    }

    /// Banner efektif untuk ditampilkan: memprioritaskan pengingat tugas aktif,
    /// lalu pengingat rapat kalender aktif, agar toast lain tidak menimpanya.
    pub fn effective_banner(&self) -> Option<String> {
        self.active_reminder_banner()
            .or_else(|| self.active_calendar_reminder_banner())
            .or_else(|| {
                self.banner.as_ref().and_then(|(msg, at)| {
                    if at.elapsed().as_secs_f32() < 4.0 {
                        Some(msg.clone())
                    } else {
                        None
                    }
                })
            })
    }

    /// Menutup pengingat aktif sehingga item antrean berikutnya segera dipromosikan
    /// pada pemanggilan `check_reminders` berikutnya.
    pub fn dismiss_active_reminder(&mut self) {
        self.active_reminder = None;
    }

    /// Menutup pengingat rapat kalender aktif sehingga item antrean berikutnya
    /// segera dipromosikan pada pemanggilan `check_calendar_reminders` berikutnya.
    #[cfg(test)]
    pub fn dismiss_active_calendar_reminder(&mut self) {
        self.active_calendar_reminder = None;
    }

    /// Menyelesaikan permintaan izin terdepan pada antrean FIFO dan mempromosikan
    /// antrean berikutnya (jika ada) tanpa menutup panel.
    pub fn resolve_front_permission(
        &mut self,
        decision: noktah_core::model::PermissionDecision,
        approved_prompt: Option<&str>,
        now_ms: i64,
    ) {
        let Some(front) = self.pending_permissions.pop_front() else {
            return;
        };
        let _ = front.responder.send(decision);

        if let Some(next) = self.pending_permissions.front() {
            self.agent.status =
                noktah_core::model::AgentStatus::AwaitingApproval(next.request.clone());
        } else {
            self.agent.status = match approved_prompt {
                Some(prompt) => noktah_core::model::AgentStatus::PromptSubmitted {
                    prompt: prompt.to_string(),
                    timestamp: now_ms,
                },
                None => noktah_core::model::AgentStatus::Idle,
            };
            self.close_panel();
        }
    }
    /// Menerapkan setelan hasil impor dan menyinkronkan buffer editor UI.
    pub(crate) fn apply_imported_settings(&mut self, mut baru: Settings) {
        baru.sanitize();
        let old_enabled = self.settings.calendar_enabled;
        let old_path = if self.calendar_path.trim().is_empty() && !self.calendar_events.is_empty() {
            self.settings.calendar_ics_path.trim().to_string()
        } else {
            self.calendar_path.trim().to_string()
        };
        let new_enabled = baru.calendar_enabled;
        let new_path = baru.calendar_ics_path.trim().to_string();

        self.settings = baru;
        self.settings_epoch = self.settings_epoch.wrapping_add(1);
        self.ask_epoch = self.ask_epoch.wrapping_add(1);
        self.custom_accent_input = self.settings.custom_accent_hex.clone().unwrap_or_default();
        let active_pages = self.active_nav_pages();
        if !active_pages.contains(&self.current_page) {
            self.current_page = active_pages
                .first()
                .copied()
                .unwrap_or(NotchPage::Music);
        }
        let _ = crate::infrastructure::os::set_autostart(self.settings.start_with_windows);
        crate::infrastructure::os::set_always_on_top(self.settings.always_on_top);
        self.reduce_motion = !crate::infrastructure::os::animations_enabled()
            && !self.settings.force_animation;
        if self.settings.lyrics_enabled && self.media.active {
            self.refresh_lyrics_enrichment();
        }

        if !new_enabled {
            self.calendar_events.clear();
            self.calendar_error = None;
            self.calendar_path = self.settings.calendar_ics_path.clone();
            self.calendar_debounce_at = None;
            self.calendar_reminder_queue.clear();
            self.active_calendar_reminder = None;
        } else if old_enabled && new_path == old_path {
            self.calendar_path = self.settings.calendar_ics_path.clone();
        } else {
            self.calendar_events.clear();
            self.calendar_error = None;
            self.calendar_path = self.settings.calendar_ics_path.clone();
            self.calendar_debounce_at = None;
            self.last_calendar_check = Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(Instant::now);
        }

        self.touch_settings();
    }

    pub fn new(renderer: String, hover: Arc<Hover>, ctx: &egui::Context) -> Self {
        let mut settings: Settings = store::load("settings.json");
        let force_anim = settings.force_animation;
        let settings_minimal = settings.minimal_notch;
        settings.sanitize();
        let quota_active = crate::infrastructure::quota::is_active_for(settings.home_widget);
        let theme = Theme::from_settings(&settings);
        let lang = settings.language;
        let start_open = settings.start_expanded;
        let todos: Vec<Todo> = store::load("tasks.json");
        let mut reminder_history: Vec<noktah_core::ReminderHistoryEntry> =
            store::load(crate::application::ports::files::REMINDER_HISTORY);
        reminder_history.truncate(noktah_core::MAX_REMINDER_HISTORY);
        let scratchpad: Scratchpad = store::load("notes.json");
        let chat: Vec<ChatMessage> = store::load("chat.json");
        let pomodoro: PomodoroState = store::load("pomodoro.json");
        let lyric_prefs: LyricPrefsStore =
            store::load(crate::application::ports::files::LYRIC_PREFS);
        let mut calendar_reminders: noktah_core::CalendarReminderState =
            store::load(crate::application::ports::files::CALENDAR_REMINDERS);
        calendar_reminders.prune(chrono::Local::now().timestamp(), 7 * 86_400);
        let (is_charging, battery_pct) = crate::infrastructure::os::power_status();
        let pill_w = settings.mini_width(false, false);
        let lyrics_enabled = settings.lyrics_enabled;
        let lyrics_full = lyrics_enabled && settings.lyrics_full;
        let custom_accent_input = settings.custom_accent_hex.clone().unwrap_or_default();
        let calendar_path = settings.calendar_ics_path.clone();

        // Autostart sengaja TIDAK disinkronkan di sini: konstruktor ini juga
        // dipanggil harness test, dan dulu itu menulis path harness ke registry
        // `Run`. Sinkronisasi ada di `main.rs` (entri produksi) lewat
        // `os::sync_autostart`.

        hover.expanded.store(start_open, Ordering::Relaxed);

        let mut app = Self {
            open: Spring::from_spec(if start_open { 1.0 } else { 0.0 }, MORPH_OPEN_W),
            open_h: Spring::from_spec(if start_open { 1.0 } else { 0.0 }, MORPH_OPEN_H),
            hovered: start_open,
            hover,
            renderer,
            frames: 0,
            last_frame: Instant::now(),
            anim: Instant::now(),
            seek_at: None,
            settings,
            theme,
            show_settings: false,
            settings_tab: SettingsTab::General,
            dock_open: Spring::from_spec(0.0, MORPH_DOCK),
            dock_hover_since: None,
            dock_linger: Instant::now(),
            current_page: NotchPage::Music,
            pomodoro,
            is_charging,
            battery_pct,
            last_power_check: Instant::now(),
            last_pomodoro_tick: Instant::now(),
            last_pomodoro_wall_sec: chrono::Local::now().timestamp(),
            focus_recap_mode: false,
            sys: SysSampler::default(),
            stats_at: Instant::now(),
            todos,
            todo_input: String::new(),
            scratchpad,
            notes_save_at: None,
            tasks_view: TasksView::Tasks,
            selected_task_id: None,
            media: MediaState::default(),
            media_paused_since: None,
            lyrics: Vec::new(),
            lyrics_synced: false,
            lyrics_status: LyricsStatus::Idle,
            lyrics_provider: String::new(),
            lyric_prefs,
            lyric_prefs_save_at: None,
            music_menu_open: false,
            music_pins_open: false,
            local_lrc_path_input: String::new(),
            music: music::spawn(ctx.clone()),
            lyrics_client: lyrics_client::spawn(ctx.clone()),
            art: None,
            art_for: String::new(),
            lyrics_for: String::new(),
            lyrics_req_gen: 0,
            chat,
            chat_input: String::new(),
            ai: ai::spawn(ctx.clone()),
            api_key: secret::load(),
            api_key_input: String::new(),
            ai_busy: false,
            weather: weather::spawn(ctx.clone()),
            weather_now: None,
            weather_city: String::new(),
            quota: None,
            quota_worker: crate::infrastructure::quota::spawn(ctx.clone(), quota_active),
            updater: crate::infrastructure::updater::spawn(ctx.clone()),
            update_status: crate::infrastructure::updater::UpdateStatus::Idle,
            reduce_motion: !crate::infrastructure::os::animations_enabled() && !force_anim,
            minimal_mix: Spring::from_spec(
                if settings_minimal { 1.0 } else { 0.0 },
                MORPH_MINIMAL_OUT,
            ),
            transisi_at: None,
            peek_until: None,
            hover_since: None,
            glass_tex: None,
            blur_worker: crate::infrastructure::blur::spawn(ctx.clone()),
            glass_has_capture: false,
            glass_in_flight: false,
            glass_gen: 0,
            glass_dirty: false,
            custom_accent_input,
            lyric_manual_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            album_accent: None,
            scrubber_expand: Spring::with(0.0, 280.0, 22.0),
            lyrics_anim: Spring::from_spec(
                if lyrics_enabled { 1.0 } else { 0.0 },
                MORPH_LYRICS,
            ),
            page_shown: None,
            page_leaving: None,
            page_dir_hint: None,
            page_slide: Spring::from_spec(0.0, crate::presentation::spring::MORPH_PAGE),
            nav_bar_pos: Spring::from_spec(0.0, crate::presentation::spring::MORPH_PAGE),
            lyrics_full_anim: Spring::from_spec(
                if lyrics_full { 1.0 } else { 0.0 },
                MORPH_LYRICS,
            ),
            pill: Spring::from_spec(pill_w, MORPH_PILL),
            last_active_lyric: None,
            lyric_line_active_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            lyric_scroll_pos: 0.0,
            lyric_target_scroll: 0.0,
            lyric_anim_pos: Spring::from_spec(0.0, MORPH_LYRIC_LINE),
            mini_prev_lyric: None,
            mini_curr_lyric: None,
            mini_lyric_clock: 0.0,
            mini_lyric_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            bands: crate::infrastructure::audio::spawn(ctx.clone()),
            levels: [0.0; 4],
            banner: None,
            reminder_queue: VecDeque::new(),
            active_reminder: None,
            reminder_history,
            dnd_was_active: false,
            pending_dnd_summary: Vec::new(),
            save_at: None,
            settings_epoch: 0,
            ask_epoch: 0,
            persist_gen: 0,
            shutdown_snapshot_gen: 0,
            shutdown_attempt_id: 0,
            active_shutdown_attempt: None,
            shutdown_pending: false,
            shutdown_staged_restart: false,
            shutdown_started_at: None,
            shutdown_gate: None,
            quit_flag: None,
            allow_force_quit_until: None,
            lang,
            idle_since: None,
            trimmed: false,
            suppress_hover: false,
            notch_drag: crate::infrastructure::platform::NotchDragPhase::Idle,
            drag_suppress_click: false,
            confirm_reset_at: None,
            show_diag_logs: false,
            diag_logs_cache: String::new(),
            agent: noktah_core::model::AgentState::default(),
            mascot: crate::presentation::mascot::MascotState::new(),
            pending_permissions: VecDeque::new(),
            ipc: crate::infrastructure::ipc::spawn(ctx.clone()),
            calendar_events: Vec::new(),
            calendar_error: None,
            calendar_path,
            last_calendar_check: Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(Instant::now),
            calendar_worker: crate::infrastructure::calendar_worker::spawn(ctx.clone()),
            calendar_debounce_at: None,
            calendar_reminders,
            calendar_reminder_queue: VecDeque::new(),
            active_calendar_reminder: None,
            file_shelf: Vec::new(),
            last_audio_dev_name: None,
            custom_tiles: noktah_core::TileStore::default(),
            system_tiles_mode: false,
            bg_io: crate::infrastructure::bg_io::spawn(ctx.clone()),
            hook_path_cached: None,
            hook_path_checking: false,
            hook_path_busy: false,
            cjk_fonts_rx: Some(crate::presentation::fonts::spawn_cjk_loader(ctx.clone())),
        };
        if let Some(p) = app.resolve_default_page() {
            app.current_page = p;
        }
        app
    }

    #[cfg(test)]
    pub fn new_for_test(renderer: String, hover: Arc<Hover>, ctx: &egui::Context) -> Self {
        let _ = ctx;
        let settings = Settings::default();
        let theme = Theme::from_settings(&settings);
        let lang = settings.language;
        let pill_w = settings.mini_width(false, false);

        hover.expanded.store(false, Ordering::Relaxed);

        let mut app = Self {
            open: Spring::from_spec(0.0, MORPH_OPEN_W),
            open_h: Spring::from_spec(0.0, MORPH_OPEN_H),
            hovered: false,
            hover,
            renderer,
            frames: 0,
            last_frame: Instant::now(),
            anim: Instant::now(),
            seek_at: None,
            settings,
            theme,
            show_settings: false,
            settings_tab: SettingsTab::General,
            dock_open: Spring::from_spec(0.0, MORPH_DOCK),
            dock_hover_since: None,
            dock_linger: Instant::now(),
            current_page: NotchPage::Music,
            pomodoro: PomodoroState::default(),
            is_charging: false,
            battery_pct: 100,
            last_power_check: Instant::now(),
            last_pomodoro_tick: Instant::now(),
            last_pomodoro_wall_sec: chrono::Local::now().timestamp(),
            focus_recap_mode: false,
            sys: SysSampler::default(),
            stats_at: Instant::now(),
            todos: Vec::new(),
            todo_input: String::new(),
            scratchpad: Scratchpad::default(),
            notes_save_at: None,
            tasks_view: TasksView::Tasks,
            selected_task_id: None,
            media: MediaState::default(),
            media_paused_since: None,
            lyrics: Vec::new(),
            lyrics_synced: false,
            lyrics_status: LyricsStatus::Idle,
            lyrics_provider: String::new(),
            lyric_prefs: LyricPrefsStore::new(),
            lyric_prefs_save_at: None,
            music_menu_open: false,
            music_pins_open: false,
            local_lrc_path_input: String::new(),
            music: music::MusicHandle::dummy(),
            lyrics_client: lyrics_client::LyricsHandle::dummy(),
            art: None,
            art_for: String::new(),
            lyrics_for: String::new(),
            lyrics_req_gen: 0,
            chat: Vec::new(),
            chat_input: String::new(),
            ai: ai::AiHandle::dummy(),
            api_key: String::new(),
            api_key_input: String::new(),
            ai_busy: false,
            weather: weather::WeatherHandle::dummy(),
            weather_now: None,
            weather_city: String::new(),
            quota: None,
            quota_worker: crate::infrastructure::quota::QuotaHandle::dummy(),
            updater: crate::infrastructure::updater::UpdaterHandle::dummy(),
            update_status: crate::infrastructure::updater::UpdateStatus::Idle,
            reduce_motion: false,
            minimal_mix: Spring::from_spec(0.0, MORPH_MINIMAL_OUT),
            transisi_at: None,
            peek_until: None,
            hover_since: None,
            glass_tex: None,
            blur_worker: crate::infrastructure::blur::BlurHandle::dummy(),
            glass_has_capture: false,
            glass_in_flight: false,
            glass_gen: 0,
            glass_dirty: false,
            custom_accent_input: String::new(),
            lyric_manual_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            album_accent: None,
            scrubber_expand: Spring::with(0.0, 280.0, 22.0),
            lyrics_anim: Spring::from_spec(1.0, MORPH_LYRICS),
            page_shown: None,
            page_leaving: None,
            page_dir_hint: None,
            page_slide: Spring::from_spec(0.0, crate::presentation::spring::MORPH_PAGE),
            nav_bar_pos: Spring::from_spec(0.0, crate::presentation::spring::MORPH_PAGE),
            lyrics_full_anim: Spring::from_spec(0.0, MORPH_LYRICS),
            pill: Spring::from_spec(pill_w, MORPH_PILL),
            last_active_lyric: None,
            lyric_line_active_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            lyric_scroll_pos: 0.0,
            lyric_target_scroll: 0.0,
            lyric_anim_pos: Spring::from_spec(0.0, MORPH_LYRIC_LINE),
            mini_prev_lyric: None,
            mini_curr_lyric: None,
            mini_lyric_clock: 0.0,
            mini_lyric_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            bands: crate::infrastructure::audio::AudioHandle::dummy(),
            levels: [0.0; 4],
            banner: None,
            reminder_queue: VecDeque::new(),
            active_reminder: None,
            reminder_history: Vec::new(),
            dnd_was_active: false,
            pending_dnd_summary: Vec::new(),
            save_at: None,
            settings_epoch: 0,
            ask_epoch: 0,
            persist_gen: 0,
            shutdown_snapshot_gen: 0,
            shutdown_attempt_id: 0,
            active_shutdown_attempt: None,
            shutdown_pending: false,
            shutdown_staged_restart: false,
            shutdown_started_at: None,
            shutdown_gate: None,
            quit_flag: Some(Arc::new(std::sync::atomic::AtomicBool::new(false))),
            allow_force_quit_until: None,
            lang,
            idle_since: None,
            trimmed: false,
            suppress_hover: false,
            notch_drag: crate::infrastructure::platform::NotchDragPhase::Idle,
            drag_suppress_click: false,
            confirm_reset_at: None,
            show_diag_logs: false,
            diag_logs_cache: String::new(),
            agent: noktah_core::model::AgentState::default(),
            mascot: crate::presentation::mascot::MascotState::new(),
            pending_permissions: VecDeque::new(),
            ipc: crate::infrastructure::ipc::IpcHandle::dummy(),
            calendar_events: Vec::new(),
            calendar_error: None,
            calendar_path: String::new(),
            last_calendar_check: Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(Instant::now),
            calendar_worker: crate::infrastructure::calendar_worker::CalendarHandle::dummy(),
            calendar_debounce_at: None,
            calendar_reminders: noktah_core::CalendarReminderState::default(),
            calendar_reminder_queue: VecDeque::new(),
            active_calendar_reminder: None,
            file_shelf: Vec::new(),
            last_audio_dev_name: None,
            custom_tiles: noktah_core::TileStore::default(),
            system_tiles_mode: false,
            bg_io: crate::infrastructure::bg_io::BgIoHandle::dummy(),
            hook_path_cached: None,
            hook_path_checking: false,
            hook_path_busy: false,
            cjk_fonts_rx: None,
        };
        if let Some(p) = app.resolve_default_page() {
            app.current_page = p;
        }
        app
    }

    pub(crate) fn can_show_lyrics_panel(&self, content_w: f32) -> bool {
        (content_w - 192.0 - crate::presentation::style::S3).max(0.0) >= 100.0
    }

    pub fn tr(&self, key: &str) -> &'static str {
        i18n::t(self.lang, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_settings_gagal_mempertahankan_setelan_dan_tidak_dirty() {
        use crate::infrastructure::bg_io::{process_cmd, BgIoCmd, BgIoHandle};
        use std::sync::mpsc::channel;

        let ctx = egui::Context::default();
        let hover = Hover::new(false);
        let mut app = Noktah::new_for_test("test".to_string(), hover, &ctx);
        let (cmd_tx, _) = channel();
        let (ev_tx, ev_rx) = channel();
        app.bg_io = BgIoHandle {
            tx: cmd_tx,
            rx: ev_rx,
        };
        app.settings.language = Lang::En;
        app.lang = Lang::En;
        app.settings.city = "Surabaya".into();
        app.settings.focus_minutes = 45;
        app.save_at = None;
        app.banner = None;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_dir = std::env::temp_dir().join(format!(
            "noktah_import_settings_test_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let run_import = |app: &mut Noktah, path: &std::path::Path| {
            let ev = process_cmd(BgIoCmd::ImportSettings {
                path: path.to_path_buf(),
                epoch: app.settings_epoch,
            })
            .expect("ImportSettings harus menghasilkan event");
            ev_tx.send(ev).unwrap();
            app.poll_bg_io(&ctx);
        };

        // 1. Missing file: preserves settings, save_at stays None, error banner set
        let missing_path = tmp_dir.join("missing.json");
        run_import(&mut app, &missing_path);
        assert_eq!(app.settings.city, "Surabaya");
        assert_eq!(app.settings.focus_minutes, 45);
        assert!(app.save_at.is_none(), "missing import must not schedule settings save");
        assert_eq!(
            app.banner.as_ref().map(|(msg, _)| msg.as_str()),
            Some("Failed to import settings: file missing or invalid JSON")
        );

        // 2. Malformed JSON in Indonesian UI: preserves settings, save_at stays None, ID error banner
        app.settings.language = Lang::Id;
        app.lang = Lang::Id;
        app.banner = None;
        let broken_path = tmp_dir.join("broken.json");
        std::fs::write(&broken_path, b"{ invalid json").unwrap();
        run_import(&mut app, &broken_path);
        assert_eq!(app.settings.city, "Surabaya");
        assert_eq!(app.settings.focus_minutes, 45);
        assert!(app.save_at.is_none(), "malformed import must not schedule settings save");
        assert_eq!(
            app.banner.as_ref().map(|(msg, _)| msg.as_str()),
            Some("Gagal mengimpor setelan: berkas tidak ditemukan atau JSON tidak valid")
        );

        // 3. Valid JSON: applies settings, marks dirty, shows imported banner
        let valid_path = tmp_dir.join("valid.json");
        std::fs::write(&valid_path, br#"{"city":"Yogyakarta","focus_minutes":50,"language":"en"}"#)
            .unwrap();
        run_import(&mut app, &valid_path);
        assert_eq!(app.settings.city, "Yogyakarta");
        assert_eq!(app.settings.focus_minutes, 50);
        assert_eq!(app.lang, Lang::En);
        assert!(app.save_at.is_some());
        assert_eq!(
            app.banner.as_ref().map(|(msg, _)| msg.as_str()),
            Some("Settings imported")
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
