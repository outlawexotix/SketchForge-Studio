use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_OWNER: &str = "outlawexotix";
pub const GITHUB_REPO: &str = "SketchForge-Studio";
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/outlawexotix/SketchForge-Studio/releases/latest";
pub const RELEASES_PAGE_URL: &str =
    "https://github.com/outlawexotix/SketchForge-Studio/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: String,
    pub installer_download_url: Option<String>,
    pub installer_asset_name: Option<String>,
    pub installer_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        current_version: String,
        latest_tag: String,
        checked_at: String,
    },
    UpdateAvailable(UpdateInfo),
    Downloading {
        info: UpdateInfo,
        bytes_downloaded: u64,
        total_bytes: Option<u64>,
        status_text: String,
    },
    ReadyToInstall {
        info: UpdateInfo,
        installer_path: PathBuf,
    },
    Installing {
        installer_path: PathBuf,
        status_text: String,
    },
    Error(String),
}

impl UpdateStatus {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing { .. }
        )
    }
}

#[derive(Clone)]
pub struct UpdaterController {
    status: Arc<Mutex<UpdateStatus>>,
    pending_auto_install: Arc<AtomicBool>,
    pending_app_close: Arc<AtomicBool>,
    silent_background_check: Arc<AtomicBool>,
}

impl Default for UpdaterController {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterController {
    pub fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(UpdateStatus::Idle)),
            pending_auto_install: Arc::new(AtomicBool::new(false)),
            pending_app_close: Arc::new(AtomicBool::new(false)),
            silent_background_check: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn status(&self) -> UpdateStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(UpdateStatus::Idle)
    }

    pub fn take_pending_app_close(&self) -> bool {
        self.pending_app_close.swap(false, AtomicOrdering::SeqCst)
    }

    pub fn take_pending_auto_install(&self) -> bool {
        self.pending_auto_install
            .swap(false, AtomicOrdering::SeqCst)
    }

    pub fn is_silent_background_check(&self) -> bool {
        self.silent_background_check.load(AtomicOrdering::SeqCst)
    }

    pub fn clear_silent_background_check(&self) {
        self.silent_background_check
            .store(false, AtomicOrdering::SeqCst);
    }

    fn set_status(&self, new_status: UpdateStatus) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = new_status;
        }
    }

    /// Queries GitHub Releases API in a background thread and updates status.
    pub fn check_for_updates(&self, silent_background: bool) {
        if self.status().is_busy() {
            return;
        }
        self.silent_background_check
            .store(silent_background, AtomicOrdering::SeqCst);
        self.pending_auto_install
            .store(false, AtomicOrdering::SeqCst);
        self.set_status(UpdateStatus::Checking);

        let status_arc = Arc::clone(&self.status);
        thread::spawn(move || {
            let result = fetch_latest_release_info(LATEST_RELEASE_API_URL, APP_VERSION);
            let next = match result {
                Ok(info) => {
                    if is_newer_version(&info.current_version, &info.latest_version) {
                        UpdateStatus::UpdateAvailable(info)
                    } else {
                        UpdateStatus::UpToDate {
                            current_version: info.current_version,
                            latest_tag: info.tag_name,
                            checked_at: format_utc_timestamp_now(),
                        }
                    }
                }
                Err(err) => {
                    if silent_background {
                        UpdateStatus::Idle
                    } else {
                        UpdateStatus::Error(err)
                    }
                }
            };
            if let Ok(mut guard) = status_arc.lock() {
                *guard = next;
            }
        });
    }

    /// Downloads the installer asset to `%TEMP%` with live byte-progress tracking.
    /// When `auto_install` is true, sets `pending_auto_install` upon completion so the UI
    /// thread immediately launches the installer and exits cleanly.
    pub fn download_update(&self, info: UpdateInfo, auto_install: bool) {
        if self.status().is_busy() {
            return;
        }
        let Some(url) = info.installer_download_url.clone() else {
            self.set_status(UpdateStatus::Error(
                "This release does not include a Windows installer (.exe) asset.".to_string(),
            ));
            return;
        };

        let asset_name = info
            .installer_asset_name
            .clone()
            .unwrap_or_else(|| format!("SketchForgeStudio-{}-Setup.exe", info.latest_version));
        let dest_path = update_download_path(&info.tag_name, &asset_name);
        let total_bytes = info.installer_size_bytes;

        self.pending_auto_install
            .store(false, AtomicOrdering::SeqCst);
        self.set_status(UpdateStatus::Downloading {
            info: info.clone(),
            bytes_downloaded: 0,
            total_bytes,
            status_text: format!("Connecting to GitHub to download {asset_name}..."),
        });

        let status_arc = Arc::clone(&self.status);
        let auto_install_flag = Arc::clone(&self.pending_auto_install);
        thread::spawn(move || {
            match download_installer_to_path(&url, &dest_path, total_bytes, |downloaded| {
                if let Ok(mut guard) = status_arc.lock() {
                    let text = match total_bytes {
                        Some(total) if total > 0 => {
                            let pct = ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0);
                            format!(
                                "Downloading {asset_name}: {:.1} / {:.1} MB ({:.0}%)",
                                downloaded as f64 / (1024.0 * 1024.0),
                                total as f64 / (1024.0 * 1024.0),
                                pct
                            )
                        }
                        _ => format!(
                            "Downloading {asset_name}: {:.1} MB",
                            downloaded as f64 / (1024.0 * 1024.0)
                        ),
                    };
                    *guard = UpdateStatus::Downloading {
                        info: info.clone(),
                        bytes_downloaded: downloaded,
                        total_bytes,
                        status_text: text,
                    };
                }
            }) {
                Ok(final_path) => {
                    if let Ok(mut guard) = status_arc.lock() {
                        *guard = UpdateStatus::ReadyToInstall {
                            info: info.clone(),
                            installer_path: final_path,
                        };
                    }
                    if auto_install {
                        auto_install_flag.store(true, AtomicOrdering::SeqCst);
                    }
                }
                Err(err) => {
                    if let Ok(mut guard) = status_arc.lock() {
                        *guard = UpdateStatus::Error(err);
                    }
                }
            }
        });
    }

    /// Launches the downloaded installer and flags the running app to close cleanly so the
    /// installer can overwrite `SketchForgeStudio.exe` and relaunch the updated version.
    pub fn install_downloaded_update(
        &self,
        installer_path: &Path,
        silent_auto_relaunch: bool,
    ) -> Result<(), String> {
        let target_dir = detect_install_dir();
        launch_installer(installer_path, &target_dir, silent_auto_relaunch)?;
        self.set_status(UpdateStatus::Installing {
            installer_path: installer_path.to_path_buf(),
            status_text: if silent_auto_relaunch {
                format!(
                    "Installing update to {} and relaunching...",
                    target_dir.display()
                )
            } else {
                "Launched SketchForge Studio Setup wizard...".to_string()
            },
        });
        self.pending_app_close.store(true, AtomicOrdering::SeqCst);
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Normalizes a version string like `v1.2.3` into `1.2.3`.
pub fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .trim()
        .to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn parse_semver(raw: &str) -> Option<ParsedVersion> {
    let clean = normalize_version(raw);
    if clean.is_empty() {
        return None;
    }
    let without_build = clean.split('+').next().unwrap_or(&clean);
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    let patch = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        pre,
    })
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ap), Some(bp)) => {
                let ord = match (ap.parse::<u64>(), bp.parse::<u64>()) {
                    (Ok(an), Ok(bn)) => an.cmp(&bn),
                    _ => ap.cmp(bp),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Returns `true` if `latest` is strictly newer than `current` using SemVer rules.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver(current), parse_semver(latest)) else {
        return false;
    };
    match (lat.major, lat.minor, lat.patch).cmp(&(cur.major, cur.minor, cur.patch)) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => match (&cur.pre, &lat.pre) {
            (Some(_), None) => true,
            (None, Some(_)) | (None, None) => false,
            (Some(cp), Some(lp)) => compare_prerelease(lp, cp) == Ordering::Greater,
        },
    }
}

/// Parses a GitHub `/releases/latest` JSON response into an `UpdateInfo`.
pub fn parse_github_release_json(json_str: &str, current_version: &str) -> Result<UpdateInfo, String> {
    let payload: GitHubReleasePayload =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let latest_version = normalize_version(&payload.tag_name);
    if parse_semver(&latest_version).is_none() {
        return Err(format!(
            "Latest release tag '{}' is not a valid semantic version.",
            payload.tag_name
        ));
    }

    // Prefer a Windows Setup/Installer .exe asset, falling back to any .exe asset.
    let chosen_asset = payload
        .assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".exe") && (lower.contains("setup") || lower.contains("installer"))
        })
        .or_else(|| {
            payload
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    Ok(UpdateInfo {
        current_version: normalize_version(current_version),
        latest_version,
        tag_name: payload.tag_name.clone(),
        release_name: payload
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| payload.tag_name.clone()),
        release_notes: payload.body.unwrap_or_default(),
        release_url: payload
            .html_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| RELEASES_PAGE_URL.to_string()),
        published_at: payload.published_at.unwrap_or_default(),
        installer_download_url: chosen_asset.map(|a| a.browser_download_url.clone()),
        installer_asset_name: chosen_asset.map(|a| a.name.clone()),
        installer_size_bytes: chosen_asset.and_then(|a| (a.size > 0).then_some(a.size)),
    })
}

pub fn fetch_latest_release_info(api_url: &str, current_version: &str) -> Result<UpdateInfo, String> {
    let body = http_get_text(api_url)?;
    parse_github_release_json(&body, current_version)
}

fn sanitize_filename_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn update_download_path(tag: &str, asset_name: &str) -> PathBuf {
    let safe_tag = sanitize_filename_component(tag);
    let safe_asset = sanitize_filename_component(asset_name);
    let filename = if safe_asset.to_ascii_lowercase().ends_with(".exe") {
        format!("SketchForgeUpdate-{safe_tag}-{safe_asset}")
    } else {
        format!("SketchForgeUpdate-{safe_tag}.exe")
    };
    std::env::temp_dir().join(filename)
}

pub fn default_install_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app)
            .join("Programs")
            .join("SketchForge Studio")
    } else {
        PathBuf::from(r"C:\SketchForge Studio")
    }
}

/// Detects the active installation folder if running from an installed copy, otherwise
/// returns the standard `%LOCALAPPDATA%\Programs\SketchForge Studio` install folder.
pub fn detect_install_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let exe_name = exe
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if exe_name.eq_ignore_ascii_case("SketchForgeStudio.exe")
                || dir.join("Uninstall.exe").exists()
            {
                return dir.to_path_buf();
            }
        }
    }
    default_install_dir()
}

fn build_curl_command() -> Command {
    let mut cmd = Command::new("curl.exe");
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
        // Keep full TLS certificate & hostname verification while tolerating unreachable CRL/OCSP servers on Windows Schannel.
        cmd.arg("--ssl-revoke-best-effort");
    }
    if let Ok(ca) = std::env::var("SSL_CERT_FILE") {
        if !ca.trim().is_empty() && Path::new(&ca).exists() {
            cmd.args(["--cacert", &ca]);
        }
    }
    cmd
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn http_get_text(url: &str) -> Result<String, String> {
    let user_agent = format!("SketchForge-Studio/{APP_VERSION}");

    // Primary transport: built-in Windows curl.exe (uses native Schannel / SSL_CERT_FILE)
    let mut curl = build_curl_command();
    curl.args([
        "-fsSL",
        "--connect-timeout",
        "15",
        "--max-time",
        "30",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        &format!("User-Agent: {user_agent}"),
        url,
    ]);
    match curl.output() {
        Ok(out) if out.status.success() => {
            return String::from_utf8(out.stdout)
                .map_err(|e| format!("Invalid UTF-8 in update response: {e}"));
        }
        Ok(out) => {
            let curl_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // Fallback to PowerShell Invoke-RestMethod in case curl failed due to system proxy/auth
            if let Ok(ps_body) = http_get_text_powershell(url, &user_agent) {
                return Ok(ps_body);
            }
            return Err(if curl_err.is_empty() {
                "Failed to contact GitHub Releases API.".to_string()
            } else {
                format!("Failed to check for updates: {curl_err}")
            });
        }
        Err(_) => http_get_text_powershell(url, &user_agent),
    }
}

fn http_get_text_powershell(url: &str, user_agent: &str) -> Result<String, String> {
    let script = format!(
        "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         $r = Invoke-WebRequest -UseBasicParsing -Uri '{}' -Headers @{{ 'Accept'='application/vnd.github+json'; 'User-Agent'='{}' }} -TimeoutSec 25; \
         [Console]::Out.Write($r.Content)",
        ps_escape(url),
        ps_escape(user_agent)
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Could not invoke network client: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Network request to GitHub Releases failed.".to_string()
        } else {
            format!("Update check failed: {stderr}")
        });
    }
    String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8 from PowerShell: {e}"))
}

fn validate_windows_pe(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("Downloaded file missing: {e}"))?;
    if meta.len() < 1024 {
        return Err("Downloaded installer is unexpectedly small or empty.".to_string());
    }
    let mut file = fs::File::open(path).map_err(|e| format!("Cannot read downloaded file: {e}"))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|e| format!("Cannot read installer header: {e}"))?;
    if &magic != b"MZ" {
        return Err("Downloaded file is not a valid Windows executable (.exe).".to_string());
    }
    Ok(())
}

fn download_installer_to_path<F>(
    url: &str,
    dest_path: &Path,
    expected_bytes: Option<u64>,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64),
{
    let part_path = dest_path.with_extension("exe.part");
    let _ = fs::remove_file(&part_path);
    let user_agent = format!("SketchForge-Studio/{APP_VERSION}");

    let mut curl = build_curl_command();
    curl.args([
        "-fsSL",
        "--connect-timeout",
        "20",
        "--max-time",
        "600",
        "-H",
        &format!("User-Agent: {user_agent}"),
        "-o",
    ])
    .arg(&part_path)
    .arg(url)
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    let curl_result = match curl.spawn() {
        Ok(mut child) => {
            loop {
                if let Ok(meta) = fs::metadata(&part_path) {
                    on_progress(meta.len());
                }
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let mut stderr_str = String::new();
                        if let Some(mut err_pipe) = child.stderr.take() {
                            let _ = err_pipe.read_to_string(&mut stderr_str);
                        }
                        if status.success() {
                            break Ok(());
                        } else {
                            break Err(format!("Download failed: {}", stderr_str.trim()));
                        }
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(120)),
                    Err(e) => break Err(format!("Download wait failed: {e}")),
                }
            }
        }
        Err(_) => download_file_powershell(url, &part_path, &user_agent, &mut on_progress),
    };

    if let Err(err) = curl_result {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }

    if let Some(expected) = expected_bytes {
        on_progress(expected);
    } else if let Ok(meta) = fs::metadata(&part_path) {
        on_progress(meta.len());
    }

    if let Err(err) = validate_windows_pe(&part_path) {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }

    let _ = fs::remove_file(dest_path);
    fs::rename(&part_path, dest_path)
        .map_err(|e| format!("Could not finalize downloaded installer: {e}"))?;
    Ok(dest_path.to_path_buf())
}

fn download_file_powershell<F>(
    url: &str,
    part_path: &Path,
    user_agent: &str,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(u64),
{
    let script = format!(
        "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -UseBasicParsing -Uri '{}' -Headers @{{ 'User-Agent'='{}' }} -OutFile '{}' -TimeoutSec 600",
        ps_escape(url),
        ps_escape(user_agent),
        ps_escape(&part_path.to_string_lossy())
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start PowerShell download: {e}"))?;
    loop {
        if let Ok(meta) = fs::metadata(part_path) {
            on_progress(meta.len());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let mut stderr_str = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    let _ = pipe.read_to_string(&mut stderr_str);
                }
                return Err(format!("PowerShell download failed: {}", stderr_str.trim()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(format!("Download wait failed: {e}")),
        }
    }
}

/// Spawns the downloaded `SketchForgeStudio-*-Setup.exe` installer.
pub fn launch_installer(
    installer_path: &Path,
    install_dir: &Path,
    silent_auto_relaunch: bool,
) -> Result<(), String> {
    if !installer_path.exists() {
        return Err(format!(
            "Installer not found at {}",
            installer_path.display()
        ));
    }
    let pid = std::process::id().to_string();
    let mut cmd = Command::new(installer_path);
    if silent_auto_relaunch {
        cmd.arg("--silent")
            .arg("--dir")
            .arg(install_dir)
            .arg("--wait-pid")
            .arg(&pid)
            .arg("--relaunch");
    } else {
        cmd.arg("--wait-pid").arg(&pid);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch update installer: {e}"))?;
    Ok(())
}

/// Opens a validated `https://` or `http://` URL in the user's default web browser.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Refusing to open non-HTTP URL.".to_string());
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/C", "start", "", url]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
    }
    Ok(())
}

fn format_utc_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_patch_minor_major_and_prerelease() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.0", "1.1.0"));
        assert!(is_newer_version("1.2.0", "1.10.0"));
        assert!(is_newer_version("1.9.9", "2.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
        assert!(is_newer_version("1.1.0-beta.1", "1.1.0"));
        assert!(is_newer_version("1.1.0-beta.1", "1.1.0-beta.2"));
        assert!(!is_newer_version("1.1.0", "1.1.0-rc.1"));
        assert!(!is_newer_version("1.0.0", "not-a-version"));
    }

    #[test]
    fn parse_github_release_prefers_setup_installer_exe() {
        let sample = r####"{
            "tag_name": "v1.2.0",
            "name": "SketchForge Studio v1.2.0",
            "body": "### What's New\n- Auto-updater\n- Brush improvements",
            "html_url": "https://github.com/outlawexotix/SketchForge-Studio/releases/tag/v1.2.0",
            "published_at": "2026-12-03T10:00:00Z",
            "assets": [
                {
                    "name": "sketchforge_native.exe",
                    "browser_download_url": "https://example.com/sketchforge_native.exe",
                    "size": 8000000
                },
                {
                    "name": "SketchForgeStudio-1.2.0-Setup.exe",
                    "browser_download_url": "https://example.com/SketchForgeStudio-1.2.0-Setup.exe",
                    "size": 14500000
                }
            ]
        }"####;

        let info = parse_github_release_json(sample, "1.0.0").expect("should parse release JSON");
        assert_eq!(info.current_version, "1.0.0");
        assert_eq!(info.latest_version, "1.2.0");
        assert_eq!(info.tag_name, "v1.2.0");
        assert!(is_newer_version(&info.current_version, &info.latest_version));
        assert_eq!(
            info.installer_asset_name.as_deref(),
            Some("SketchForgeStudio-1.2.0-Setup.exe")
        );
        assert_eq!(
            info.installer_download_url.as_deref(),
            Some("https://example.com/SketchForgeStudio-1.2.0-Setup.exe")
        );
        assert_eq!(info.installer_size_bytes, Some(14_500_000));
    }

    #[test]
    fn update_download_path_sanitizes_and_keeps_exe_extension() {
        let p = update_download_path("v1.2.0/beta", "SketchForgeStudio-1.2.0-Setup.exe");
        let name = p.file_name().unwrap().to_string_lossy();
        assert!(name.ends_with(".exe"));
        assert!(!name.contains('/'));
    }
}
