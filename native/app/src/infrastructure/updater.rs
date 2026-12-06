//! Pemeriksa dan pemasang pembaruan aplikasi Noktah dari GitHub Releases API.
//!
//! Dijalankan secara asinkron di thread terpisah agar tidak memblokir antarmuka UI.
//! Mendukung pengunduhan paket rilis `.zip`, verifikasi hash SHA-256 terhadap
//! `BACA-DULU.txt`, serta penggantian biner dan restart otomatis.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

const MAX_RELEASE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, serde::Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

/// Informasi rilis yang dikembalikan GitHub Releases API.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub html_url: String,
    #[allow(dead_code)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

/// Perintah yang dikirim UI ke background thread updater.
#[derive(Clone, Debug)]
pub enum UpdaterCmd {
    Check,
    DownloadAndStage { version: String, zip_url: String },
}

/// Kegagalan terstruktur pada pemeriksa/pemasang pembaruan (netral bahasa).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    GitHubUnreachable(String),
    HttpStatus { status: u16 },
    InvalidReleaseJson(String),
    UntrustedDownloadUrl,
    AssetMissing(String),
    StagingDirFailed(String),
    DownloadFailed(String),
    ArchiveReadFailed(String),
    ArchiveTooLarge { max_mb: usize },
    ArchiveWriteFailed(String),
    ExtractFailed { code: Option<i32> },
    ExtractSpawnFailed(String),
    InvalidBinary { file: String },
    BinaryReadFailed { file: String, detail: String },
    Sha256Mismatch { file: String },
    InstallError(String),
    HookUpdateFailed(String),
}

impl UpdateError {
    /// Ringkasan teknis netral untuk pencatatan log internal.
    pub(crate) fn log_detail(&self) -> String {
        match self {
            Self::GitHubUnreachable(e) => format!("GitHub unreachable: {e}"),
            Self::HttpStatus { status } => format!("HTTP status {status}"),
            Self::InvalidReleaseJson(e) => format!("Invalid release JSON: {e}"),
            Self::UntrustedDownloadUrl => "Untrusted download URL".into(),
            Self::AssetMissing(file) => format!("Missing release asset: {file}"),
            Self::StagingDirFailed(e) => format!("Staging dir failed: {e}"),
            Self::DownloadFailed(e) => format!("Download failed: {e}"),
            Self::ArchiveReadFailed(e) => format!("Archive read failed: {e}"),
            Self::ArchiveTooLarge { max_mb } => format!("Archive exceeds {max_mb} MB limit"),
            Self::ArchiveWriteFailed(e) => format!("Archive write failed: {e}"),
            Self::ExtractFailed { code } => format!("Extract exited with {code:?}"),
            Self::ExtractSpawnFailed(e) => format!("Extract launch failed: {e}"),
            Self::InvalidBinary { file } => format!("Invalid extracted binary: {file}"),
            Self::BinaryReadFailed { file, detail } => {
                format!("Failed reading {file} for verification: {detail}")
            }
            Self::Sha256Mismatch { file } => format!("SHA-256 mismatch for {file}"),
            Self::InstallError(e) => format!("Install error: {e}"),
            Self::HookUpdateFailed(e) => format!("Hook update error: {e}"),
        }
    }
}

/// Status pengecekan dan pemasangan pembaruan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    LatestVersion(String),
    UpdateAvailable {
        version: String,
        name: String,
        body: String,
        url: String,
        zip_url: Option<String>,
    },
    Downloading {
        version: String,
    },
    ReadyToRestart {
        version: String,
        staged_exe: PathBuf,
        staged_hook: Option<PathBuf>,
        sha256_verified: bool,
    },
    Error(UpdateError),
}

/// Handle komunikasi antara thread UI egui dan thread background updater.
pub struct UpdaterHandle {
    pub rx: Receiver<UpdateStatus>,
    pub tx: Sender<UpdaterCmd>,
}

impl UpdaterHandle {
    #[cfg(test)]
    pub fn dummy() -> Self {
        let (_, rx) = channel();
        let (tx, _) = channel();
        Self { rx, tx }
    }
}

/// Memulai background thread untuk memeriksa dan mengunduh pembaruan saat diminta.
pub fn spawn(ctx: egui::Context) -> UpdaterHandle {
    let (tx_out, rx_out) = channel();
    let (tx_in, rx_in) = channel::<UpdaterCmd>();

    let _ = std::thread::Builder::new()
        .name("noktah-updater".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            while let Ok(cmd) = rx_in.recv() {
                match cmd {
                    UpdaterCmd::Check => {
                        let _ = tx_out.send(UpdateStatus::Checking);
                        ctx.request_repaint();

                        let res = check_github();
                        let _ = tx_out.send(res);
                        ctx.request_repaint();
                    }
                    UpdaterCmd::DownloadAndStage { version, zip_url } => {
                        let _ = tx_out.send(UpdateStatus::Downloading {
                            version: version.clone(),
                        });
                        ctx.request_repaint();

                        let res = download_and_stage(&version, &zip_url);
                        let _ = tx_out.send(res);
                        ctx.request_repaint();
                    }
                }
            }
        });

    UpdaterHandle {
        rx: rx_out,
        tx: tx_in,
    }
}

/// Memanggil GitHub API untuk memeriksa rilis terbaru.
pub fn check_github() -> UpdateStatus {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .user_agent("Noktah-App")
        .build()
        .into();

    let resp = match agent
        .get("https://api.github.com/repos/AffanShz/noktah/releases/latest")
        .header("Accept", "application/vnd.github.v3+json")
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(status)) => {
            let err = UpdateError::HttpStatus { status };
            crate::infrastructure::logger::warn("updater", &err.log_detail());
            return UpdateStatus::Error(err);
        }
        Err(e) => {
            let err = UpdateError::GitHubUnreachable(e.to_string());
            crate::infrastructure::logger::warn("updater", &err.log_detail());
            return UpdateStatus::Error(err);
        }
    };

    let release: ReleaseInfo = match resp.into_body().read_json() {
        Ok(rel) => rel,
        Err(e) => {
            let err = UpdateError::InvalidReleaseJson(e.to_string());
            crate::infrastructure::logger::warn("updater", &err.log_detail());
            return UpdateStatus::Error(err);
        }
    };

    let current = env!("CARGO_PKG_VERSION");
    let remote_ver = release.tag_name.trim_start_matches('v').trim();

    if is_newer_version(remote_ver, current) {
        let tag = release.tag_name;
        crate::infrastructure::logger::info("updater", &format!("Update available: {tag}"));
        let name = release.name.unwrap_or_else(|| format!("Rilis {tag}"));
        let zip_url = release
            .assets
            .iter()
            .find(|a| a.name.ends_with("-win64.zip"))
            .or_else(|| release.assets.iter().find(|a| a.name.ends_with(".zip")))
            .map(|a| a.browser_download_url.clone());
        UpdateStatus::UpdateAvailable {
            version: tag,
            name,
            body: release.body.unwrap_or_default(),
            url: release.html_url,
            zip_url,
        }
    } else {
        UpdateStatus::LatestVersion(format!("v{current}"))
    }
}

/// Mengekstrak hash SHA-256 `(noktah-native.exe, noktah-hook.exe)` dari berkas `BACA-DULU.txt`.
pub fn parse_baca_dulu_hashes(text: &str) -> (Option<String>, Option<String>) {
    let mut exe_hash: Option<String> = None;
    let mut hook_hash: Option<String> = None;
    let mut ordered: Vec<String> = Vec::new();
    let mut current_target: Option<&'static str> = None;

    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("noktah-native.exe") {
            current_target = Some("exe");
        } else if low.contains("noktah-hook.exe") {
            current_target = Some("hook");
        }
        if !low.contains("sha256") {
            continue;
        }
        for tok in line.split(|c: char| c.is_whitespace() || c == ':') {
            if tok.len() == 64 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
                let h = tok.to_ascii_lowercase();
                ordered.push(h.clone());
                match current_target {
                    Some("exe") if exe_hash.is_none() => exe_hash = Some(h),
                    Some("hook") if hook_hash.is_none() => hook_hash = Some(h),
                    _ => {}
                }
                break;
            }
        }
    }
    if exe_hash.is_none() && hook_hash.is_none() {
        (ordered.first().cloned(), ordered.get(1).cloned())
    } else {
        (exe_hash.or_else(|| ordered.first().cloned()), hook_hash.or_else(|| ordered.get(1).cloned()))
    }
}

pub(crate) fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), UpdateError> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let bytes = std::fs::read(path).map_err(|e| UpdateError::BinaryReadFailed {
        file: file_name.clone(),
        detail: e.to_string(),
    })?;
    let actual = crate::infrastructure::quota::sha256::hex(
        &crate::infrastructure::quota::sha256::digest(&bytes),
    );
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        Err(UpdateError::Sha256Mismatch { file: file_name })
    }
}

/// Memeriksa berkas hasil ekstraksi di `extracted_dir`, memverifikasi SHA-256
/// terhadap `BACA-DULU.txt` bila tersedia, dan menentukan status `ReadyToRestart`.
pub(crate) fn stage_extracted_files(
    version: &str,
    stage_dir: &Path,
    extracted_dir: &Path,
) -> UpdateStatus {
    let staged_exe = extracted_dir.join("noktah-native.exe");
    if !staged_exe.is_file() {
        let _ = std::fs::remove_dir_all(stage_dir);
        return UpdateStatus::Error(UpdateError::AssetMissing("noktah-native.exe".into()));
    }
    let exe_len = std::fs::metadata(&staged_exe).map(|m| m.len()).unwrap_or(0);
    if exe_len <= 1_000_000 {
        let _ = std::fs::remove_dir_all(stage_dir);
        return UpdateStatus::Error(UpdateError::InvalidBinary {
            file: "noktah-native.exe".into(),
        });
    }

    let hook_candidate = extracted_dir.join("noktah-hook.exe");
    let staged_hook = if hook_candidate.is_file() {
        Some(hook_candidate)
    } else {
        None
    };

    let mut sha256_verified = false;
    let baca_path = extracted_dir.join("BACA-DULU.txt");
    if baca_path.is_file() {
        if let Ok(baca) = std::fs::read_to_string(&baca_path) {
            let (expected_exe, expected_hook) = parse_baca_dulu_hashes(&baca);
            if let Some(exp) = expected_exe.as_deref() {
                if let Err(err) = verify_file_sha256(&staged_exe, exp) {
                    let _ = std::fs::remove_dir_all(stage_dir);
                    crate::infrastructure::logger::error("updater", &err.log_detail());
                    return UpdateStatus::Error(err);
                }
            }
            if let (Some(hook), Some(exp)) = (staged_hook.as_ref(), expected_hook.as_deref()) {
                if let Err(err) = verify_file_sha256(hook, exp) {
                    let _ = std::fs::remove_dir_all(stage_dir);
                    crate::infrastructure::logger::error("updater", &err.log_detail());
                    return UpdateStatus::Error(err);
                }
            }
            let exe_verified = expected_exe.is_some();
            let hook_verified = staged_hook.is_none() || expected_hook.is_some();
            sha256_verified = exe_verified && hook_verified;
        }
    }

    crate::infrastructure::logger::info(
        "updater",
        &format!("Staged update {version} (sha256_verified={sha256_verified})"),
    );
    UpdateStatus::ReadyToRestart {
        version: version.to_string(),
        staged_exe,
        staged_hook,
        sha256_verified,
    }
}

fn sanitize_stage_version(version: &str) -> Option<String> {
    let trimmed = version.trim();
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return None;
    }
    let safe_ver: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect();
    if safe_ver.is_empty() || safe_ver == "." || safe_ver == ".." || safe_ver.contains("..") {
        None
    } else {
        Some(safe_ver)
    }
}

fn is_valid_release_zip_url(zip_url: &str) -> bool {
    const ALLOWED_PREFIX: &str = "https://github.com/AffanShz/noktah/releases/download/";
    zip_url.starts_with(ALLOWED_PREFIX)
        && !zip_url.contains("..")
        && !zip_url.contains('\\')
        && !zip_url.contains('?')
        && !zip_url.contains('#')
        && !zip_url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn system_bin_path(rel: &str, fallback: &str) -> PathBuf {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root).join(rel);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(fallback)
}

/// Mengunduh arsip rilis, mengekstrak, dan memverifikasi SHA-256 di folder staging.
pub fn download_and_stage(version: &str, zip_url: &str) -> UpdateStatus {
    if !is_valid_release_zip_url(zip_url) {
        return UpdateStatus::Error(UpdateError::UntrustedDownloadUrl);
    }

    let safe_ver = sanitize_stage_version(version).unwrap_or_else(|| "latest".to_string());
    let updates_dir = crate::infrastructure::store::data_dir().join("updates");
    let stage_dir = updates_dir.join(&safe_ver);
    if stage_dir.parent() != Some(updates_dir.as_path()) {
        return UpdateStatus::Error(UpdateError::UntrustedDownloadUrl);
    }
    let extracted_dir = stage_dir.join("extracted");
    let _ = std::fs::remove_dir_all(&stage_dir);
    if let Err(e) = std::fs::create_dir_all(&extracted_dir) {
        return UpdateStatus::Error(UpdateError::StagingDirFailed(e.to_string()));
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("Noktah-App")
        .build()
        .into();

    let resp = match agent.get(zip_url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(status)) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            let err = UpdateError::HttpStatus { status };
            crate::infrastructure::logger::warn("updater", &err.log_detail());
            return UpdateStatus::Error(err);
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            let err = UpdateError::DownloadFailed(e.to_string());
            crate::infrastructure::logger::warn("updater", &err.log_detail());
            return UpdateStatus::Error(err);
        }
    };

    let zip_path = stage_dir.join("update.zip");
    {
        let mut reader = resp.into_body().into_reader().take((MAX_RELEASE_BYTES + 1) as u64);
        let mut out = match std::fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&stage_dir);
                return UpdateStatus::Error(UpdateError::ArchiveWriteFailed(e.to_string()));
            }
        };
        let mut buf = [0u8; 64 * 1024];
        let mut total = 0usize;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    total += n;
                    if total > MAX_RELEASE_BYTES {
                        drop(out);
                        let _ = std::fs::remove_dir_all(&stage_dir);
                        return UpdateStatus::Error(UpdateError::ArchiveTooLarge {
                            max_mb: MAX_RELEASE_BYTES / (1024 * 1024),
                        });
                    }
                    if let Err(e) = std::io::Write::write_all(&mut out, &buf[..n]) {
                        drop(out);
                        let _ = std::fs::remove_dir_all(&stage_dir);
                        return UpdateStatus::Error(UpdateError::ArchiveWriteFailed(e.to_string()));
                    }
                }
                Err(e) => {
                    drop(out);
                    let _ = std::fs::remove_dir_all(&stage_dir);
                    return UpdateStatus::Error(UpdateError::ArchiveReadFailed(e.to_string()));
                }
            }
        }
    }

    let tar_bin = system_bin_path(r"System32\tar.exe", "tar");
    let mut cmd = std::process::Command::new(tar_bin);
    cmd.arg("-xf")
        .arg(&zip_path)
        .arg("-C")
        .arg(&extracted_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.status() {
        Ok(st) if st.success() => {}
        Ok(st) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return UpdateStatus::Error(UpdateError::ExtractFailed { code: st.code() });
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return UpdateStatus::Error(UpdateError::ExtractSpawnFailed(e.to_string()));
        }
    }

    stage_extracted_files(version, &stage_dir, &extracted_dir)
}

fn ps_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

/// Status hasil pelepasan restart pembaruan terhadap gerbang atomik timeout UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedRestartOutcome {
    Started,
    Cancelled,
}

fn spawn_apply_script(script_path: &Path) -> Result<(), UpdateError> {
    let ps_bin = system_bin_path(
        r"System32\WindowsPowerShell\v1.0\powershell.exe",
        "powershell.exe",
    );
    let mut cmd = std::process::Command::new(ps_bin);
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(script_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| UpdateError::InstallError(e.to_string()))?;
    Ok(())
}

pub(crate) fn apply_staged_with_hooks<B, F, S>(
    staged_exe: &Path,
    staged_hook: Option<&Path>,
    updates_dir: &Path,
    gate: &crate::infrastructure::bg_io::ShutdownGate,
    before_commit: B,
    flush_log: F,
    spawn_ps: S,
) -> Result<StagedRestartOutcome, UpdateError>
where
    B: FnOnce(),
    F: FnOnce() -> bool,
    S: FnOnce(&Path) -> Result<(), UpdateError>,
{
    if gate.is_cancelled() {
        return Ok(StagedRestartOutcome::Cancelled);
    }
    if !staged_exe.is_file() {
        return Err(UpdateError::AssetMissing("noktah-native.exe".into()));
    }
    if let Some(hook_src) = staged_hook {
        if !hook_src.is_file() {
            return Err(UpdateError::HookUpdateFailed("noktah-hook.exe".into()));
        }
    }
    let current_exe =
        std::env::current_exe().map_err(|e| UpdateError::InstallError(e.to_string()))?;
    let pid = std::process::id();

    let hook_block = if let Some(hook_src) = staged_hook {
        let dir = current_exe
            .parent()
            .ok_or_else(|| UpdateError::HookUpdateFailed("missing target directory".into()))?;
        let hook_dst = dir.join("noktah-hook.exe");
        format!(
            "for ($i = 0; $i -lt 10; $i++) {{\n\
             \x20   try {{ Copy-Item -LiteralPath '{}' -Destination '{}' -Force; break }} catch {{ Start-Sleep -Milliseconds 300 }}\n\
             }}\n",
            ps_quote(hook_src),
            ps_quote(&hook_dst),
        )
    } else {
        String::new()
    };

    let script_content = format!(
        "\u{FEFF}$ErrorActionPreference = 'Stop'\n\
         Wait-Process -Id {pid} -Timeout 10 -ErrorAction SilentlyContinue\n\
         for ($i = 0; $i -lt 10; $i++) {{\n\
         \x20   try {{ Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force; break }} catch {{ if ($i -eq 9) {{ throw }}; Start-Sleep -Milliseconds 300 }}\n\
         }}\n\
         {hook_block}\
         Start-Process -FilePath '{dst}'\n",
        src = ps_quote(staged_exe),
        dst = ps_quote(&current_exe),
    );

    std::fs::create_dir_all(updates_dir).map_err(|e| UpdateError::InstallError(e.to_string()))?;
    let script_path = updates_dir.join("apply-update.ps1");
    std::fs::write(&script_path, script_content.as_bytes())
        .map_err(|e| UpdateError::InstallError(e.to_string()))?;

    crate::infrastructure::logger::info("updater", "Applying staged update and restarting");
    if !flush_log() {
        let _ = std::fs::remove_file(&script_path);
        return Err(UpdateError::InstallError(
            "Timed out flushing diagnostic log before restart".into(),
        ));
    }

    before_commit();

    if !gate.try_commit() {
        let _ = std::fs::remove_file(&script_path);
        return Ok(StagedRestartOutcome::Cancelled);
    }

    if let Err(e) = spawn_ps(&script_path) {
        let _ = std::fs::remove_file(&script_path);
        return Err(e);
    }
    Ok(StagedRestartOutcome::Started)
}

/// Menjalankan skrip pengganti biner dengan penguncian eksklusif terhadap timeout UI
/// dan memastikan entri log terakhir sudah ter-flush sebelum PowerShell diluncurkan.
pub fn apply_staged_and_restart_with_gate(
    staged_exe: &Path,
    staged_hook: Option<&Path>,
    gate: &crate::infrastructure::bg_io::ShutdownGate,
) -> Result<StagedRestartOutcome, UpdateError> {
    let updates_dir = crate::infrastructure::store::data_dir().join("updates");
    apply_staged_with_hooks(
        staged_exe,
        staged_hook,
        &updates_dir,
        gate,
        || {},
        || crate::infrastructure::logger::flush_pending(Duration::from_millis(1500)),
        spawn_apply_script,
    )
}

/// Menjalankan skrip pengganti biner setelah seluruh persiapan selesai.
#[allow(dead_code)]
pub fn apply_staged_and_restart(
    staged_exe: &Path,
    staged_hook: Option<&Path>,
) -> Result<(), UpdateError> {
    let gate = crate::infrastructure::bg_io::ShutdownGate::new();
    let _ = apply_staged_and_restart_with_gate(staged_exe, staged_hook, &gate)?;
    Ok(())
}

/// Bandingkan semver x.y.z dengan dukungan pre-release (`2.2.0-rc.1 < 2.2.0`).
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    fn split_ver(s: &str) -> (Vec<u32>, Option<&str>) {
        let s = s.trim().trim_start_matches('v');
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let parts = core
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect();
        (parts, pre)
    }
    let (r_parts, r_pre) = split_ver(remote);
    let (c_parts, c_pre) = split_ver(current);

    let max_len = r_parts.len().max(c_parts.len());
    for i in 0..max_len {
        let r = r_parts.get(i).copied().unwrap_or(0);
        let c = c_parts.get(i).copied().unwrap_or(0);
        if r > c {
            return true;
        } else if r < c {
            return false;
        }
    }
    if r_parts.len() != c_parts.len() {
        return r_parts.len() > c_parts.len();
    }
    match (r_pre, c_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(rp), Some(cp)) => rp > cp,
        (None, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_version_standard() {
        assert!(is_newer_version("1.2.0", "1.1.0"));
        assert!(is_newer_version("2.0.0", "1.9.9"));
        assert!(is_newer_version("1.1.1", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.0.9", "1.1.0"));
        assert!(!is_newer_version("0.9.5", "1.1.0"));
    }

    #[test]
    fn test_is_newer_version_extra_components() {
        assert!(is_newer_version("1.1.0.1", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0.1"));
        assert!(!is_newer_version("2.2.0-rc.1", "2.2.0"));
        assert!(is_newer_version("2.2.0", "2.2.0-rc.1"));
    }

    #[test]
    fn test_stage_version_dan_url_tolak_traversal() {
        assert!(sanitize_stage_version("..").is_none());
        assert!(sanitize_stage_version(".").is_none());
        assert!(sanitize_stage_version("v2.2.1/../../x").is_none());
        assert_eq!(sanitize_stage_version("v2.2.1").as_deref(), Some("v2.2.1"));

        assert!(!is_valid_release_zip_url(
            "https://github.com/AffanShz/noktah/releases/download/../../evil/a.zip"
        ));
        assert!(is_valid_release_zip_url(
            "https://github.com/AffanShz/noktah/releases/download/v2.2.1/noktah-v2.2.1-win64.zip"
        ));
    }

    #[test]
    fn test_parse_baca_dulu_hashes_dan_verifikasi() {
        let sample_ci = "\
File     : noktah-native.exe
SHA256   : ab607eb7ee09bbe570e571e9da3b8341f31c01574b187c5ee27b81f0a445571f
Pendamping: noktah-hook.exe
SHA256   : b5ac75adc9a167eb3df20ff574d514a28da97109e0c6c39fb017f74cf2c656b3
";
        let (exe_h, hook_h) = parse_baca_dulu_hashes(sample_ci);
        assert_eq!(
            exe_h.as_deref(),
            Some("ab607eb7ee09bbe570e571e9da3b8341f31c01574b187c5ee27b81f0a445571f")
        );
        assert_eq!(
            hook_h.as_deref(),
            Some("b5ac75adc9a167eb3df20ff574d514a28da97109e0c6c39fb017f74cf2c656b3")
        );

        // Uji verifikasi hash nyata pada berkas sementara
        let tmp = std::env::temp_dir().join(format!("noktah_sha_test_{}.bin", std::process::id()));
        std::fs::write(&tmp, b"hello noktah").unwrap();
        let expected = crate::infrastructure::quota::sha256::hex(
            &crate::infrastructure::quota::sha256::digest(b"hello noktah"),
        );
        assert!(verify_file_sha256(&tmp, &expected).is_ok());
        assert_eq!(
            verify_file_sha256(&tmp, &"0".repeat(64)),
            Err(UpdateError::Sha256Mismatch {
                file: format!("noktah_sha_test_{}.bin", std::process::id())
            })
        );
        let _ = std::fs::remove_file(&tmp);
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        crate::infrastructure::quota::sha256::hex(&crate::infrastructure::quota::sha256::digest(
            bytes,
        ))
    }

    fn temp_stage_dir(label: &str) -> (PathBuf, PathBuf) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stage_dir = std::env::temp_dir().join(format!(
            "noktah_updater_stage_{label}_{}_{nanos}",
            std::process::id()
        ));
        let extracted_dir = stage_dir.join("extracted");
        std::fs::create_dir_all(&extracted_dir).unwrap();
        (stage_dir, extracted_dir)
    }

    #[test]
    fn test_stage_extracted_files_sha256_verified_true_and_false_and_mismatch() {
        let exe_bytes = vec![0x5Au8; 1_000_001];
        let hook_bytes = b"hook-binary-payload".to_vec();
        let exe_hash = sha256_hex(&exe_bytes);
        let hook_hash = sha256_hex(&hook_bytes);

        // 1. Both exe and hook present & hashes match -> sha256_verified == true
        let (stage1, ext1) = temp_stage_dir("verified_both");
        std::fs::write(ext1.join("noktah-native.exe"), &exe_bytes).unwrap();
        std::fs::write(ext1.join("noktah-hook.exe"), &hook_bytes).unwrap();
        std::fs::write(
            ext1.join("BACA-DULU.txt"),
            format!("File : noktah-native.exe\nSHA256 : {exe_hash}\nPendamping: noktah-hook.exe\nSHA256 : {hook_hash}\n"),
        )
        .unwrap();
        let res1 = stage_extracted_files("v1.6.1", &stage1, &ext1);
        assert!(matches!(
            res1,
            UpdateStatus::ReadyToRestart {
                sha256_verified: true,
                staged_hook: Some(_),
                ..
            }
        ));
        let _ = std::fs::remove_dir_all(&stage1);

        // 2. BACA-DULU.txt missing -> ReadyToRestart { sha256_verified: false }
        let (stage2, ext2) = temp_stage_dir("missing_baca");
        std::fs::write(ext2.join("noktah-native.exe"), &exe_bytes).unwrap();
        let res2 = stage_extracted_files("v1.6.1", &stage2, &ext2);
        assert!(matches!(
            res2,
            UpdateStatus::ReadyToRestart {
                sha256_verified: false,
                staged_hook: None,
                ..
            }
        ));
        let _ = std::fs::remove_dir_all(&stage2);

        // 3. Hook binary present but BACA-DULU.txt has only exe hash -> sha256_verified == false
        let (stage3, ext3) = temp_stage_dir("missing_hook_hash");
        std::fs::write(ext3.join("noktah-native.exe"), &exe_bytes).unwrap();
        std::fs::write(ext3.join("noktah-hook.exe"), &hook_bytes).unwrap();
        std::fs::write(
            ext3.join("BACA-DULU.txt"),
            format!("File : noktah-native.exe\nSHA256 : {exe_hash}\n"),
        )
        .unwrap();
        let res3 = stage_extracted_files("v1.6.1", &stage3, &ext3);
        assert!(matches!(
            res3,
            UpdateStatus::ReadyToRestart {
                sha256_verified: false,
                staged_hook: Some(_),
                ..
            }
        ));
        let _ = std::fs::remove_dir_all(&stage3);

        // 4. Exe hash mismatch -> UpdateStatus::Error(Sha256Mismatch) and stage_dir cleaned up
        let (stage4, ext4) = temp_stage_dir("mismatch_exe");
        std::fs::write(ext4.join("noktah-native.exe"), &exe_bytes).unwrap();
        std::fs::write(
            ext4.join("BACA-DULU.txt"),
            format!("File : noktah-native.exe\nSHA256 : {}\n", "0".repeat(64)),
        )
        .unwrap();
        let res4 = stage_extracted_files("v1.6.1", &stage4, &ext4);
        assert_eq!(
            res4,
            UpdateStatus::Error(UpdateError::Sha256Mismatch {
                file: "noktah-native.exe".into()
            })
        );
        assert!(!stage4.exists(), "stage_dir must be removed on checksum mismatch");

        // 5. Hook hash mismatch -> UpdateStatus::Error(Sha256Mismatch) and stage_dir cleaned up
        let (stage5, ext5) = temp_stage_dir("mismatch_hook");
        std::fs::write(ext5.join("noktah-native.exe"), &exe_bytes).unwrap();
        std::fs::write(ext5.join("noktah-hook.exe"), &hook_bytes).unwrap();
        std::fs::write(
            ext5.join("BACA-DULU.txt"),
            format!(
                "File : noktah-native.exe\nSHA256 : {exe_hash}\nPendamping: noktah-hook.exe\nSHA256 : {}\n",
                "f".repeat(64)
            ),
        )
        .unwrap();
        let res5 = stage_extracted_files("v1.6.1", &stage5, &ext5);
        assert_eq!(
            res5,
            UpdateStatus::Error(UpdateError::Sha256Mismatch {
                file: "noktah-hook.exe".into()
            })
        );
        assert!(!stage5.exists(), "stage_dir must be removed on hook checksum mismatch");
    }

    #[test]
    fn test_staged_restart_gate_membatalkan_timeout_tengah_staging_dan_log_flush_timeout() {
        use crate::infrastructure::bg_io::ShutdownGate;
        use std::cell::Cell;
        use std::sync::{Arc, Barrier};

        let (stage_dir, ext_dir) = temp_stage_dir("gate_mid_stage");
        let staged_exe = ext_dir.join("noktah-native.exe");
        std::fs::write(&staged_exe, b"exe").unwrap();
        let updates_dir = stage_dir.join("updates");

        // 1. Worker melewati validasi & flush log lalu tertahan sebelum try_commit; UI membatalkan lebih dulu
        let gate1 = Arc::new(ShutdownGate::new());
        let gate1_ui = Arc::clone(&gate1);
        let b1_enter = Arc::new(Barrier::new(2));
        let b1_release = Arc::new(Barrier::new(2));
        let b1_enter_ui = Arc::clone(&b1_enter);
        let b1_release_ui = Arc::clone(&b1_release);
        let ui_handle = std::thread::spawn(move || {
            b1_enter_ui.wait();
            assert!(
                gate1_ui.try_cancel(),
                "timeout sebelum commit wajib berhasil membatalkan"
            );
            b1_release_ui.wait();
        });

        let spawned1 = Cell::new(false);
        let res1 = apply_staged_with_hooks(
            &staged_exe,
            None,
            &updates_dir,
            &gate1,
            || {
                b1_enter.wait();
                b1_release.wait();
            },
            || true,
            |_| {
                spawned1.set(true);
                Ok(())
            },
        )
        .unwrap();
        ui_handle.join().unwrap();
        assert_eq!(res1, StagedRestartOutcome::Cancelled);
        assert!(
            !spawned1.get(),
            "PowerShell updater tidak boleh diluncurkan sesudah timeout UI membatalkan gate"
        );
        assert!(
            !updates_dir.join("apply-update.ps1").exists(),
            "skrip sementara harus dibersihkan ketika dibatalkan"
        );

        // 2. Worker commit lebih dulu sebelum UI timeout -> try_cancel ditolak dan spawn berjalan sekali
        let gate2 = Arc::new(ShutdownGate::new());
        let spawned2 = Cell::new(0usize);
        let res2 = apply_staged_with_hooks(
            &staged_exe,
            None,
            &updates_dir,
            &gate2,
            || {},
            || true,
            |_| {
                spawned2.set(spawned2.get() + 1);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(res2, StagedRestartOutcome::Started);
        assert_eq!(spawned2.get(), 1);
        assert!(
            !gate2.try_cancel(),
            "gate yang sudah commit tidak boleh bisa dibatalkan oleh timeout UI"
        );

        // 3. Flush log gagal/timeout -> mengembalikan Error dan tidak meluncurkan updater
        let gate3 = Arc::new(ShutdownGate::new());
        let spawned3 = Cell::new(false);
        let res3 = apply_staged_with_hooks(
            &staged_exe,
            None,
            &updates_dir,
            &gate3,
            || {},
            || false,
            |_| {
                spawned3.set(true);
                Ok(())
            },
        );
        assert!(matches!(res3, Err(UpdateError::InstallError(_))));
        assert!(
            !spawned3.get(),
            "updater tidak boleh jalan bila flush log terakhir timeout"
        );

        let _ = std::fs::remove_dir_all(&stage_dir);
    }
}
