//! Klien lirik LRCLIB.
//!
//! Tiga tahap: coba `get` dengan durasi (paling akurat), lalu `get` tanpa
//! durasi, lalu `search` dan pilih kandidat dengan skor tertinggi. Hasilnya
//! bisa tersinkron (LRC) atau teks polos.

use noktah_core::lrc::{self, LrcLine};
use noktah_core::lyric_prefs::LyricSource;
use noktah_core::lyrics::{self, Candidate};
use noktah_core::translit;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// Satu hasil lirik yang disimpan ke disk (backward-compatible dengan v2.0.0).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
struct Cached {
    lines: Vec<(f64, String)>,
    synced: bool,
    #[serde(default)]
    provider: String,
    at: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    romaji: Vec<Option<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    translations: BTreeMap<String, Vec<Option<String>>>,
}

fn cache_dir() -> Option<PathBuf> {
    if cfg!(test) {
        None
    } else {
        Some(crate::infrastructure::store::data_dir().join("lyrics"))
    }
}

fn lang_cache_key(lang: noktah_core::Lang) -> &'static str {
    match lang {
        noktah_core::Lang::Id => "id",
        noktah_core::Lang::En => "en",
    }
}

/// Kunci cache: judul + artis + durasi (+ penanda sumber bila non-`Auto`), di-hash supaya aman jadi nama file.
fn cache_key(req: &Request) -> String {
    let input = match req.source.cache_tag() {
        Some(tag) => format!("{}|{}|{}|src={tag}", req.title, req.artist, req.duration),
        None => format!("{}|{}|{}", req.title, req.artist, req.duration),
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn build_lines_from_cached(cached: &Cached, target_lang: noktah_core::Lang) -> Vec<LrcLine> {
    let tr_vec = cached.translations.get(lang_cache_key(target_lang));
    cached
        .lines
        .iter()
        .enumerate()
        .map(|(i, (time, text))| LrcLine {
            time: *time,
            text: text.clone(),
            romaji: cached
                .romaji
                .get(i)
                .cloned()
                .flatten()
                .filter(|r| translit::is_clean_romaji(r)),
            translation: tr_vec.and_then(|v| v.get(i)).cloned().flatten(),
        })
        .collect()
}

fn cache_load_raw_in(dir: &Path, req: &Request) -> Option<(LyricsResult, Cached)> {
    let path = dir.join(format!("{}.json", cache_key(req)));
    let raw = std::fs::read_to_string(path).ok()?;
    let cached: Cached = serde_json::from_str(&raw).ok()?;

    // Cache kedaluwarsa: lirik tersinkron 30 hari, teks polos 1 hari (agar jika ada yang upload lirik sync di hulu segera terbarui).
    let umur = chrono::Local::now().timestamp_millis() - cached.at;
    let max_age_ms = if cached.synced {
        30 * 24 * 3600 * 1000
    } else {
        24 * 3600 * 1000
    };
    if umur > max_age_ms {
        return None;
    }

    let lines = build_lines_from_cached(&cached, req.target_lang);
    let result = LyricsResult {
        track_id: req.track_id.clone(),
        request_id: req.request_id,
        lines,
        synced: cached.synced,
        provider: if cached.provider.is_empty() {
            "Cached".into()
        } else {
            cached.provider.clone()
        },
    };
    Some((result, cached))
}

#[allow(dead_code)]
fn cache_load_in(dir: &Path, req: &Request) -> Option<LyricsResult> {
    cache_load_raw_in(dir, req).map(|(res, _)| res)
}

fn cache_save_in(dir: &Path, req: &Request, cached: &Cached) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let path = dir.join(format!("{}.json", cache_key(req)));
    let tmp = path.with_extension("tmp");
    if let Ok(raw) = serde_json::to_string(cached) {
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn cached_from_result(
    prev: Option<Cached>,
    result: &LyricsResult,
    target_lang: noktah_core::Lang,
) -> Cached {
    let mut translations = prev.map(|c| c.translations).unwrap_or_default();
    let romaji: Vec<Option<String>> = result.lines.iter().map(|l| l.romaji.clone()).collect();
    if result.lines.iter().any(|l| l.translation.is_some()) {
        translations.insert(
            lang_cache_key(target_lang).to_string(),
            result.lines.iter().map(|l| l.translation.clone()).collect(),
        );
    }
    Cached {
        lines: result
            .lines
            .iter()
            .map(|l| (l.time, l.text.clone()))
            .collect(),
        synced: result.synced,
        provider: result.provider.clone(),
        at: chrono::Local::now().timestamp_millis(),
        romaji: if romaji.iter().any(|r| r.is_some()) {
            romaji
        } else {
            Vec::new()
        },
        translations,
    }
}

/// GET dengan percobaan ulang untuk 429 dan 5xx, berhenti segera bila request sudah usang.
fn get_json(
    agent: &ureq::Agent,
    url: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<serde_json::Value> {
    for attempt in 0..3 {
        if cancelled() {
            return None;
        }
        match agent.get(url).call() {
            Ok(resp) => return resp.into_body().read_json().ok(),
            Err(ureq::Error::StatusCode(code)) if code == 429 || code >= 500 => {
                if cancelled() {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(400 * (attempt + 1)));
            }
            Err(_) => return None,
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct LyricsResult {
    pub track_id: String,
    pub request_id: u64,
    pub lines: Vec<LrcLine>,
    pub synced: bool,
    pub provider: String,
}

impl LyricsResult {
    pub(crate) fn not_found(req: &Request) -> Self {
        Self {
            track_id: req.track_id.clone(),
            request_id: req.request_id,
            lines: Vec::new(),
            synced: false,
            provider: String::new(),
        }
    }
}

pub struct LyricsHandle {
    pub rx: Receiver<LyricsResult>,
    pub tx: std::sync::mpsc::Sender<Request>,
    pub latest_gen: Arc<AtomicU64>,
}

impl LyricsHandle {
    pub fn set_latest_gen(&self, gen: u64) {
        self.latest_gen.store(gen, Ordering::Release);
    }

    #[cfg(test)]
    pub fn dummy() -> Self {
        let (_, rx) = channel();
        let (tx, _) = channel();
        Self {
            rx,
            tx,
            latest_gen: Arc::new(AtomicU64::new(0)),
        }
    }
}

#[derive(Clone)]
pub struct AiConfigSnapshot {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub keyless: bool,
}

impl std::fmt::Debug for AiConfigSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiConfigSnapshot")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &if self.api_key.is_empty() { "" } else { "[REDACTED]" })
            .field("keyless", &self.keyless)
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub track_id: String,
    pub request_id: u64,
    pub title: String,
    pub artist: String,
    pub duration: i64,
    pub album: String,
    pub want_romaji: bool,
    pub want_translate: bool,
    pub target_lang: noktah_core::Lang,
    pub ai: Option<AiConfigSnapshot>,
    pub source: LyricSource,
    pub is_local: bool,
    pub allow_remote_enrich: bool,
    pub local_lines: Option<Vec<LrcLine>>,
}

/// Penjaga privasi: lirik lokal tidak boleh dikirim ke layanan pengayaan online
/// (Google Translate / AI) kecuali pengguna secara eksplisit mengizinkannya.
pub(crate) fn allows_remote_enrich(req: &Request) -> bool {
    let is_local = req.is_local || req.source == LyricSource::LocalLrc;
    !is_local || req.allow_remote_enrich
}

/// Urutan penyedia lirik yang boleh dipanggil berdasarkan pilihan sumber.
#[cfg(test)]
pub(crate) fn selected_provider_order(source: LyricSource) -> &'static [&'static str] {
    match source {
        LyricSource::Auto => &["LRCLIB", "KuGou", "NetEase"],
        LyricSource::Lrclib => &["LRCLIB"],
        LyricSource::Kugou => &["KuGou"],
        LyricSource::Netease => &["NetEase"],
        LyricSource::LocalLrc => &[],
    }
}

/// Menambahkan transliterasi offline deterministik Hangul/Kana ke baris yang belum punya romaji,
/// sekaligus membersihkan entri romaji kotor yang masih bercampur Kanji/Kana/Hangul.
pub(crate) fn apply_local_romaji(lines: &mut [LrcLine]) -> bool {
    let mut changed = false;
    for line in lines.iter_mut() {
        if let Some(existing) = line.romaji.as_deref() {
            if !translit::is_clean_romaji(existing) {
                line.romaji = None;
                changed = true;
            }
        }
        if line.romaji.is_none() {
            if let Some(ro) = translit::transliterate_line(&line.text) {
                line.romaji = Some(ro);
                changed = true;
            }
        }
    }
    changed
}

fn needs_remote_romaji(lines: &[LrcLine]) -> bool {
    lines.iter().any(|l| {
        translit::needs_transliteration(&l.text)
            && !l
                .romaji
                .as_deref()
                .map(translit::is_clean_romaji)
                .unwrap_or(false)
    })
}

fn needs_ai_translate(lines: &[LrcLine]) -> bool {
    lines.iter().any(|l| {
        !l.text.trim().is_empty()
            && l.translation
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
    })
}

fn strip_list_prefix(line: &str) -> &str {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        return rest.trim();
    }
    let digit_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len > 0 {
        let after_digits = &trimmed[digit_len..];
        if let Some(after_punct) = after_digits
            .strip_prefix('.')
            .or_else(|| after_digits.strip_prefix(')'))
        {
            if after_punct.starts_with(char::is_whitespace) {
                return after_punct.trim();
            }
        }
    }
    trimmed
}

/// Mem-parse output array string JSON (atau daftar bernomor) dari AI batch enrichment.
pub(crate) fn parse_batch_ai_response(raw: &str, expected_len: usize) -> Option<Vec<String>> {
    if expected_len == 0 {
        return Some(Vec::new());
    }
    let trimmed = raw.trim();
    if let Ok(arr) = serde_json::from_str::<Vec<String>>(trimmed) {
        if arr.len() == expected_len {
            return Some(arr);
        }
    }
    if let (Some(start), Some(end)) = (trimmed.find('['), trimmed.rfind(']')) {
        if start < end {
            if let Ok(arr) = serde_json::from_str::<Vec<String>>(&trimmed[start..=end]) {
                if arr.len() == expected_len {
                    return Some(arr);
                }
            }
        }
    }

    if trimmed.starts_with('[') {
        return None;
    }

    let cleaned_lines: Vec<String> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .map(|l| strip_list_prefix(l).trim_matches('"').to_string())
        .collect();
    if cleaned_lines.len() == expected_len {
        return Some(cleaned_lines);
    }
    None
}

fn ai_enrich_batch(
    agent: &ureq::Agent,
    ai: &AiConfigSnapshot,
    lines: &mut [LrcLine],
    want_romaji: bool,
    want_translate: bool,
    target_lang: noktah_core::Lang,
    cancelled: &dyn Fn() -> bool,
) -> bool {
    if cfg!(test) || (!ai.keyless && ai.api_key.trim().is_empty()) {
        return false;
    }

    const CHUNK_LEN: usize = 40;
    let url = format!("{}/chat/completions", ai.base_url.trim_end_matches('/'));
    let mut updated = false;

    for chunk in lines.chunks_mut(CHUNK_LEN) {
        if cancelled() {
            return updated;
        }
        let need_ro_chunk = want_romaji && needs_remote_romaji(chunk);
        let need_tr_chunk = want_translate && needs_ai_translate(chunk);
        if !need_ro_chunk && !need_tr_chunk {
            continue;
        }

        let input_lines: Vec<&str> = chunk.iter().map(|l| l.text.as_str()).collect();
        let Ok(input_json) = serde_json::to_string(&input_lines) else {
            continue;
        };

        if need_ro_chunk {
            let prompt = format!(
                "Romanize each Japanese/Korean/Chinese lyric line cleanly into Latin script (Hepburn for Japanese kanji+kana, Revised Romanization for Korean, Pinyin for Chinese). Keep exact array length {}. Return ONLY a JSON array of {} strings matching input lines 1:1:\n{}",
                chunk.len(),
                chunk.len(),
                input_json
            );
            if let Some(items) = call_ai_json_array(agent, &url, ai, &prompt, chunk.len()) {
                for (line, val) in chunk.iter_mut().zip(items.into_iter()) {
                    let clean = translit::normalize_romaji(&val);
                    let can_overwrite_romaji = translit::needs_transliteration(&line.text)
                        && !line
                            .romaji
                            .as_deref()
                            .map(translit::is_clean_romaji)
                            .unwrap_or(false);
                    if can_overwrite_romaji
                        && translit::is_clean_romaji(&clean)
                        && clean != line.text.trim()
                    {
                        line.romaji = Some(clean);
                        updated = true;
                    }
                }
            }
        }

        if need_tr_chunk {
            if cancelled() {
                return updated;
            }
            let lang_name = match target_lang {
                noktah_core::Lang::Id => "natural Indonesian",
                noktah_core::Lang::En => "natural English",
            };
            let prompt = format!(
                "Translate each song lyric line into {}. Keep exact array length {} (if already in {}, keep concise or preserve original meaning). Return ONLY a JSON array of {} strings matching input lines 1:1:\n{}",
                lang_name,
                chunk.len(),
                lang_name,
                chunk.len(),
                input_json
            );
            if let Some(items) = call_ai_json_array(agent, &url, ai, &prompt, chunk.len()) {
                for (line, val) in chunk.iter_mut().zip(items.into_iter()) {
                    let v = val.trim();
                    let missing_tr = line
                        .translation
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty();
                    if missing_tr && !v.is_empty() && v != line.text.trim() {
                        line.translation = Some(v.to_string());
                        updated = true;
                    }
                }
            }
        }
    }

    updated
}

fn call_ai_json_array(
    agent: &ureq::Agent,
    url: &str,
    ai: &AiConfigSnapshot,
    prompt: &str,
    expected_len: usize,
) -> Option<Vec<String>> {
    let body = serde_json::json!({
        "model": ai.model,
        "messages": [
            { "role": "user", "content": prompt }
        ],
        "stream": false,
    });
    let mut request = agent.post(url).header("Content-Type", "application/json");
    if !ai.api_key.trim().is_empty() {
        request = request.header("Authorization", &format!("Bearer {}", ai.api_key.trim()));
    }
    let resp = request.send(&body.to_string()).ok()?;
    let json: serde_json::Value = resp.into_body().read_json().ok()?;
    let content = json["choices"][0]["message"]["content"].as_str()?;
    parse_batch_ai_response(content, expected_len)
}

/// Mengekstrak string romanisasi dari respons JSON Google Translate `dt=rm`.
pub(crate) fn parse_google_dt_rm(json: &serde_json::Value) -> Option<String> {
    let segs = json.get(0)?.as_array()?;
    let mut out = String::new();
    for seg in segs {
        if let Some(rm) = seg.get(3).and_then(|v| v.as_str()) {
            let trimmed = rm.trim();
            if !trimmed.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(trimmed);
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn fetch_google_dt_rm(agent: &ureq::Agent, sl: &str, text: &str) -> Option<String> {
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl=en&dt=rm&q={}",
        sl,
        urlencode(text)
    );
    let resp = agent.get(&url).call().ok()?;
    let json: serde_json::Value = resp.into_body().read_json().ok()?;
    parse_google_dt_rm(&json)
}

/// Romanisasi online tanpa API key via Google Translate `dt=rm` untuk baris berkanji/CJK.
fn google_romaji_batch(
    agent: &ureq::Agent,
    lines: &mut [LrcLine],
    cancelled: &dyn Fn() -> bool,
) -> bool {
    if cfg!(test) {
        return false;
    }

    let sl = if lines.iter().any(|l| translit::contains_kana(&l.text)) {
        "ja"
    } else if lines.iter().any(|l| translit::contains_hangul(&l.text)) {
        "ko"
    } else if lines.iter().any(|l| translit::contains_cjk_ideograph(&l.text)) {
        "zh-CN"
    } else {
        "auto"
    };

    let targets: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            translit::contains_cjk_ideograph(&l.text)
                && !l
                    .romaji
                    .as_deref()
                    .map(translit::is_clean_romaji)
                    .unwrap_or(false)
        })
        .map(|(i, _)| i)
        .collect();

    if targets.is_empty() {
        return false;
    }

    let mut chunks: Vec<Vec<usize>> = Vec::new();
    let mut cur_chunk: Vec<usize> = Vec::new();
    let mut cur_enc_len = 0usize;
    for idx in targets {
        let enc_len = urlencode(&lines[idx].text).len();
        if !cur_chunk.is_empty() && (cur_chunk.len() >= 10 || cur_enc_len + enc_len > 1400) {
            chunks.push(std::mem::take(&mut cur_chunk));
            cur_enc_len = 0;
        }
        cur_chunk.push(idx);
        cur_enc_len += enc_len;
    }
    if !cur_chunk.is_empty() {
        chunks.push(cur_chunk);
    }

    let mut updated = false;
    for chunk in chunks {
        if cancelled() {
            return updated;
        }

        let mut sentinel_num: u32 = 90713;
        let mut sentinel = sentinel_num.to_string();
        while chunk.iter().any(|&idx| lines[idx].text.contains(&sentinel)) {
            sentinel_num += 1;
            sentinel = sentinel_num.to_string();
        }

        let joined = chunk
            .iter()
            .map(|&idx| lines[idx].text.replace(['\r', '\n'], " "))
            .collect::<Vec<_>>()
            .join(&format!("\n{sentinel}\n"));

        if let Some(raw_rm) = fetch_google_dt_rm(agent, sl, &joined) {
            let parts: Vec<&str> = raw_rm.split(&sentinel).collect();
            if parts.len() == chunk.len() {
                for (&idx, part) in chunk.iter().zip(parts.into_iter()) {
                    let clean = translit::normalize_romaji(part);
                    if translit::is_clean_romaji(&clean) && clean != lines[idx].text.trim() {
                        lines[idx].romaji = Some(clean);
                        updated = true;
                    }
                }
                continue;
            }
        }

        // Fallback per-baris jika jumlah pemisah sentinel tidak cocok.
        for &idx in &chunk {
            if cancelled() {
                return updated;
            }
            if let Some(raw_rm) = fetch_google_dt_rm(agent, sl, &lines[idx].text) {
                let clean = translit::normalize_romaji(&raw_rm);
                if translit::is_clean_romaji(&clean) && clean != lines[idx].text.trim() {
                    lines[idx].romaji = Some(clean);
                    updated = true;
                }
            }
        }
    }

    updated
}

pub fn spawn(ctx: egui::Context) -> LyricsHandle {
    spawn_with_fetcher(ctx, fetch)
}

fn spawn_with_fetcher<F>(ctx: egui::Context, fetcher: F) -> LyricsHandle
where
    F: Fn(&Request, &dyn Fn() -> bool) -> Option<LyricsResult> + Send + 'static,
{
    let (tx_result, rx_result) = channel();
    let (tx_req, rx_req) = channel::<Request>();
    let latest_gen = Arc::new(AtomicU64::new(0));
    let worker_gen = Arc::clone(&latest_gen);

    let _ = std::thread::Builder::new()
        .name("noktah-lyrics".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let ai_agent: ureq::Agent = ureq::Agent::config_builder()
                    .timeout_connect(Some(Duration::from_secs(6)))
                    .timeout_global(Some(Duration::from_secs(20)))
                    .user_agent("Noktah/1.0 (https://github.com/AffanShz/noktah)")
                    .build()
                    .into();

            let mut pending: Option<Request> = None;
            loop {
                let mut req = match pending.take() {
                    Some(p) => p,
                    None => match rx_req.recv() {
                        Ok(r) => r,
                        Err(_) => break,
                    },
                };
                while let Ok(newer) = rx_req.try_recv() {
                    req = newer;
                }

                let cancelled = || worker_gen.load(Ordering::Acquire) != req.request_id;
                if cancelled() {
                    continue;
                }

                let is_local = req.is_local || req.source == LyricSource::LocalLrc;
                let use_cache = !is_local;
                let cached_dir = if use_cache { cache_dir() } else { None };
                let cache_hit = cached_dir
                    .as_deref()
                    .and_then(|dir| cache_load_raw_in(dir, &req));
                let (mut result, mut prev_cached) = if is_local {
                    if !allows_remote_enrich(&req) {
                        // Fail-closed: jangan pernah kirim lirik lokal ke layanan online atau cache.
                        continue;
                    }
                    match req.local_lines.clone().filter(|lines| !lines.is_empty()) {
                        Some(lines) => (
                            LyricsResult {
                                track_id: req.track_id.clone(),
                                request_id: req.request_id,
                                lines,
                                synced: true,
                                provider: LyricSource::LocalLrc.provider_name().to_string(),
                            },
                            None,
                        ),
                        None => continue,
                    }
                } else {
                    match cache_hit {
                        Some((hit, raw)) => (hit, Some(raw)),
                        None => match fetcher(&req, &cancelled) {
                            Some(fetched) => (fetched, None),
                            None => {
                                if !cancelled() {
                                    let _ = tx_result.send(LyricsResult::not_found(&req));
                                    ctx.request_repaint();
                                }
                                continue;
                            }
                        },
                    }
                };
                result.request_id = req.request_id;
                if cancelled() {
                    continue;
                }

                let mut cache_dirty = use_cache && prev_cached.is_none() && !result.lines.is_empty();
                // Transliterasi offline selalu diizinkan termasuk untuk lirik lokal.
                if req.want_romaji && apply_local_romaji(&mut result.lines) && use_cache {
                    cache_dirty = true;
                }
                if cache_dirty {
                    let next_cached = cached_from_result(prev_cached.take(), &result, req.target_lang);
                    if let Some(dir) = cached_dir.as_deref() {
                        cache_save_in(dir, &req, &next_cached);
                    }
                    prev_cached = Some(next_cached);
                }

                let _ = tx_result.send(result.clone());
                ctx.request_repaint();

                if let Ok(newer) = rx_req.try_recv() {
                    pending = Some(newer);
                    continue;
                }

                let allow_remote = allows_remote_enrich(&req);

                if allow_remote
                    && req.want_romaji
                    && needs_remote_romaji(&result.lines)
                    && !result.lines.is_empty()
                {
                    if google_romaji_batch(&ai_agent, &mut result.lines, &cancelled) {
                        if use_cache {
                            let next_cached =
                                cached_from_result(prev_cached.take(), &result, req.target_lang);
                            if let Some(dir) = cached_dir.as_deref() {
                                cache_save_in(dir, &req, &next_cached);
                            }
                            prev_cached = Some(next_cached);
                        }
                        if let Ok(newer) = rx_req.try_recv() {
                            pending = Some(newer);
                            continue;
                        }
                        if !cancelled() {
                            let _ = tx_result.send(result.clone());
                            ctx.request_repaint();
                        }
                    }
                }

                let want_ai_ro = req.want_romaji && needs_remote_romaji(&result.lines);
                let want_ai_tr = req.want_translate && needs_ai_translate(&result.lines);
                if allow_remote && (want_ai_ro || want_ai_tr) && !result.lines.is_empty() {
                    if let Some(ref ai) = req.ai {
                        if ai_enrich_batch(
                            &ai_agent,
                            ai,
                            &mut result.lines,
                            want_ai_ro,
                            want_ai_tr,
                            req.target_lang,
                            &cancelled,
                        ) {
                            if use_cache {
                                let next_cached =
                                    cached_from_result(prev_cached, &result, req.target_lang);
                                if let Some(dir) = cached_dir.as_deref() {
                                    cache_save_in(dir, &req, &next_cached);
                                }
                            }
                            if let Ok(newer) = rx_req.try_recv() {
                                pending = Some(newer);
                                continue;
                            }
                            if !cancelled() {
                                let _ = tx_result.send(result);
                                ctx.request_repaint();
                            }
                        }
                    }
                }
            }
        });

    LyricsHandle {
        rx: rx_result,
        tx: tx_req,
        latest_gen,
    }
}

fn fetch(req: &Request, cancelled: &dyn Fn() -> bool) -> Option<LyricsResult> {
    if req.is_local || req.source == LyricSource::LocalLrc {
        return None;
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .user_agent("Noktah/1.0 (https://github.com/AffanShz/noktah)")
        .build()
        .into();

    let clean_title = noktah_core::lyrics::clean_search_title(&req.title);
    let title_to_use = if clean_title.is_empty() {
        req.title.as_str()
    } else {
        clean_title.as_str()
    };

    match req.source {
        LyricSource::Lrclib => return fetch_lrclib(&agent, req, title_to_use, cancelled),
        LyricSource::Kugou => return fetch_kugou(&agent, req, title_to_use, cancelled),
        LyricSource::Netease => return fetch_netease(&agent, req, title_to_use, cancelled),
        LyricSource::LocalLrc => return None,
        LyricSource::Auto => {}
    }

    let mut fallback_plain: Option<LyricsResult> = None;

    // 1. Coba LRCLIB (Direct Get & Search) - prioritaskan lirik tersinkronisasi
    if let Some(res) = fetch_lrclib(&agent, req, title_to_use, cancelled) {
        if res.synced {
            return Some(res);
        }
        fallback_plain = Some(res);
    }
    if cancelled() {
        return None;
    }

    // 2. Fallback ke KuGou Mobile API
    if let Some(res) = fetch_kugou(&agent, req, title_to_use, cancelled) {
        if res.synced {
            return Some(res);
        }
        if fallback_plain.is_none() {
            fallback_plain = Some(res);
        }
    }
    if cancelled() {
        return None;
    }

    // 3. Fallback ke NetEase Cloud Music
    if let Some(res) = fetch_netease(&agent, req, title_to_use, cancelled) {
        if res.synced {
            return Some(res);
        }
        if fallback_plain.is_none() {
            fallback_plain = Some(res);
        }
    }
    if cancelled() {
        return None;
    }

    // Kembalikan lirik polos jika tidak ada satu pun provider yang memiliki lirik tersinkron
    fallback_plain
}

fn fetch_lrclib(
    agent: &ureq::Agent,
    req: &Request,
    clean_title: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<LyricsResult> {
    let artist_trimmed = req.artist.trim();
    let artist = urlencode(&req.artist);
    let title = urlencode(clean_title);
    let album = urlencode(&req.album);

    let mut plain_fallback: Option<LyricsResult> = None;

    // 1a. Coba get langsung dengan durasi (hanya jika artis terisi):
    if req.duration > 0 && !artist_trimmed.is_empty() {
        let url = format!(
            "https://lrclib.net/api/get?artist_name={artist}&track_name={title}&duration={}",
            req.duration
        );
        if let Some((lines, synced)) = parse_response(agent, &url, cancelled) {
            if synced {
                return Some(LyricsResult {
                    track_id: req.track_id.clone(),
                    request_id: req.request_id,
                    lines,
                    synced: true,
                    provider: "LRCLIB".into(),
                });
            } else if plain_fallback.is_none() {
                plain_fallback = Some(LyricsResult {
                    track_id: req.track_id.clone(),
                    request_id: req.request_id,
                    lines,
                    synced: false,
                    provider: "LRCLIB".into(),
                });
            }
        }

        // Jika judul asli berbeda dari judul bersih, coba juga judul aslinya
        if clean_title != req.title && !cancelled() {
            let raw_title = urlencode(&req.title);
            let url_raw = format!(
                "https://lrclib.net/api/get?artist_name={artist}&track_name={raw_title}&duration={}",
                req.duration
            );
            if let Some((lines, synced)) = parse_response(agent, &url_raw, cancelled) {
                if synced {
                    return Some(LyricsResult {
                        track_id: req.track_id.clone(),
                        request_id: req.request_id,
                        lines,
                        synced: true,
                        provider: "LRCLIB".into(),
                    });
                } else if plain_fallback.is_none() {
                    plain_fallback = Some(LyricsResult {
                        track_id: req.track_id.clone(),
                        request_id: req.request_id,
                        lines,
                        synced: false,
                        provider: "LRCLIB".into(),
                    });
                }
            }
        }
    }

    // 1b. Tanpa durasi — beberapa unggahan tidak mencantumkannya.
    if !artist_trimmed.is_empty() && !cancelled() {
        let url_no_dur = format!("https://lrclib.net/api/get?artist_name={artist}&track_name={title}");
        if let Some((lines, synced)) = parse_response(agent, &url_no_dur, cancelled) {
            if synced {
                return Some(LyricsResult {
                    track_id: req.track_id.clone(),
                    request_id: req.request_id,
                    lines,
                    synced: true,
                    provider: "LRCLIB".into(),
                });
            } else if plain_fallback.is_none() {
                plain_fallback = Some(LyricsResult {
                    track_id: req.track_id.clone(),
                    request_id: req.request_id,
                    lines,
                    synced: false,
                    provider: "LRCLIB".into(),
                });
            }
        }
    }

    // 1c. Pencarian kandidat: coba dengan album, tanpa album, dan query umum `q`
    let mut search_urls = Vec::new();
    if !artist_trimmed.is_empty() {
        if !req.album.is_empty() {
            search_urls.push(format!(
                "https://lrclib.net/api/search?track_name={title}&artist_name={artist}&album_name={album}"
            ));
        }
        search_urls.push(format!(
            "https://lrclib.net/api/search?track_name={title}&artist_name={artist}"
        ));
    }
    let q_query = if artist_trimmed.is_empty() {
        clean_title.to_string()
    } else {
        format!("{} {}", clean_title, req.artist)
    };
    search_urls.push(format!(
        "https://lrclib.net/api/search?q={}",
        urlencode(&q_query)
    ));

    for search_url in search_urls {
        if cancelled() {
            return plain_fallback;
        }
        let Some(json) = get_json(agent, &search_url, cancelled) else { continue };
        let Some(items) = json.as_array() else { continue };
        if items.is_empty() {
            continue;
        }

        let mut kandidat: Vec<Candidate> = Vec::new();
        let mut teks: Vec<(Option<String>, Option<String>)> = Vec::new();

        for item in items {
            let judul = item["trackName"].as_str().unwrap_or_default().to_string();
            let artis = item["artistName"].as_str().unwrap_or_default().to_string();
            let durasi = item["duration"].as_f64().unwrap_or(0.0) as i64;
            kandidat.push(Candidate {
                title: judul,
                artist: artis,
                duration: durasi,
            });
            teks.push((
                item["syncedLyrics"].as_str().map(str::to_string),
                item["plainLyrics"].as_str().map(str::to_string),
            ));
        }

        // Prioritas tertinggi: cari kandidat yang punya synced lyrics valid (bukan tag kosong saja)
        let synced_indices: Vec<usize> = teks
            .iter()
            .enumerate()
            .filter_map(|(i, (synced, _))| {
                if synced
                    .as_deref()
                    .is_some_and(|raw| !noktah_core::lrc::parse_lrc(raw).is_empty())
                {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();

        if !synced_indices.is_empty() {
            let synced_candidates: Vec<Candidate> = synced_indices
                .iter()
                .map(|&i| kandidat[i].clone())
                .collect();
            if let Some((sub_idx, _)) = lyrics::best(&synced_candidates, clean_title, &req.artist, req.duration, 0.40) {
                let orig_idx = synced_indices[sub_idx];
                if let Some(raw) = &teks[orig_idx].0 {
                    let lines = noktah_core::lrc::parse_lrc(raw);
                    if !lines.is_empty() {
                        return Some(LyricsResult {
                            track_id: req.track_id.clone(),
                            request_id: req.request_id,
                            lines,
                            synced: true,
                            provider: "LRCLIB".into(),
                        });
                    }
                }
            }
        }

        // Simpan plain fallback jika belum ada
        if plain_fallback.is_none() {
            if let Some((idx, _)) = lyrics::best(&kandidat, clean_title, &req.artist, req.duration, 0.45) {
                if let Some(raw) = &teks[idx].1 {
                    let lines: Vec<LrcLine> = raw
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .map(|l| LrcLine::new(-1.0, l.trim()))
                        .collect();
                    if !lines.is_empty() {
                        plain_fallback = Some(LyricsResult {
                            track_id: req.track_id.clone(),
                            request_id: req.request_id,
                            lines,
                            synced: false,
                            provider: "LRCLIB".into(),
                        });
                    }
                }
            }
        }
    }

    plain_fallback
}

#[allow(dead_code)]
fn fetch_betterlyrics(
    agent: &ureq::Agent,
    req: &Request,
    clean_title: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<LyricsResult> {
    let title = urlencode(clean_title);
    let artist = urlencode(&req.artist);
    let mut url = format!("https://lyrics-api.boidu.dev/getLyrics?s={title}&a={artist}");
    if req.duration > 0 {
        url.push_str(&format!("&d={}", req.duration));
    }
    if !req.album.is_empty() {
        url.push_str(&format!("&al={}", urlencode(&req.album)));
    }

    let json: serde_json::Value = get_json(agent, &url, cancelled)?;
    let ttml = json["ttml"].as_str()?;
    let lines = parse_ttml(ttml);
    if !lines.is_empty() {
        Some(LyricsResult {
            track_id: req.track_id.clone(),
            request_id: req.request_id,
            lines,
            synced: true,
            provider: "BetterLyrics".into(),
        })
    } else {
        None
    }
}

fn fetch_netease(
    agent: &ureq::Agent,
    req: &Request,
    clean_title: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<LyricsResult> {
    let query = if req.artist.trim().is_empty() {
        clean_title.to_string()
    } else {
        format!("{} {}", clean_title, req.artist)
    };
    let url = format!(
        "https://music.163.com/api/search/get?s={}&type=1&limit=5",
        urlencode(&query)
    );
    let json: serde_json::Value = get_json(agent, &url, cancelled)?;
    let songs = json.get("result")?.get("songs")?.as_array()?;
    if songs.is_empty() {
        return None;
    }

    let mut kandidat = Vec::new();
    let mut ids = Vec::new();

    for song in songs {
        let Some(id) = song.get("id").and_then(|v| v.as_i64()) else {
            continue;
        };
        let judul = song
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let durasi_ms = song.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
        let durasi = durasi_ms / 1000;
        let mut artis_list = Vec::new();
        if let Some(artists) = song.get("artists").and_then(|a| a.as_array()) {
            for a in artists {
                if let Some(nama) = a.get("name").and_then(|n| n.as_str()) {
                    artis_list.push(nama);
                }
            }
        }
        let artis = artis_list.join(", ");
        kandidat.push(Candidate {
            title: judul,
            artist: artis,
            duration: durasi,
        });
        ids.push(id);
    }

    let (best_idx, _) = lyrics::best(&kandidat, clean_title, &req.artist, req.duration, 0.45)?;
    let song_id = ids.get(best_idx)?;

    let lyric_url =
        format!("https://music.163.com/api/song/lyric?id={song_id}&lv=1&kv=1&tv=1&rv=1");
    let lyric_json: serde_json::Value = get_json(agent, &lyric_url, cancelled)?;
    parse_netease_lyric_json(req, &lyric_json)
}

/// Mengurai respons JSON lirik NetEase termasuk `romalrc` dan `tlyric` yang cocok bahasanya.
pub(crate) fn parse_netease_lyric_json(
    req: &Request,
    lyric_json: &serde_json::Value,
) -> Option<LyricsResult> {
    let lrc_raw = lyric_json.get("lrc")?.get("lyric")?.as_str()?;

    let mut lines = lrc::parse_lrc(lrc_raw);
    let synced = !lines.is_empty();
    if !synced {
        lines = lrc_raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| LrcLine::new(-1.0, l.trim()))
            .collect();
    }
    if lines.is_empty() {
        return None;
    }

    if let Some(roma_raw) = lyric_json
        .get("romalrc")
        .and_then(|v| v.get("lyric"))
        .and_then(|v| v.as_str())
    {
        if !roma_raw.trim().is_empty() {
            lrc::align_secondary_lrc(&mut lines, roma_raw, true);
        }
    }

    if let Some(t_raw) = lyric_json
        .get("tlyric")
        .and_then(|v| v.get("lyric"))
        .and_then(|v| v.as_str())
    {
        let parsed_tr = lrc::parse_lrc(t_raw);
        let sample: Vec<&str> = if !parsed_tr.is_empty() {
            parsed_tr.iter().map(|l| l.text.as_str()).take(12).collect()
        } else {
            t_raw
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(12)
                .collect()
        };
        if translit::looks_like_target_lang(&sample, req.target_lang) {
            lrc::align_secondary_lrc(&mut lines, t_raw, false);
        }
    }

    Some(LyricsResult {
        track_id: req.track_id.clone(),
        request_id: req.request_id,
        lines,
        synced,
        provider: "NetEase".into(),
    })
}

fn fetch_kugou(
    agent: &ureq::Agent,
    req: &Request,
    clean_title: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<LyricsResult> {
    let query = if req.artist.trim().is_empty() {
        clean_title.to_string()
    } else {
        format!("{} - {}", clean_title, req.artist)
    };
    let url = format!(
        "https://mobilecdn.kugou.com/api/v3/search/song?format=json&keyword={}&page=1&pagesize=5",
        urlencode(&query)
    );
    let json: serde_json::Value = get_json(agent, &url, cancelled)?;
    let info = json.get("data")?.get("info")?.as_array()?;
    if info.is_empty() {
        return None;
    }

    let mut kandidat = Vec::new();
    let mut hashes = Vec::new();

    for song in info {
        let Some(hash) = song.get("hash").and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        let judul = song
            .get("songname")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let artis = song
            .get("singername")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let durasi = song.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);

        kandidat.push(Candidate {
            title: judul,
            artist: artis,
            duration: durasi,
        });
        hashes.push(hash);
    }

    let (best_idx, _) = lyrics::best(&kandidat, clean_title, &req.artist, req.duration, 0.45)?;
    let song_hash = hashes.get(best_idx)?;

    let search_lyr_url = format!(
        "https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash={}",
        urlencode(song_hash)
    );
    let lyr_json: serde_json::Value = get_json(agent, &search_lyr_url, cancelled)?;
    let candidate = lyr_json.get("candidates")?.as_array()?.first()?;
    let cand_id = candidate.get("id")?.as_i64()?;
    let cand_key = candidate.get("accesskey")?.as_str()?;

    let download_url = format!(
        "https://lyrics.kugou.com/download?ver=1&client=pc&id={cand_id}&accesskey={}&fmt=lrc&charset=utf8",
        urlencode(cand_key)
    );
    let down_json: serde_json::Value = get_json(agent, &download_url, cancelled)?;
    let b64_content = down_json.get("content")?.as_str()?;
    let decoded = decode_base64(b64_content)?;
    let clean_decoded = decoded.trim_start_matches('\u{feff}');

    let lines = noktah_core::lrc::parse_lrc(clean_decoded);
    if !lines.is_empty() {
        Some(LyricsResult {
            track_id: req.track_id.clone(),
            request_id: req.request_id,
            lines,
            synced: true,
            provider: "KuGou".into(),
        })
    } else {
        None
    }
}

fn decode_base64(input: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut seen_pad = false;

    for &b in input.as_bytes() {
        if matches!(b, b'\r' | b'\n' | b' ') {
            continue;
        }
        if b == b'=' {
            seen_pad = true;
            continue;
        }
        if seen_pad {
            return None;
        }
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buf >> bits) as u8);
        }
    }
    String::from_utf8(bytes).ok()
}

#[allow(dead_code)]
fn parse_ttml(raw: &str) -> Vec<noktah_core::lrc::LrcLine> {
    let mut lines = Vec::new();
    let mut pos = 0;
    while let Some(start) = raw[pos..].find("<p ") {
        let tag_start = pos + start;
        let Some(tag_end) = raw[tag_start..].find('>') else { break };
        let tag_header = &raw[tag_start..tag_start + tag_end];
        let Some(p_close) = raw[tag_start + tag_end..].find("</p>") else { break };
        let body = &raw[tag_start + tag_end + 1..tag_start + tag_end + p_close];
        pos = tag_start + tag_end + p_close + 4;

        let time_sec = if let Some(b_idx) = tag_header.find("begin=\"") {
            let after = &tag_header[b_idx + 7..];
            let end_quote = after.find('"').unwrap_or(after.len());
            parse_ttml_time(&after[..end_quote])
        } else if let Some(b_idx) = tag_header.find("begin='") {
            let after = &tag_header[b_idx + 7..];
            let end_quote = after.find('\'').unwrap_or(after.len());
            parse_ttml_time(&after[..end_quote])
        } else {
            continue;
        };

        let mut clean = String::with_capacity(body.len());
        let mut in_tag = false;
        for c in body.chars() {
            if c == '<' {
                in_tag = true;
            } else if c == '>' {
                in_tag = false;
            } else if !in_tag {
                clean.push(c);
            }
        }
        let clean = clean.trim().to_string();
        if !clean.is_empty() {
            lines.push(LrcLine::new(time_sec, clean));
        }
    }
    lines
}

#[allow(dead_code)]
fn parse_ttml_time(s: &str) -> f64 {
    let s = s.trim();
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() == 2 {
            let m: f64 = parts[0].parse().unwrap_or(0.0);
            let sec: f64 = parts[1].parse().unwrap_or(0.0);
            m * 60.0 + sec
        } else if parts.len() == 3 {
            let h: f64 = parts[0].parse().unwrap_or(0.0);
            let m: f64 = parts[1].parse().unwrap_or(0.0);
            let sec: f64 = parts[2].parse().unwrap_or(0.0);
            h * 3600.0 + m * 60.0 + sec
        } else {
            0.0
        }
    } else {
        s.parse::<f64>().unwrap_or(0.0)
    }
}

fn parse_response(
    agent: &ureq::Agent,
    url: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<(Vec<noktah_core::lrc::LrcLine>, bool)> {
    let json: serde_json::Value = get_json(agent, url, cancelled)?;

    if let Some(raw) = json["syncedLyrics"].as_str() {
        let lines = noktah_core::lrc::parse_lrc(raw);
        if !lines.is_empty() {
            return Some((lines, true));
        }
    }

    if let Some(raw) = json["plainLyrics"].as_str() {
        let lines: Vec<LrcLine> = raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| LrcLine::new(-1.0, l.trim()))
            .collect();
        if !lines.is_empty() {
            return Some((lines, false));
        }
    }

    None
}

fn urlencode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_base64() {
        assert_eq!(decode_base64("SGVsbG8gV29ybGQ=").as_deref(), Some("Hello World"));
        assert_eq!(decode_base64("WzAwOjAxLjAwXUxpcmlr").as_deref(), Some("[00:01.00]Lirik"));
        assert_eq!(decode_base64(""), Some("".to_string()));
    }

    #[test]
    fn test_parse_ttml_time() {
        assert!((parse_ttml_time("01:23.45") - 83.45).abs() < 0.001);
        assert!((parse_ttml_time("10.5") - 10.5).abs() < 0.001);
        assert!((parse_ttml_time("01:02:03") - 3723.0).abs() < 0.001);
    }

    fn sample_req(target_lang: noktah_core::Lang) -> Request {
        Request {
            track_id: "track|artist".into(),
            request_id: 1,
            title: "Track".into(),
            artist: "Artist".into(),
            duration: 180,
            album: String::new(),
            want_romaji: true,
            want_translate: true,
            target_lang,
            ai: None,
            source: LyricSource::Auto,
            is_local: false,
            allow_remote_enrich: false,
            local_lines: None,
        }
    }

    #[test]
    fn test_legacy_cache_kompatibel_dan_menyimpan_multi_bahasa_ke_temp_dir() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "noktah_lyrics_cache_test_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let req_id = sample_req(noktah_core::Lang::Id);
        let key = cache_key(&req_id);
        let now_ms = chrono::Local::now().timestamp_millis();

        // Format cache lama v2.0.0 tanpa field romaji / translations
        let legacy_json = format!(
            r#"{{"lines":[[10.0,"사랑해"],[15.0,"안녕"]],"synced":true,"provider":"LRCLIB","at":{now_ms}}}"#
        );
        std::fs::write(dir.join(format!("{key}.json")), legacy_json).unwrap();

        let (mut loaded_id, raw0) = cache_load_raw_in(&dir, &req_id).unwrap();
        assert_eq!(loaded_id.lines.len(), 2);
        assert!(loaded_id.lines[0].romaji.is_none());
        assert!(loaded_id.lines[0].translation.is_none());

        assert!(apply_local_romaji(&mut loaded_id.lines));
        loaded_id.lines[0].translation = Some("Aku mencintaimu".into());
        loaded_id.lines[1].translation = Some("Halo".into());
        let saved_id = cached_from_result(Some(raw0), &loaded_id, noktah_core::Lang::Id);
        cache_save_in(&dir, &req_id, &saved_id);

        // Simpan terjemahan EN ke entri lagu yang sama tanpa menimpa ID
        let req_en = sample_req(noktah_core::Lang::En);
        let (mut loaded_en, raw_id) = cache_load_raw_in(&dir, &req_en).unwrap();
        assert_eq!(loaded_en.lines[0].romaji.as_deref(), Some("saranghae"));
        assert!(loaded_en.lines[0].translation.is_none());
        loaded_en.lines[0].translation = Some("I love you".into());
        let saved_both = cached_from_result(Some(raw_id), &loaded_en, noktah_core::Lang::En);
        cache_save_in(&dir, &req_en, &saved_both);

        let reloaded_id = cache_load_in(&dir, &req_id).unwrap();
        let reloaded_en = cache_load_in(&dir, &req_en).unwrap();
        assert_eq!(reloaded_id.lines[0].translation.as_deref(), Some("Aku mencintaimu"));
        assert_eq!(reloaded_en.lines[0].translation.as_deref(), Some("I love you"));
        assert_eq!(reloaded_id.lines[0].romaji.as_deref(), Some("saranghae"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_netease_romalrc_dan_tlyric_guard_bahasa() {
        let json = serde_json::json!({
            "lrc": { "lyric": "[00:10.00]愛してる" },
            "romalrc": { "lyric": "[00:10.05]aishiteru" },
            "tlyric": { "lyric": "[00:10.00]I love you when you smile with me" }
        });
        let en_res = parse_netease_lyric_json(&sample_req(noktah_core::Lang::En), &json).unwrap();
        assert_eq!(en_res.lines[0].romaji.as_deref(), Some("aishiteru"));
        assert_eq!(
            en_res.lines[0].translation.as_deref(),
            Some("I love you when you smile with me")
        );

        let id_res = parse_netease_lyric_json(&sample_req(noktah_core::Lang::Id), &json).unwrap();
        assert_eq!(id_res.lines[0].romaji.as_deref(), Some("aishiteru"));
        assert_eq!(id_res.lines[0].translation, None);

        let zh_json = serde_json::json!({
            "lrc": { "lyric": "[00:10.00]愛してる" },
            "tlyric": { "lyric": "[00:10.00]我爱你" }
        });
        let zh_en =
            parse_netease_lyric_json(&sample_req(noktah_core::Lang::En), &zh_json).unwrap();
        assert_eq!(zh_en.lines[0].translation, None);
    }

    #[test]
    fn test_parse_batch_ai_response_formats() {
        assert_eq!(
            parse_batch_ai_response(r#"["Halo", "Dunia"]"#, 2),
            Some(vec!["Halo".into(), "Dunia".into()])
        );
        assert_eq!(
            parse_batch_ai_response("```json\n[\"One\", \"Two\"]\n```", 2),
            Some(vec!["One".into(), "Two".into()])
        );
        assert_eq!(
            parse_batch_ai_response("1. Baris satu\n2. Baris dua", 2),
            Some(vec!["Baris satu".into(), "Baris dua".into()])
        );
        assert_eq!(parse_batch_ai_response(r#"["Hanya satu"]"#, 2), None);
    }

    #[test]
    fn test_worker_mengirim_not_found_saat_fetch_kosong_dan_membatalkan_request_usang() {
        let ctx = egui::Context::default();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = std::sync::Mutex::new(release_rx);

        let handle = spawn_with_fetcher(ctx, move |req, cancelled| {
            if req.track_id == "no-lyrics|" {
                return None;
            }
            if req.track_id == "slow-stale|" {
                let _ = started_tx.send(());
                let _ = release_rx.lock().unwrap().recv();
                if cancelled() {
                    return None;
                }
            }
            Some(LyricsResult {
                track_id: req.track_id.clone(),
                request_id: req.request_id,
                lines: vec![LrcLine::new(1.0, "Found lyric")],
                synced: true,
                provider: "Mock".into(),
            })
        });

        // 1. Track tanpa lirik harus mengirim hasil kosong (NotFound), bukan menggantung di Searching
        let mut r1 = sample_req(noktah_core::Lang::Id);
        r1.track_id = "no-lyrics|".into();
        r1.request_id = 1;
        r1.want_romaji = false;
        r1.want_translate = false;
        handle.set_latest_gen(1);
        handle.tx.send(r1).unwrap();

        let res1 = handle.rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(res1.track_id, "no-lyrics|");
        assert_eq!(res1.request_id, 1);
        assert!(res1.lines.is_empty());

        // 2. Request yang menjadi usang saat fetch berjalan tidak boleh mengirim NotFound usang
        let mut r2 = sample_req(noktah_core::Lang::Id);
        r2.track_id = "slow-stale|".into();
        r2.request_id = 2;
        r2.want_romaji = false;
        r2.want_translate = false;
        handle.set_latest_gen(2);
        handle.tx.send(r2).unwrap();
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let mut r3 = sample_req(noktah_core::Lang::Id);
        r3.track_id = "active-track|artist".into();
        r3.request_id = 3;
        r3.want_romaji = false;
        r3.want_translate = false;
        handle.set_latest_gen(3);
        handle.tx.send(r3).unwrap();
        release_tx.send(()).unwrap();

        let res3 = handle.rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(res3.track_id, "active-track|artist");
        assert_eq!(res3.request_id, 3);
        assert_eq!(res3.lines.len(), 1);
    }

    #[test]
    fn test_cache_load_membersihkan_romaji_kotor_dan_apply_local_menolak_kanji() {
        let dir = std::env::temp_dir().join(format!(
            "noktah-lyrics-sanitize-{}",
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let req = sample_req(noktah_core::Lang::Id);
        let key = cache_key(&req);
        let now_ms = chrono::Local::now().timestamp_millis();

        let poisoned_json = format!(
            r#"{{"lines":[[10.0,"頭をなでられ君が笑います"],[15.0,"사랑해"],[20.0,"きらきら"]],"synced":true,"provider":"LRCLIB","at":{now_ms},"romaji":["頭onaderare君ga笑imasu","saranghae",null]}}"#
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{key}.json")), poisoned_json).unwrap();

        let (mut loaded, _) = cache_load_raw_in(&dir, &req).unwrap();
        assert_eq!(loaded.lines[0].romaji, None);
        assert_eq!(loaded.lines[1].romaji.as_deref(), Some("saranghae"));
        assert_eq!(loaded.lines[2].romaji, None);

        assert!(apply_local_romaji(&mut loaded.lines));
        assert_eq!(loaded.lines[0].romaji, None);
        assert_eq!(loaded.lines[2].romaji.as_deref(), Some("kirakira"));

        loaded.lines[0].romaji = Some("偶然to夏no魔法".into());
        assert!(apply_local_romaji(&mut loaded.lines));
        assert_eq!(loaded.lines[0].romaji, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_parse_google_dt_rm_dan_split_sentinel() {
        let json = serde_json::json!([
            [[
                null,
                null,
                null,
                "Gūzen to natsu no mahō 90713 Atama o naderare kimi ga waraimasu"
            ]],
            "ja"
        ]);
        let raw = parse_google_dt_rm(&json).unwrap();
        let parts: Vec<&str> = raw.split("90713").collect();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            translit::normalize_romaji(parts[0]),
            "Guzen to natsu no maho"
        );
        assert_eq!(
            translit::normalize_romaji(parts[1]),
            "Atama o naderare kimi ga waraimasu"
        );
    }

    #[test]
    fn test_parse_batch_ai_response_edge_cases_dan_needs_ai_translate_parsial() {
        assert_eq!(
            parse_batch_ai_response("1. 1000 miles\n- Halo", 2),
            Some(vec!["1000 miles".into(), "Halo".into()])
        );
        assert_eq!(parse_batch_ai_response("[\n  \"a\",\n  \"b\"\n]", 4), None);

        let mut partial = vec![LrcLine::new(1.0, "一"), LrcLine::new(2.0, "二")];
        partial[0].translation = Some("Satu".into());
        assert!(needs_ai_translate(&partial));
        partial[1].translation = Some("Dua".into());
        assert!(!needs_ai_translate(&partial));
    }

    #[test]
    fn test_issue_51_provider_filter_cache_key_isolation_dan_privacy_guard() {
        // 1. Filter penyedia sesuai pilihan sumber
        assert_eq!(
            selected_provider_order(LyricSource::Auto),
            &["LRCLIB", "KuGou", "NetEase"]
        );
        assert_eq!(selected_provider_order(LyricSource::Lrclib), &["LRCLIB"]);
        assert_eq!(selected_provider_order(LyricSource::Kugou), &["KuGou"]);
        assert_eq!(selected_provider_order(LyricSource::Netease), &["NetEase"]);
        assert!(selected_provider_order(LyricSource::LocalLrc).is_empty());

        // 2. Isolasi kunci cache per sumber non-Auto
        let mut r_auto = sample_req(noktah_core::Lang::Id);
        r_auto.source = LyricSource::Auto;
        let mut r_lrclib = sample_req(noktah_core::Lang::Id);
        r_lrclib.source = LyricSource::Lrclib;
        let mut r_kugou = sample_req(noktah_core::Lang::Id);
        r_kugou.source = LyricSource::Kugou;
        let mut r_netease = sample_req(noktah_core::Lang::Id);
        r_netease.source = LyricSource::Netease;
        let mut r_local = sample_req(noktah_core::Lang::Id);
        r_local.source = LyricSource::LocalLrc;

        let keys = [
            cache_key(&r_auto),
            cache_key(&r_lrclib),
            cache_key(&r_kugou),
            cache_key(&r_netease),
            cache_key(&r_local),
        ];
        for i in 0..keys.len() {
            for j in (i + 1)..keys.len() {
                assert_ne!(keys[i], keys[j], "cache key collision between {i} and {j}");
            }
        }

        // 3. Penjaga privasi: blokir pengayaan online untuk .lrc lokal kecuali opt-in eksplisit
        let mut local_req = sample_req(noktah_core::Lang::Id);
        local_req.source = LyricSource::LocalLrc;
        local_req.is_local = true;
        local_req.allow_remote_enrich = false;
        assert!(!allows_remote_enrich(&local_req));
        assert!(fetch(&local_req, &|| false).is_none());

        local_req.allow_remote_enrich = true;
        local_req.local_lines = Some(vec![LrcLine::new(1.0, "Hello")]);
        assert!(allows_remote_enrich(&local_req));
        assert!(fetch(&local_req, &|| false).is_none());

        let mut source_only_local_req = sample_req(noktah_core::Lang::Id);
        source_only_local_req.source = LyricSource::LocalLrc;
        source_only_local_req.is_local = false;
        source_only_local_req.allow_remote_enrich = false;
        assert!(!allows_remote_enrich(&source_only_local_req));
        assert!(fetch(&source_only_local_req, &|| false).is_none());

        let mut remote_req = sample_req(noktah_core::Lang::Id);
        remote_req.is_local = false;
        remote_req.allow_remote_enrich = false;
        assert!(allows_remote_enrich(&remote_req));
    }
}
