//! Polling hasil kerja latar belakang (worker background threads) dan sinkronisasi.
//!
//! Menangani update dari:
//! - SMTC Windows Media Control (playback, judul, artis, album art)
//! - Klien LRCLIB (lirik tersinkron)
//! - Klien AI (streaming respon SSE)
//! - Layanan cuaca (Open-Meteo)

use crate::app::{LyricsStatus, Noktah};
use crate::infrastructure::ai::{self, AiEvent};
use crate::infrastructure::bg_io::{BgIoCmd, BgIoEvent};
use crate::infrastructure::calendar_worker::CalendarReq;
use crate::infrastructure::lyrics_client;
use crate::infrastructure::music::{self, Cmd as MediaCmd};
use crate::presentation::pages::ask::ask_quick_prompt;
use crate::presentation::spring::{SNEAK_PEEK, TRANSISI_HOLD, TRANSISI_TIMEOUT};
use eframe::egui;
use noktah_core::i18n;
use noktah_core::lyric_prefs::{self, LyricSource};
use noktah_core::model::ChatMessage;
use std::time::{Duration, Instant};

/// Keputusan murni apakah Beranda sedang membutuhkan penyegaran metrik sistem.
pub(crate) fn home_needs_sys(
    open_pos: f32,
    page: crate::app::NotchPage,
    widget: noktah_core::HomeWidget,
) -> bool {
    open_pos > 0.2
        && page == crate::app::NotchPage::Home
        && widget == noktah_core::HomeWidget::System
}

impl Noktah {
    /// Menarik hasil dari thread SMTC dan klien lirik.
    pub(crate) fn poll_media(&mut self, ctx: &egui::Context) {
        while let Ok(update) = self.music.rx.try_recv() {
            // Konfirmasi seek: posisi baru dari SMTC sudah melewati target
            // (lagu berjalan terus), jadi tahanan slider boleh dilepas.
            if let Some((target, at)) = self.seek_at {
                let settle_min = at.elapsed() >= std::time::Duration::from_millis(150);
                let confirm = settle_min
                    && update.state.active
                    && update.state.position_ms.abs_diff(target) <= 1500;
                let kadaluarsa = at.elapsed() >= std::time::Duration::from_secs(3);
                if confirm || kadaluarsa {
                    self.seek_at = None;
                }
            }

            self.media = update.state;

            if let Some(art) = update.art {
                if update.track_id != self.art_for {
                    self.art_for = update.track_id.clone();
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [art.width, art.height],
                        &art.rgba,
                    );
                    self.art =
                        Some(ctx.load_texture("album-art", image, egui::TextureOptions::LINEAR));
                    self.album_accent = art
                        .dominant
                        .map(|[r, g, b]| egui::Color32::from_rgb(r, g, b));
                }
            } else if update.track_id != self.art_for {
                self.art = None;
                self.art_for = update.track_id.clone();
                self.album_accent = None;
            }

            let has_metadata =
                !self.media.title.trim().is_empty() || !self.media.artist.trim().is_empty();
            let track = format!("{}|{}", self.media.title, self.media.artist);
            if self.media.active
                && has_metadata
                && self.settings.lyrics_enabled
                && track != self.lyrics_for
            {
                // Lagu berganti (atau baru mulai): bentuk menyusut ke garis
                // tipis dulu, lalu membesar lagi begitu liriknya siap.
                if !self.lyrics_for.is_empty() {
                    self.transisi_at = Some(Instant::now());
                }
                // Sneak peek: setelah transisi selesai, pill tetap melebar
                // sesaat menampilkan judul lagu baru. Hanya untuk pergantian
                // di antara dua lagu — lagu pertama tidak ada yang perlu
                // "diintip".
                if self.settings.sneak_peek && !self.lyrics_for.is_empty() && !self.is_focus_dnd_active() {
                    self.peek_until = Some(Instant::now() + SNEAK_PEEK);
                }
                self.lyrics_for = track.clone();
                self.seek_at = None;
                let pref_key = lyric_prefs::track_key(&self.media.title, &self.media.artist);
                let local_choice = self
                    .lyric_prefs
                    .get(&pref_key)
                    .filter(|p| p.source == LyricSource::LocalLrc)
                    .map(|p| p.local_lrc_raw.clone());
                if let Some(local_raw_opt) = local_choice {
                    // Muat `.lrc` lokal tanpa memanggil penyedia jaringan.
                    self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
                    self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
                    if let Some(raw) = local_raw_opt {
                        match lyric_prefs::parse_local_lrc_strict(&raw) {
                            Ok(lines) => {
                                self.apply_local_lrc_lines(lines);
                            }
                            Err(code) => {
                                self.lyrics_status = LyricsStatus::NotFound;
                                self.lyrics_provider.clear();
                                self.lyrics.clear();
                                self.lyrics_synced = false;
                                self.banner = Some((
                                    i18n::t(self.lang, Self::local_lrc_error_key(code))
                                        .to_string(),
                                    Instant::now(),
                                ));
                            }
                        }
                    } else {
                        self.lyrics_status = LyricsStatus::NotFound;
                        self.lyrics_provider.clear();
                        self.lyrics.clear();
                        self.lyrics_synced = false;
                    }
                } else {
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

            if !self.media.active {
                self.seek_at = None;
                self.art = None;
                self.art_for.clear();
                self.album_accent = None;
                self.lyrics.clear();
                self.lyric_scroll_pos = 0.0;
                self.lyric_target_scroll = 0.0;
                self.last_active_lyric = None;
                self.mini_prev_lyric = None;
                self.mini_curr_lyric = None;
                self.lyrics_status = LyricsStatus::Idle;
                self.lyrics_provider.clear();
                self.lyrics_for.clear();
                self.lyrics_synced = false;
                self.music_menu_open = false;
                self.music_pins_open = false;
                self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
                self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
            }
        }

        while let Ok(result) = self.lyrics_client.rx.try_recv() {
            if result.track_id == self.lyrics_for && result.request_id == self.lyrics_req_gen {
                // Jangan timpa lirik `.lrc` lokal yang valid dengan hasil jaringan gagal/kosong.
                let is_local_active = self
                    .current_track_prefs()
                    .is_some_and(|p| p.source == LyricSource::LocalLrc)
                    && self.lyrics_provider == LyricSource::LocalLrc.provider_name()
                    && !self.lyrics.is_empty();
                if is_local_active && result.lines.is_empty() {
                    continue;
                }
                let first_load = self.lyrics.is_empty();
                self.lyrics_status = if result.lines.is_empty() {
                    crate::infrastructure::logger::warn(
                        "lyrics",
                        &format!("No lyrics found for '{}'", result.track_id),
                    );
                    LyricsStatus::NotFound
                } else {
                    if first_load {
                        crate::infrastructure::logger::info(
                            "lyrics",
                            &format!("Lyrics loaded via {}", result.provider),
                        );
                    }
                    LyricsStatus::Found
                };
                self.lyrics = result.lines;
                self.lyrics_synced = result.synced;
                self.lyrics_provider = result.provider;
            }
        }

        // Transisi selesai saat lirik sudah di tangan (baik ketemu maupun
        // tidak) — menunggu lebih lama hanya menahan bentuk di garis tipis
        // tanpa manfaat. Batas waktu menjaga lagu tanpa lirik tidak
        // menggantung selamanya.
        if let Some(at) = self.transisi_at {
            let siap = self.lyrics_status != LyricsStatus::Searching;
            let sabar = at.elapsed() >= TRANSISI_HOLD;
            let habis = at.elapsed() >= TRANSISI_TIMEOUT;
            if (siap && sabar) || habis {
                self.transisi_at = None;
            }
        }
    }

    pub fn media_cmd(&self, cmd: MediaCmd) {
        let _ = self.music.tx.send(cmd);
    }

    pub(crate) fn build_lyrics_request(&mut self, track_id: String) -> lyrics_client::Request {
        self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
        self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
        let (source, allow_remote_enrich) = self
            .current_track_prefs()
            .map(|p| (p.source, p.allow_local_remote_enrich))
            .unwrap_or((LyricSource::Auto, false));
        let is_local = source == LyricSource::LocalLrc;
        lyrics_client::Request {
            track_id,
            request_id: self.lyrics_req_gen,
            title: self.media.title.clone(),
            artist: self.media.artist.clone(),
            duration: self.media.duration_ms / 1000,
            album: self.media.album.clone(),
            want_romaji: self.settings.lyrics_romaji,
            want_translate: self.settings.lyrics_translate,
            target_lang: self
                .settings
                .lyrics_translate_lang
                .resolve(self.settings.language),
            ai: Some(lyrics_client::AiConfigSnapshot {
                base_url: self.settings.base_url.clone(),
                model: self.settings.model.clone(),
                api_key: self.api_key.clone(),
                keyless: self.settings.provider.keyless(),
            }),
            source,
            is_local,
            allow_remote_enrich,
            local_lines: None,
        }
    }

    /// Memperbarui romaji lokal instan dan meminta worker lirik melengkapi romaji/terjemahan AI.
    pub(crate) fn refresh_lyrics_enrichment(&mut self) {
        if self.settings.lyrics_romaji {
            for line in &mut self.lyrics {
                if let Some(ro) = line.romaji.as_deref() {
                    if !noktah_core::translit::is_clean_romaji(ro) {
                        line.romaji = None;
                    }
                }
                if line.romaji.is_none() {
                    if let Some(ro) = noktah_core::translit::transliterate_line(&line.text) {
                        line.romaji = Some(ro);
                    }
                }
            }
        }
        let (is_local_source, allow_local_remote) = self
            .current_track_prefs()
            .map(|p| (p.source == LyricSource::LocalLrc, p.allow_local_remote_enrich))
            .unwrap_or((false, false));
        if is_local_source && !allow_local_remote {
            // Jangan kirim request jaringan otomatis untuk sumber `.lrc` lokal.
            self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
            self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
            return;
        }
        if self.media.active
            && self.settings.lyrics_enabled
            && !self.lyrics_for.is_empty()
            && (self.settings.lyrics_romaji || self.settings.lyrics_translate)
        {
            let local_lines = if is_local_source {
                let parsed = if self.lyrics_provider == LyricSource::LocalLrc.provider_name()
                    && !self.lyrics.is_empty()
                {
                    Some(self.lyrics.clone())
                } else {
                    self.current_track_prefs()
                        .and_then(|p| p.local_lrc_raw.as_deref())
                        .and_then(|raw| lyric_prefs::parse_local_lrc_strict(raw).ok())
                };
                match parsed {
                    Some(lines) if !lines.is_empty() => Some(lines),
                    _ => {
                        self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
                        self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
                        return;
                    }
                }
            } else {
                None
            };
            let for_track = self.lyrics_for.clone();
            let mut req = self.build_lyrics_request(for_track);
            req.local_lines = local_lines;
            let _ = self.lyrics_client.tx.send(req);
        } else {
            self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
            self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
        }
    }

    /// Menghapus terjemahan bahasa target sebelumnya saat bahasa target berubah dan meminta muat ulang.
    pub(crate) fn clear_lyrics_translations_and_refresh(&mut self) {
        for line in &mut self.lyrics {
            line.translation = None;
        }
        self.lyrics_req_gen = self.lyrics_req_gen.wrapping_add(1);
        self.lyrics_client.set_latest_gen(self.lyrics_req_gen);
        self.refresh_lyrics_enrichment();
    }

    pub(crate) fn poll_ai(&mut self) {
        while let Ok(event) = self.ai.rx.try_recv() {
            match event {
                AiEvent::Delta { epoch, text } => {
                    if epoch != self.ask_epoch {
                        continue;
                    }
                    if let Some(last) = self.chat.last_mut() {
                        last.content.push_str(&text);
                    }
                }
                AiEvent::Done { epoch } => {
                    if epoch != self.ask_epoch {
                        continue;
                    }
                    self.ai_busy = false;
                    self.save_chat();
                }
                AiEvent::Error { epoch, message: pesan } => {
                    if epoch != self.ask_epoch {
                        continue;
                    }
                    self.ai_busy = false;
                    if matches!(
                        self.chat.last(),
                        Some(m) if m.role == noktah_core::model::Role::Assistant && m.content.trim().is_empty()
                    ) {
                        self.chat.pop();
                    }
                    crate::infrastructure::logger::error("ai", &pesan);
                    self.banner = Some((format!("AI: {pesan}"), Instant::now()));
                }
            }
        }
    }

    pub fn send_chat(&mut self) {
        let text = self.chat_input.trim().to_string();
        if text.is_empty() || self.ai_busy {
            return;
        }
        self.chat_input.clear();
        self.send_prompt(text);
    }

    /// Mengirim prompt apa pun (dari kolom tulis atau aksi kilat) ke penyedia AI aktif.
    pub fn send_prompt(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.ai_busy {
            return;
        }

        let now = chrono::Local::now().timestamp_millis();
        self.chat.push(ChatMessage {
            id: format!("{now:x}u"),
            role: noktah_core::model::Role::User,
            content: text,
            at: now,
        });
        self.chat.push(ChatMessage {
            id: format!("{now:x}a"),
            role: noktah_core::model::Role::Assistant,
            content: String::new(),
            at: now,
        });
        self.ai_busy = true;

        let messages: Vec<(noktah_core::model::Role, String)> = self
            .chat
            .iter()
            .filter(|m| !m.content.is_empty())
            .map(|m| (m.role, m.content.clone()))
            .collect();

        if self
            .ai
            .tx
            .send(ai::AiRequest {
                epoch: self.ask_epoch,
                base_url: self.settings.base_url.clone(),
                model: self.settings.model.clone(),
                api_key: self.api_key.clone(),
                messages,
            })
            .is_err()
        {
            self.ai_busy = false;
            if matches!(
                self.chat.last(),
                Some(m) if m.role == noktah_core::model::Role::Assistant && m.content.trim().is_empty()
            ) {
                self.chat.pop();
            }
        }
    }

    /// Menyinkronkan flag aktif worker kuota dengan `settings.home_widget`,
    /// menarik hasil worker bila aktif, serta menyegarkan `self.sys` ketika
    /// Beranda menampilkan widget Sistem (karena `frame.rs` tidak diubah).
    pub(crate) fn poll_quota(&mut self) {
        let want_active = crate::infrastructure::quota::is_active_for(self.settings.home_widget);
        let was_active = self.quota_worker.is_active();
        if want_active != was_active {
            self.quota_worker.set_active(want_active);
            if want_active {
                self.refresh_quota();
            }
        }
        if want_active {
            while let Ok(snap) = self.quota_worker.rx.try_recv() {
                if let Some(err) = snap.error_key {
                    let prev = self.quota.as_ref().and_then(|q| q.error_key);
                    if prev != Some(err) {
                        crate::infrastructure::logger::warn("quota", err);
                    }
                }
                self.quota = Some(snap);
            }
        } else {
            // Buang snapshot yang mungkin masih datang saat worker baru dimatikan.
            while self.quota_worker.rx.try_recv().is_ok() {}
        }
        self.sync_home_sys();
    }

    fn sync_home_sys(&mut self) {
        if !home_needs_sys(self.open.pos, self.current_page, self.settings.home_widget) {
            return;
        }
        if self.sys.history.is_empty() || self.stats_at.elapsed() > Duration::from_secs(1) {
            self.sys.tick();
            self.stats_at = Instant::now();
        }
    }

    /// Minta worker kuota membaca ulang sekarang, tanpa menunggu 3 menit.
    /// Tidak mengirim apa pun bila worker sedang nonaktif.
    pub fn refresh_quota(&self) {
        if !self.quota_worker.is_active() {
            return;
        }
        let _ = self.quota_worker.tx.send(());
    }

    pub(crate) fn poll_weather(&mut self) {
        if self.settings.city != self.weather_city {
            self.weather_city = self.settings.city.clone();
            let _ = self.weather.tx.send(self.weather_city.clone());
        }
        while let Ok(cuaca) = self.weather.rx.try_recv() {
            self.weather_now = Some(cuaca);
        }
    }

    pub fn set_api_key(&mut self, key: String) {
        self.api_key = key.clone();
        self.ask_epoch = self.ask_epoch.wrapping_add(1);
        self.persist_gen = self.persist_gen.wrapping_add(1);
        let _ = self.bg_io.tx.send(BgIoCmd::SaveSecret(key));
    }

    #[allow(dead_code)]
    pub fn decode_art(bytes: &[u8]) -> Option<(egui::ColorImage, Option<egui::Color32>)> {
        let art = music::decode_art_bytes(bytes)?;
        let dominant = art.dominant.map(|[r, g, b]| egui::Color32::from_rgb(r, g, b));
        Some((
            egui::ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba),
            dominant,
        ))
    }

    /// Ekstraksi warna aksen paling hidup dari sampul album (Mochy-Music AlbumGradient).
    #[allow(dead_code)]
    pub fn extract_vibrant_color(img: &image::RgbaImage) -> Option<egui::Color32> {
        music::extract_vibrant_rgb(img).map(|[r, g, b]| egui::Color32::from_rgb(r, g, b))
    }

    /// Menarik update dari server IPC Named Pipe dan sinkronisasi status agent Claude Code.
    /// Mengembalikan `true` bila `PermissionRequest` baru mulai membuka panel yang
    /// sebelumnya sedang menuju tertutup (agar frame pertama memakai `anim_dt = 0`).
    pub(crate) fn poll_ipc(&mut self) -> bool {
        let mut permission_opened = false;
        let now = chrono::Utc::now().timestamp_millis();
        if self.custom_tiles.prune_expired(now) && self.custom_tiles.is_empty() {
            self.system_tiles_mode = false;
        }

        // 1. Auto-decay heartbeat: jika tidak ada aktivitas selama 45 detik dan tidak ada antrean izin,
        // reset agent.active ke false agar CPU Noktah kembali tidur 60s per frame
        const AGENT_TIMEOUT_MS: i64 = 45_000;
        if self.agent.active
            && self.pending_permissions.is_empty()
            && (now - self.agent.updated_at) > AGENT_TIMEOUT_MS
        {
            self.agent.active = false;
            self.agent.status = noktah_core::model::AgentStatus::Idle;
            self.agent.subagents.clear();
        }

        // 2. Tarik event dari IPC channel
        while let Ok(event) = self.ipc.rx.try_recv() {
            match event {
                crate::infrastructure::ipc::IpcEvent::HookReceived(payload) => {
                    let ev_clean = payload.hook_event_name.trim().to_lowercase();

                    // Tangani event custom tile tanpa mengubah state self.agent
                    match ev_clean.as_str() {
                        "tile" | "tile-set" | "tile_set" | "custom_tile" | "status_tile" => {
                            if self.settings.custom_tiles_enabled {
                                if let Some(tile) = payload.into_custom_tile(now) {
                                    let _ = self.custom_tiles.upsert(tile, now);
                                }
                            }
                            continue;
                        }
                        "tile-remove" | "tile_remove" | "tile-del" | "tile_del" => {
                            let id = payload
                                .tile_id
                                .or(payload.tile_title)
                                .or_else(|| payload.tile.map(|t| t.id))
                                .unwrap_or_default();
                            if !id.is_empty() {
                                self.custom_tiles.remove(&id);
                                if self.custom_tiles.is_empty() {
                                    self.system_tiles_mode = false;
                                }
                            }
                            continue;
                        }
                        "tile-clear" | "tile_clear" => {
                            self.custom_tiles.clear();
                            self.system_tiles_mode = false;
                            continue;
                        }
                        _ => {}
                    }

                    self.agent.updated_at = now;
                    if let Some(sid) = payload.session_id {
                        self.agent.session_id = sid;
                    }
                    if let Some(title) = payload.session_title {
                        self.agent.session_title = title;
                    }
                    if let Some(mode) = payload.permission_mode {
                        self.agent.permission_mode = mode;
                    }

                    let has_pending_perm = !self.pending_permissions.is_empty();
                    if matches!(
                        ev_clean.as_str(),
                        "sessionstart"
                            | "start"
                            | "preinvocation"
                            | "postinvocation"
                            | "stop"
                            | "done"
                            | "completed"
                            | "finish"
                            | "finished"
                            | "success"
                    ) {
                        self.refresh_quota();
                    }
                    match ev_clean.as_str() {
                        "sessionstart" | "start" | "idle" | "ready" | "reset" => {
                            self.agent.active = true;
                            self.agent.subagents.clear();
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::Idle;
                            }
                            self.agent.logs.push("[Session Started]".into());
                        }
                        "userpromptsubmit" | "preinvocation" | "prompt" | "query" | "thinking" | "plan" | "planning" | "request" => {
                            self.agent.active = true;
                            let prompt = payload.prompt.or(payload.last_assistant_message).unwrap_or_default();
                            if !prompt.is_empty() {
                                self.agent.logs.push(format!("> {}", prompt));
                            }
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::PromptSubmitted {
                                    prompt: if prompt.is_empty() {
                                        "Thinking...".into()
                                    } else {
                                        prompt
                                    },
                                    timestamp: now,
                                };
                            }
                        }
                        "postinvocation" => {
                            self.agent.active = true;
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::PromptSubmitted {
                                    prompt: "Processing response...".into(),
                                    timestamp: now,
                                };
                            }
                        }
                        "pretooluse" | "tool" | "working" | "busy" | "run" | "running" | "build" | "building" | "executing" | "work" => {
                            self.agent.active = true;
                            let tool = payload.tool_name.or(payload.prompt).unwrap_or_else(|| "Tool".into());
                            let input = payload.tool_input.unwrap_or_default();
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::ToolRunning {
                                    tool,
                                    input,
                                    start_time: now,
                                };
                            }
                        }
                        "posttooluse" | "tool_done" | "tool_finish" | "tool_completed" => {
                            self.agent.active = true;
                            let dur = payload.duration_ms.unwrap_or(0);
                            let tool = payload.tool_name.unwrap_or_default();
                            self.agent.logs.push(format!("✔ {} ({}ms)", tool, dur));
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::PromptSubmitted {
                                    prompt: "Processing tool response...".into(),
                                    timestamp: now,
                                };
                            }
                        }
                        "subagentstart" | "subagent_start" | "spawn" => {
                            self.agent.active = true;
                            if let (Some(id), Some(typ)) = (payload.agent_id, payload.agent_type) {
                                if let Some(existing) = self.agent.subagents.iter_mut().find(|s| s.agent_id == id) {
                                    existing.agent_type = typ;
                                    existing.status = "running".into();
                                } else {
                                    self.agent.subagents.push(noktah_core::model::SubagentInfo {
                                        agent_id: id,
                                        agent_type: typ,
                                        status: "running".into(),
                                    });
                                }
                                if !has_pending_perm {
                                    self.agent.status = noktah_core::model::AgentStatus::Subagents(
                                        self.agent.subagents.clone(),
                                    );
                                }
                            }
                        }
                        "subagentstop" | "subagent_stop" => {
                            self.agent.active = true;
                            if let Some(id) = payload.agent_id {
                                self.agent.subagents.retain(|s| s.agent_id != id);
                                if !has_pending_perm {
                                    if self.agent.subagents.is_empty() {
                                        self.agent.status = noktah_core::model::AgentStatus::PromptSubmitted {
                                            prompt: "Subagents completed".into(),
                                            timestamp: now,
                                        };
                                    } else {
                                        self.agent.status = noktah_core::model::AgentStatus::Subagents(
                                            self.agent.subagents.clone(),
                                        );
                                    }
                                }
                            }
                        }
                        "stop" | "done" | "completed" | "finish" | "finished" | "success" => {
                            self.agent.active = true;
                            let last_msg = payload.last_assistant_message.or(payload.prompt).unwrap_or_default();
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::Completed {
                                    summary: "Task finished".into(),
                                    last_message: last_msg,
                                    timestamp: now,
                                };
                            }
                        }
                        "error" | "fail" | "failed" | "crash" | "panic" | "exception" => {
                            self.agent.active = true;
                            let msg = payload.last_assistant_message
                                .or(payload.prompt)
                                .or(payload.tool_name)
                                .unwrap_or_else(|| "Error occurred".into());
                            self.agent.logs.push(format!("✖ Error: {}", msg));
                            if !has_pending_perm {
                                self.agent.status = noktah_core::model::AgentStatus::Error {
                                    message: msg,
                                    timestamp: now,
                                };
                            }
                        }
                        _ => {}
                    }
                    if self.agent.logs.len() > 100 {
                        let drop_n = self.agent.logs.len() - 100;
                        self.agent.logs.drain(0..drop_n);
                    }
                }
                crate::infrastructure::ipc::IpcEvent::PermissionRequest {
                    request_id,
                    tool_name,
                    tool_input,
                    suggestions,
                    session_title,
                    responder,
                } => {
                    self.agent.active = true;
                    self.agent.updated_at = now;
                    let req = noktah_core::model::PermissionRequest {
                        request_id,
                        tool_name,
                        tool_input,
                        suggestions,
                        session_title,
                    };
                    self.pending_permissions.push_back(crate::app::QueuedPermission {
                        request: req,
                        responder,
                    });
                    if let Some(front) = self.pending_permissions.front() {
                        self.agent.status = noktah_core::model::AgentStatus::AwaitingApproval(
                            front.request.clone(),
                        );
                    }

                    // Buka notch otomatis untuk menampilkan modal approval.
                    // Hanya pasang spec buka dan tandai frame pertama bila panel
                    // sebelumnya sedang menuju tertutup; bila sudah terbuka,
                    // jangan ganggu geraknya.
                    let was_closing = self.open.target <= 0.5 || self.open_h.target <= 0.5;
                    self.open.target = 1.0;
                    self.open_h.target = 1.0;
                    if was_closing {
                        self.open.set_spec(crate::presentation::spring::MORPH_OPEN_W);
                        self.open_h.set_spec(crate::presentation::spring::MORPH_OPEN_H);
                        permission_opened = true;
                    }
                    self.current_page = crate::app::NotchPage::Agent;
                }
                crate::infrastructure::ipc::IpcEvent::PermissionCanceled(req_id) => {
                    let before = self.pending_permissions.len();
                    self.pending_permissions
                        .retain(|item| item.request.request_id != req_id);
                    if self.pending_permissions.len() != before {
                        if let Some(next) = self.pending_permissions.front() {
                            self.agent.status = noktah_core::model::AgentStatus::AwaitingApproval(
                                next.request.clone(),
                            );
                        } else {
                            self.agent.status = noktah_core::model::AgentStatus::Idle;
                            // Tutup notch jika tidak sedang di-hover kursor
                            if !self.hovered {
                                self.open.target = 0.0;
                                self.open_h.target = 0.0;
                            }
                        }
                    }
                }
            }
        }
        permission_opened
    }

    pub(crate) fn poll_updater(&mut self) {
        while let Ok(st) = self.updater.rx.try_recv() {
            self.update_status = st;
        }
    }

    pub(crate) fn poll_calendar(&mut self) {
        let current_trimmed = self.settings.calendar_ics_path.trim().to_string();
        while let Ok(update) = self.calendar_worker.rx.try_recv() {
            if self.settings.calendar_enabled && update.path_key == current_trimmed {
                self.calendar_events = update.events;
                self.calendar_error = update.error;
            }
        }

        if !self.settings.calendar_enabled {
            self.calendar_error = None;
            self.calendar_debounce_at = None;
            return;
        }

        let path_changed = current_trimmed != self.calendar_path.trim();
        if path_changed {
            self.calendar_path = self.settings.calendar_ics_path.clone();
            self.calendar_events.clear();
            if current_trimmed.is_empty() {
                self.calendar_error = None;
            }
        }

        let debounce_due = self
            .calendar_debounce_at
            .map(|at| at.elapsed() >= Duration::from_millis(400))
            .unwrap_or(false);
        let periodic_due = self.calendar_debounce_at.is_none()
            && self.last_calendar_check.elapsed() >= Duration::from_secs(45);
        let immediate_change = path_changed && self.calendar_debounce_at.is_none();

        if debounce_due || periodic_due || immediate_change {
            self.calendar_debounce_at = None;
            self.last_calendar_check = Instant::now();
            let _ = self.calendar_worker.tx.send(CalendarReq {
                path: current_trimmed,
                default_dir: self.calendar_worker.default_dir.clone(),
                now_sec: chrono::Local::now().timestamp(),
            });
        }
    }

    pub(crate) fn poll_audio_device(&mut self) {
        self.bands
            .set_device_hud_enabled(self.settings.audio_hud_enabled);
        if !self.settings.audio_hud_enabled {
            while self.bands.device_rx.try_recv().is_ok() {}
            return;
        }

        while let Ok(cur_id) = self.bands.device_rx.try_recv() {
            if let Some(prev) = &self.last_audio_dev_name {
                if prev != &cur_id && !self.is_focus_dnd_active() {
                    self.banner = Some((
                        "🎧 Output audio beralih".to_string(),
                        std::time::Instant::now(),
                    ));
                }
            }
            self.last_audio_dev_name = Some(cur_id);
        }
    }

    pub(crate) fn poll_file_drop(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let mut shelf_paths: Vec<std::path::PathBuf> = Vec::new();
        let mut first_lrc: Option<std::path::PathBuf> = None;
        for df in dropped {
            let Some(path) = df.path else { continue };
            let is_lrc = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("lrc"));
            if is_lrc {
                if first_lrc.is_none() {
                    first_lrc = Some(path);
                }
            } else if self.settings.file_shelf_enabled
                && !self.file_shelf.iter().any(|f| f.path == path)
            {
                shelf_paths.push(path);
            }
        }
        if let Some(lrc_path) = first_lrc {
            let _ = self.import_local_lrc_from_path(&lrc_path);
        }
        if !shelf_paths.is_empty() {
            let _ = self.bg_io.tx.send(BgIoCmd::ReadFileDropMeta(shelf_paths));
        }
    }

    pub(crate) fn poll_bg_io(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.bg_io.rx.try_recv() {
            if self.shutdown_pending && !matches!(ev, BgIoEvent::ShutdownReady { .. }) {
                continue;
            }
            match ev {
                BgIoEvent::HookPathStatus(present) => {
                    self.hook_path_cached = Some(present);
                    self.hook_path_checking = false;
                }
                BgIoEvent::HookPathUpdated {
                    enabled,
                    result,
                    current,
                } => {
                    self.hook_path_busy = false;
                    self.hook_path_cached = Some(current);
                    match result {
                        Ok(()) => {
                            let msg_key = if enabled {
                                "settings.hook_path_added"
                            } else {
                                "settings.hook_path_removed"
                            };
                            self.banner = Some((
                                i18n::t(self.lang, msg_key).to_string(),
                                Instant::now(),
                            ));
                        }
                        Err(err) => {
                            self.banner = Some((format!("PATH: {err}"), Instant::now()));
                        }
                    }
                }
                BgIoEvent::SettingsImported { epoch, result } => {
                    if epoch != self.settings_epoch {
                        continue;
                    }
                    match result {
                        Ok(baru) => {
                            self.apply_imported_settings(baru);
                            self.banner =
                                Some((self.tr("settings.imported").to_string(), Instant::now()));
                        }
                        Err(err) => {
                            crate::infrastructure::logger::warn("settings", &err);
                            self.banner =
                                Some((self.tr("settings.import_err").to_string(), Instant::now()));
                        }
                    }
                }
                BgIoEvent::ThemePresetImported { epoch, preset } => {
                    if epoch != self.settings_epoch {
                        continue;
                    }
                    if let Some(preset) = preset {
                        preset.apply_to(&mut self.settings);
                        self.custom_accent_input =
                            self.settings.custom_accent_hex.clone().unwrap_or_default();
                        self.touch_settings();
                        self.banner = Some((
                            i18n::t(self.lang, "settings.preset_imported").to_string(),
                            Instant::now(),
                        ));
                    } else {
                        self.banner = Some((
                            i18n::t(self.lang, "settings.preset_import_err").to_string(),
                            Instant::now(),
                        ));
                    }
                }
                BgIoEvent::AskClipboardText {
                    action,
                    text,
                    stale,
                    target,
                } => {
                    if stale
                        || target.epoch != self.ask_epoch
                        || target.provider != self.settings.provider
                        || target.base_url != self.settings.base_url
                        || target.model != self.settings.model
                        || self.ai_busy
                    {
                        continue;
                    }
                    match text {
                        Some(src) => {
                            self.send_prompt(ask_quick_prompt(action, &src));
                        }
                        None => {
                            self.banner = Some((
                                self.tr("ai.clipboard_empty").to_string(),
                                Instant::now(),
                            ));
                        }
                    }
                }
                BgIoEvent::DroppedFilesMeta(files) => {
                    let mut added = false;
                    for file in files {
                        if !self.file_shelf.iter().any(|f| f.path == file.path) {
                            self.file_shelf.push(file);
                            if self.file_shelf.len() > 5 {
                                self.file_shelf.remove(0);
                            }
                            added = true;
                        }
                    }
                    if added && !self.is_focus_dnd_active() {
                        self.banner = Some((
                            "📁 Berkas ditambahkan ke Drop Shelf".to_string(),
                            Instant::now(),
                        ));
                    }
                }
                BgIoEvent::DiagLogsLoaded {
                    text,
                    copy_to_clipboard,
                } => {
                    self.diag_logs_cache = text.clone();
                    if copy_to_clipboard {
                        ctx.output_mut(|o| o.copied_text = text);
                        self.banner = Some((
                            i18n::t(self.lang, "settings.logs_copied").to_string(),
                            Instant::now(),
                        ));
                    }
                }
                BgIoEvent::DiagLogsCleared => {
                    self.diag_logs_cache.clear();
                    self.banner = Some((
                        i18n::t(self.lang, "settings.logs_cleared").to_string(),
                        Instant::now(),
                    ));
                }
                BgIoEvent::ShutdownReady {
                    attempt_id,
                    staged_restart,
                    result,
                } => {
                    if !self.shutdown_pending || self.active_shutdown_attempt != Some(attempt_id) {
                        continue;
                    }
                    self.shutdown_gate = None;
                    self.active_shutdown_attempt = None;
                    self.shutdown_pending = false;
                    self.shutdown_started_at = None;
                    self.shutdown_staged_restart = false;
                    match result {
                        Ok(()) => {
                            if !staged_restart
                                && (self.persist_gen != self.shutdown_snapshot_gen
                                    || self.save_at.is_some()
                                    || self.notes_save_at.is_some()
                                    || self.lyric_prefs_save_at.is_some())
                            {
                                self.allow_force_quit_until = None;
                                self.begin_shutdown(None);
                                continue;
                            }
                            self.allow_force_quit_until = None;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            if !cfg!(test) {
                                crate::infrastructure::os::cleanup_tray();
                                std::process::exit(0);
                            }
                        }
                        Err(err) => {
                            if staged_restart {
                                self.update_status =
                                    crate::infrastructure::updater::UpdateStatus::Error(err);
                            } else {
                                crate::infrastructure::logger::error(
                                    "shutdown",
                                    &format!("Failed writing pending state before exit: {err:?}"),
                                );
                                self.allow_force_quit_until =
                                    Some(Instant::now() + std::time::Duration::from_secs(10));
                                self.banner = Some((
                                    "Failed to save data before exit; click Quit again to force exit"
                                        .into(),
                                    Instant::now(),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
}
