//! Asynchronous GitHub Releases update checker and in-app self-updater for Player Land.
//! - Checks `https://api.github.com/repos/zhangyuzhangyu233/Player-Land/releases/latest`
//! - Downloads Windows `.zip` / `.exe` release assets directly in-app with live progress
//! - Stages, verifies, swaps files via a detached post-exit helper, and restarts automatically.

use crate::eq_store::{JVal, parse_json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const AUTHOR_GITHUB_URL: &str = "https://github.com/zhangyuzhangyu233";
pub const REPO_URL: &str = "https://github.com/zhangyuzhangyu233/Player-Land";
pub const RELEASES_API_PATH: &str = "/repos/zhangyuzhangyu233/Player-Land/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/zhangyuzhangyu233/Player-Land/releases";

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Grace window (seconds) between compiling a release and uploading it to GitHub so a freshly
/// built binary never falsely detects its own initial upload as a newer same-version patch.
const PATCH_GRACE_SECS: i64 = 180;
const MAX_RELEASE_BYTES: usize = 256 * 1024;
const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024; // 512 MB safety ceiling

pub fn build_unix_secs() -> i64 {
    option_env!("KTP_BUILD_UNIX")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
    /// True when the release shares `CURRENT_VERSION` but carries a newer patched asset.
    pub is_patch: bool,
    /// Stable revision identifier (`<tag>@<asset_updated_at>`) used to avoid re-prompting
    /// for an already-installed or dismissed same-version patch.
    pub revision_stamp: Option<String>,
}

impl ReleaseInfo {
    pub fn revision_key(&self) -> &str {
        self.revision_stamp.as_deref().unwrap_or(&self.tag)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum DownloadState {
    #[default]
    Idle,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
    },
    Extracting,
    Restarting,
    Failed(String),
}

impl DownloadState {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Downloading { .. } | Self::Extracting | Self::Restarting
        )
    }

    pub fn fraction(&self) -> Option<f32> {
        match *self {
            Self::Downloading {
                downloaded,
                total: Some(total),
            } if total > 0 => Some((downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32),
            Self::Extracting | Self::Restarting => Some(1.0),
            _ => None,
        }
    }

    pub fn percent(&self) -> Option<u8> {
        self.fraction().map(|f| (f * 100.0).round() as u8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    Available(String),
    ManualUpToDate,
    ManualFailed(String),
    Progress,
    ReadyToRestart,
    DownloadFailed(String),
}

type PendingCheck = Arc<Mutex<Option<(bool, Result<Option<ReleaseInfo>, String>)>>>;

#[derive(Default)]
struct DownloadMailbox {
    state: DownloadState,
    dirty: bool,
    should_close: bool,
}

pub struct UpdateService {
    pub status: UpdateStatus,
    pub download: DownloadState,
    pub expanded: bool,
    pub dismissed_tag: Option<String>,
    pub startup_checked: bool,
    pending_check: PendingCheck,
    download_box: Arc<Mutex<DownloadMailbox>>,
}

impl Default for UpdateService {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            download: DownloadState::Idle,
            expanded: false,
            dismissed_tag: None,
            startup_checked: false,
            pending_check: Arc::new(Mutex::new(None)),
            download_box: Arc::new(Mutex::new(DownloadMailbox::default())),
        }
    }
}

impl UpdateService {
    pub fn is_checking(&self) -> bool {
        matches!(self.status, UpdateStatus::Checking)
    }

    pub fn available(&self) -> Option<&ReleaseInfo> {
        match &self.status {
            UpdateStatus::Available(rel) => Some(rel),
            _ => None,
        }
    }

    /// Release currently eligible to appear in the top-bar Dynamic Update Island.
    pub fn visible_release(&self) -> Option<&ReleaseInfo> {
        let rel = self.available()?;
        if self.download.is_active() {
            return Some(rel);
        }
        if self.dismissed_tag.as_deref() == Some(rel.revision_key()) {
            None
        } else {
            Some(rel)
        }
    }

    pub fn dismiss(&mut self) {
        self.expanded = false;
        if let Some(rel) = self.available() {
            self.dismissed_tag = Some(rel.revision_key().to_owned());
        }
    }

    pub fn open_expanded(&mut self) {
        if self.available().is_some() {
            self.dismissed_tag = None;
            self.expanded = true;
        }
    }

    #[cfg(any(test, feature = "playback-test"))]
    pub fn set_preview_release(&mut self, rel: ReleaseInfo, expanded: bool) {
        self.dismissed_tag = None;
        self.expanded = expanded;
        self.download = DownloadState::Idle;
        self.status = UpdateStatus::Available(rel);
    }

    #[cfg(any(test, feature = "playback-test"))]
    pub fn set_preview_download(&mut self, state: DownloadState) {
        self.download = state;
    }

    pub fn start_check(&mut self, manual: bool, wake: Option<crate::Waker>) {
        if self.is_checking() || self.download.is_active() {
            return;
        }
        if cfg!(test) || cfg!(feature = "playback-test") {
            if manual {
                self.status = UpdateStatus::UpToDate;
            }
            return;
        }
        self.status = UpdateStatus::Checking;
        let slot = self.pending_check.clone();
        let _ = std::thread::Builder::new()
            .name("ktp-update-check".into())
            .spawn(move || {
                let outcome = fetch_latest_release_json()
                    .and_then(|body| parse_github_release(&body, CURRENT_VERSION));
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some((manual, outcome));
                }
                if let Some(w) = wake {
                    w();
                }
            });
    }

    /// Downloads the release package in-app, stages & verifies it, spawns the detached
    /// post-exit installer, and signals the main window to close for an automatic restart.
    pub fn start_download_and_install(&mut self, wake: Option<crate::Waker>) {
        if self.download.is_active() {
            return;
        }
        let Some(rel) = self.available().cloned() else {
            return;
        };
        let Some(asset_url) = rel.download_url.clone() else {
            self.download = DownloadState::Failed(
                "当前版本未附带 Windows 安装包，请稍后重试或点击“发布页”手动获取".into(),
            );
            return;
        };
        let asset_name = rel
            .asset_name
            .clone()
            .unwrap_or_else(|| "PlayerLand-Update.zip".into());

        if cfg!(test) || cfg!(feature = "playback-test") {
            self.download = DownloadState::Downloading {
                downloaded: 28 * 1024 * 1024,
                total: Some(66 * 1024 * 1024),
            };
            return;
        }

        self.download = DownloadState::Downloading {
            downloaded: 0,
            total: None,
        };
        if let Ok(mut mb) = self.download_box.lock() {
            mb.state = self.download.clone();
            mb.dirty = false;
            mb.should_close = false;
        }
        let mailbox = self.download_box.clone();
        let tag = rel.tag.clone();
        let revision_stamp = rel.revision_stamp.clone();

        let _ = std::thread::Builder::new()
            .name("ktp-update-download".into())
            .spawn(move || {
                let push = |state: DownloadState, should_close: bool| {
                    if let Ok(mut mb) = mailbox.lock() {
                        mb.state = state;
                        mb.dirty = true;
                        if should_close {
                            mb.should_close = true;
                        }
                    }
                    if let Some(w) = &wake {
                        w();
                    }
                };
                match run_download_and_stage(&tag, &asset_url, &asset_name, &push) {
                    Ok(()) => {
                        if let Some(stamp) = revision_stamp.as_deref() {
                            write_installed_patch_stamp(stamp);
                        }
                        push(DownloadState::Restarting, true);
                    }
                    Err(err) => {
                        push(DownloadState::Failed(err), false);
                    }
                }
            });
    }

    pub fn poll(&mut self) -> Option<UpdateEvent> {
        if let Ok(mut mb) = self.download_box.lock()
            && mb.dirty
        {
            mb.dirty = false;
            let next = mb.state.clone();
            let close = mb.should_close;
            mb.should_close = false;
            drop(mb);
            self.download = next.clone();
            if close {
                return Some(UpdateEvent::ReadyToRestart);
            }
            if let DownloadState::Failed(err) = next {
                return Some(UpdateEvent::DownloadFailed(err));
            }
            return Some(UpdateEvent::Progress);
        }

        let (manual, res) = self.pending_check.lock().ok()?.take()?;
        match res {
            Ok(Some(rel)) => {
                let tag = rel.tag.clone();
                if self.dismissed_tag.as_deref() != Some(rel.revision_key()) {
                    self.dismissed_tag = None;
                }
                self.status = UpdateStatus::Available(rel);
                if manual {
                    self.dismissed_tag = None;
                    self.expanded = true;
                }
                Some(UpdateEvent::Available(tag))
            }
            Ok(None) => {
                self.expanded = false;
                self.status = UpdateStatus::UpToDate;
                manual.then_some(UpdateEvent::ManualUpToDate)
            }
            Err(err) => {
                if manual {
                    self.status = UpdateStatus::Failed(err.clone());
                    Some(UpdateEvent::ManualFailed(err))
                } else {
                    self.status = UpdateStatus::Idle;
                    None
                }
            }
        }
    }
}

/// Opens a verified external `https://` URL in the user's default browser.
pub fn open_external_url(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return;
    }
    if cfg!(test) || cfg!(feature = "playback-test") {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(trimmed).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(trimmed).spawn();
    }
}

/// Parses a `major.minor.patch` SemVer tag (tolerating leading `v`/`V` and `-prerelease` suffixes).
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let s = raw.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

pub fn is_newer(remote_tag: &str, current_version: &str) -> bool {
    match (parse_semver(remote_tag), parse_semver(current_version)) {
        (Some(remote), Some(current)) => remote > current,
        _ => false,
    }
}

pub fn is_same_version(remote_tag: &str, current_version: &str) -> bool {
    match (parse_semver(remote_tag), parse_semver(current_version)) {
        (Some(remote), Some(current)) => remote == current,
        _ => false,
    }
}

/// Parses a GitHub ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into Unix epoch seconds.
pub fn parse_iso8601_utc_secs(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 20 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    // Howard Hinnant's civil-from-epoch algorithm (exact proleptic Gregorian days since 1970-01-01).
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

fn patch_stamp_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    #[cfg(not(windows))]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))?;
    Some(base.join("KTP-Island").join("installed_patch.txt"))
}

fn read_installed_patch_stamp() -> Option<String> {
    let text = fs::read_to_string(patch_stamp_path()?).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn write_installed_patch_stamp(stamp: &str) {
    let Some(path) = patch_stamp_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, stamp.as_bytes());
}

fn is_safe_github_url(url: &str) -> bool {
    let u = url.trim();
    (u.starts_with("https://github.com/")
        || u.starts_with("https://objects.githubusercontent.com/")
        || u.starts_with("https://release-assets.githubusercontent.com/"))
        && !u.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Parses a GitHub `/releases/latest` JSON payload and returns `Ok(Some(ReleaseInfo))`
/// when it represents either a newer version OR a newer same-version patch asset.
pub fn parse_github_release(
    body: &str,
    current_version: &str,
) -> Result<Option<ReleaseInfo>, String> {
    parse_github_release_at(
        body,
        current_version,
        build_unix_secs(),
        read_installed_patch_stamp().as_deref(),
    )
}

pub fn parse_github_release_at(
    body: &str,
    current_version: &str,
    build_unix: i64,
    installed_stamp: Option<&str>,
) -> Result<Option<ReleaseInfo>, String> {
    if body.len() > MAX_RELEASE_BYTES {
        return Err("更新信息体积过大".into());
    }
    let root = parse_json(body).ok_or_else(|| "无法解析 GitHub Release 返回数据".to_owned())?;
    let obj = root
        .as_object()
        .ok_or_else(|| "GitHub Release 数据格式无效".to_owned())?;
    if obj.get("draft").and_then(JVal::as_bool) == Some(true) {
        return Ok(None);
    }
    let tag = obj
        .get("tag_name")
        .and_then(JVal::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "未找到发布版本号".to_owned())?;
    let newer_ver = is_newer(tag, current_version);
    let same_ver = !newer_ver && is_same_version(tag, current_version);
    if !newer_ver && !same_ver {
        return Ok(None);
    }

    // Prefer a Windows x64 Portable `.zip` asset (safe for in-app extraction & hot-swap);
    // only fall back to a bare `.exe` if no `.zip` exists, never picking `Setup.exe`.
    let mut download_url: Option<String> = None;
    let mut asset_name: Option<String> = None;
    let mut asset_updated_at: Option<String> = None;
    let mut best_rank: u8 = 0;
    if let Some(assets) = obj.get("assets").and_then(JVal::as_array) {
        for asset in assets {
            let Some(a) = asset.as_object() else {
                continue;
            };
            let raw_name = a.get("name").and_then(JVal::as_str).unwrap_or("");
            let lower = raw_name.to_ascii_lowercase();
            let Some(u) = a.get("browser_download_url").and_then(JVal::as_str) else {
                continue;
            };
            if !is_safe_github_url(u) {
                continue;
            }
            let is_win = lower.contains("win") || lower.contains("x64");
            let is_installer = lower.contains("setup") || lower.contains("installer");
            let rank = if lower.ends_with(".zip") && is_win {
                4
            } else if lower.ends_with(".zip") {
                3
            } else if lower.ends_with(".exe") && !is_installer && is_win {
                2
            } else if lower.ends_with(".exe") && !is_installer {
                1
            } else {
                0
            };
            if rank > best_rank {
                best_rank = rank;
                download_url = Some(u.to_owned());
                asset_name = Some(raw_name.to_owned());
                asset_updated_at = a
                    .get("updated_at")
                    .and_then(JVal::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
            }
        }
    }

    let revision_stamp = asset_updated_at
        .as_deref()
        .map(|ts| format!("{tag}@{ts}"));

    if same_ver {
        // Trigger a same-version patch update only when the release carries a downloadable asset
        // updated noticeably after this binary was compiled AND not already installed.
        let Some(remote_unix) = asset_updated_at
            .as_deref()
            .and_then(parse_iso8601_utc_secs)
        else {
            return Ok(None);
        };
        if download_url.is_none()
            || build_unix <= 0
            || remote_unix <= build_unix.saturating_add(PATCH_GRACE_SECS)
            || installed_stamp.is_some() && installed_stamp == revision_stamp.as_deref()
        {
            return Ok(None);
        }
    }

    let title = obj
        .get("name")
        .and_then(JVal::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(tag)
        .to_owned();
    let notes = obj
        .get("body")
        .and_then(JVal::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let html_url = obj
        .get("html_url")
        .and_then(JVal::as_str)
        .filter(|u| is_safe_github_url(u))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_owned();
    let published_at = asset_updated_at
        .as_deref()
        .or_else(|| obj.get("published_at").and_then(JVal::as_str))
        .and_then(|s| s.get(..10))
        .filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
        .map(str::to_owned);

    Ok(Some(ReleaseInfo {
        tag: tag.to_owned(),
        title,
        notes,
        url: html_url,
        download_url,
        asset_name,
        published_at,
        is_patch: same_ver,
        revision_stamp,
    }))
}

/// Converts Markdown release notes into clean readable display lines for the Update Island.
pub fn format_release_notes(raw: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("---") || trimmed.starts_with("```") {
            continue;
        }
        let is_heading = trimmed.starts_with('#');
        let cleaned = trimmed
            .trim_start_matches('#')
            .trim()
            .trim_start_matches(['-', '*', '•', '+'])
            .trim()
            .replace("**", "")
            .replace("__", "")
            .replace('`', "");
        if cleaned.is_empty() {
            continue;
        }
        out.push((is_heading, cleaned));
        if out.len() >= 200 {
            break;
        }
    }
    if out.is_empty() {
        out.push((
            false,
            "包含稳定性优化与体验改进，可直接点击下方按钮下载并重启更新。".into(),
        ));
    }
    out
}

pub fn format_bytes_short(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn sanitize_tag_for_path(tag: &str) -> String {
    let clean: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.is_empty() {
        "latest".into()
    } else {
        clean
    }
}

/// Finds the effective root folder inside an extracted release archive (unwrapping a single
/// top-level container folder like `KTP-Island\` or `PlayerLand\`) and the target `.exe` name.
pub(crate) fn find_extracted_payload(
    extracted_dir: &Path,
    preferred_exe_name: &str,
) -> Option<(PathBuf, String)> {
    let pick_exe = |dir: &Path| -> Option<String> {
        let entries: Vec<PathBuf> = fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            })
            .collect();
        if let Some(exact) = entries.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(preferred_exe_name))
        }) {
            return exact.file_name().and_then(|n| n.to_str()).map(str::to_owned);
        }
        entries
            .first()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_owned)
    };

    if let Some(exe) = pick_exe(extracted_dir) {
        return Some((extracted_dir.to_path_buf(), exe));
    }
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(extracted_dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            subdirs.push(p);
        }
    }
    for sub in subdirs {
        if let Some(exe) = pick_exe(&sub) {
            return Some((sub, exe));
        }
    }
    None
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Builds a self-cleaning PowerShell helper script that waits for `pid` to exit,
/// replaces files in `install_dir` with `source_dir`, relaunches `relaunch_exe`,
/// and cleans up `staging_root`.
pub(crate) fn build_windows_apply_script(
    pid: u32,
    source_dir: &Path,
    install_dir: &Path,
    relaunch_exe: &Path,
    staging_root: &Path,
) -> String {
    let src = ps_single_quote(&source_dir.to_string_lossy());
    let dst = ps_single_quote(&install_dir.to_string_lossy());
    let exe = ps_single_quote(&relaunch_exe.to_string_lossy());
    let stage = ps_single_quote(&staging_root.to_string_lossy());
    format!(
        "$ErrorActionPreference = 'Stop'\r\n\
         try {{ Wait-Process -Id {pid} -Timeout 20 -ErrorAction SilentlyContinue }} catch {{}}\r\n\
         Start-Sleep -Milliseconds 350\r\n\
         $src = {src}\r\n\
         $dst = {dst}\r\n\
         $exe = {exe}\r\n\
         $stage = {stage}\r\n\
         $copied = $false\r\n\
         for ($attempt = 0; $attempt -lt 10 -and -not $copied; $attempt++) {{\r\n\
             try {{\r\n\
                 Get-ChildItem -LiteralPath $src -Force | ForEach-Object {{\r\n\
                     Copy-Item -LiteralPath $_.FullName -Destination $dst -Recurse -Force\r\n\
                 }}\r\n\
                 $copied = $true\r\n\
             }} catch {{\r\n\
                 Start-Sleep -Milliseconds 350\r\n\
             }}\r\n\
         }}\r\n\
         if (Test-Path -LiteralPath $exe) {{\r\n\
             Start-Process -FilePath $exe -WorkingDirectory $dst\r\n\
         }}\r\n\
         Start-Sleep -Milliseconds 500\r\n\
         Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue\r\n"
    )
}

#[cfg(windows)]
fn run_download_and_stage(
    tag: &str,
    asset_url: &str,
    asset_name: &str,
    push: &impl Fn(DownloadState, bool),
) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序路径 · {e}"))?;
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "无法定位程序安装目录".to_owned())?
        .to_path_buf();
    let current_exe_name = current_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("KTP-Island.exe")
        .to_owned();

    let safe_tag = sanitize_tag_for_path(tag);
    let staging_root = std::env::temp_dir().join(format!(
        "PlayerLand-Update-{safe_tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&staging_root);
    fs::create_dir_all(&staging_root).map_err(|e| format!("无法创建临时更新目录 · {e}"))?;

    let is_zip = asset_name.to_ascii_lowercase().ends_with(".zip");
    let download_file = staging_root.join(if is_zip {
        "update.zip"
    } else {
        &current_exe_name
    });

    download_asset_to_file(asset_url, &download_file, |downloaded, total| {
        push(DownloadState::Downloading { downloaded, total }, false);
    })?;

    // Verify downloaded file magic header before touching installation.
    let head = {
        use std::io::Read;
        let mut f = fs::File::open(&download_file).map_err(|e| format!("无法校验更新包 · {e}"))?;
        let mut b = [0u8; 4];
        let n = f.read(&mut b).map_err(|e| format!("无法读取更新包头 · {e}"))?;
        b[..n].to_vec()
    };
    if is_zip {
        if !head.starts_with(b"PK\x03\x04") {
            let _ = fs::remove_dir_all(&staging_root);
            return Err("下载的更新包不是有效的 ZIP 压缩文件".into());
        }
    } else if !head.starts_with(b"MZ") {
        let _ = fs::remove_dir_all(&staging_root);
        return Err("下载的更新文件不是有效的 Windows 可执行程序".into());
    }

    push(DownloadState::Extracting, false);

    let payload_dir = staging_root.join("payload");
    fs::create_dir_all(&payload_dir).map_err(|e| format!("无法创建解压目录 · {e}"))?;

    let (source_dir, new_exe_name) = if is_zip {
        extract_zip(&download_file, &payload_dir)?;
        find_extracted_payload(&payload_dir, &current_exe_name)
            .ok_or_else(|| "更新包中未找到可执行程序".to_owned())?
    } else {
        let target = payload_dir.join(&current_exe_name);
        fs::rename(&download_file, &target)
            .or_else(|_| fs::copy(&download_file, &target).map(|_| ()))
            .map_err(|e| format!("准备更新程序失败 · {e}"))?;
        (payload_dir.clone(), current_exe_name.clone())
    };

    let relaunch_exe = install_dir.join(&new_exe_name);
    let script_path = staging_root.join("apply_update.ps1");
    let script = build_windows_apply_script(
        std::process::id(),
        &source_dir,
        &install_dir,
        &relaunch_exe,
        &staging_root,
    );
    fs::write(&script_path, script.as_bytes()).map_err(|e| format!("无法写入更新脚本 · {e}"))?;

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("无法启动自动更新进程 · {e}"))?;

    Ok(())
}

#[cfg(not(windows))]
fn run_download_and_stage(
    _tag: &str,
    _asset_url: &str,
    _asset_name: &str,
    _push: &impl Fn(DownloadState, bool),
) -> Result<(), String> {
    Err("当前平台暂不支持自动重启更新".into())
}

#[cfg(windows)]
fn extract_zip(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Fast path: Windows built-in bsdtar extracts .zip cleanly with minimal overhead.
    if let Ok(status) = std::process::Command::new("tar.exe")
        .arg("-xf")
        .arg(zip_path)
        .arg("-C")
        .arg(dest_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        && status.success()
    {
        return Ok(());
    }

    // Fallback: PowerShell Expand-Archive.
    let ps_cmd = format!(
        "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
        ps_single_quote(&zip_path.to_string_lossy()),
        ps_single_quote(&dest_dir.to_string_lossy())
    );
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("解压更新包失败 · {e}"))?;
    if !status.success() {
        return Err("解压更新包失败，请重试".into());
    }
    Ok(())
}

#[cfg(windows)]
fn download_asset_to_file(
    url: &str,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    use std::ffi::c_void;
    use std::io::Write;

    if !is_safe_github_url(url) {
        return Err("更新下载链接不受信任".into());
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "仅支持 HTTPS 安全下载".to_owned())?;
    let (host_port, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host_str, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().unwrap_or(443))
        }
        _ => (host_port, 443),
    };

    type HInternet = *mut c_void;
    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            handle: HInternet,
            resolve: i32,
            connect: i32,
            send: i32,
            recv: i32,
        ) -> i32;
        fn WinHttpSetOption(
            handle: HInternet,
            option: u32,
            buffer: *const c_void,
            buffer_len: u32,
        ) -> i32;
        fn WinHttpConnect(
            session: HInternet,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            connect: HInternet,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            request: HInternet,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: HInternet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: HInternet,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            request: HInternet,
            buffer: *mut u8,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: HInternet) -> i32;
    }

    struct HandleGuard(HInternet);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide(&format!("PlayerLand/{CURRENT_VERSION} ({AUTHOR_GITHUB_URL})"));
    let host = wide(host_str);
    let verb = wide("GET");
    let object = wide(path_part);
    let headers = wide("Accept: application/octet-stream, */*\r\n");

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
    const WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS: u32 = 2;
    const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("无法初始化下载会话".into());
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 6000, 10_000, 10_000, 30_000);
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        WinHttpSetOption(
            session,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        let connect = WinHttpConnect(session, host.as_ptr(), port, 0);
        if connect.is_null() {
            return Err("无法连接更新下载服务器".into());
        }
        let _c = HandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err("无法创建下载请求".into());
        }
        let _r = HandleGuard(request);

        if WinHttpSendRequest(
            request,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return Err("发送更新下载请求失败，请检查网络".into());
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return Err("下载服务器无响应".into());
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
            || !(200..300).contains(&status)
        {
            return Err(format!("下载更新失败（HTTP {status}）"));
        }

        // Read Content-Length header as UTF-16 string so > 4 GB values also parse cleanly.
        let mut cl_buf = [0u16; 32];
        let mut cl_bytes = (cl_buf.len() * 2) as u32;
        let total = if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH,
            std::ptr::null(),
            cl_buf.as_mut_ptr().cast(),
            &mut cl_bytes,
            std::ptr::null_mut(),
        ) != 0
        {
            let chars = (cl_bytes as usize / 2).min(cl_buf.len());
            let s = String::from_utf16_lossy(&cl_buf[..chars]);
            s.trim_matches('\0').trim().parse::<u64>().ok().filter(|&n| n > 0)
        } else {
            None
        };
        if let Some(t) = total
            && t > MAX_ASSET_BYTES
        {
            return Err("更新包体积超出安全上限".into());
        }

        let mut file = fs::File::create(dest).map_err(|e| format!("无法创建临时下载文件 · {e}"))?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_notified: u64 = 0;
        on_progress(0, total);

        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                return Err("下载更新中断，请检查网络后重试".into());
            }
            if read == 0 {
                break;
            }
            downloaded = downloaded.saturating_add(u64::from(read));
            if downloaded > MAX_ASSET_BYTES {
                return Err("更新包体积超出安全上限".into());
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| format!("写入更新文件失败 · {e}"))?;

            // Throttle UI wakeups to ~every 256 KB or >= 1% progress.
            let step = total.map_or(256 * 1024, |t| (t / 100).max(64 * 1024));
            if downloaded.saturating_sub(last_notified) >= step || Some(downloaded) == total {
                last_notified = downloaded;
                on_progress(downloaded, total);
            }
        }
        file.flush().map_err(|e| format!("保存更新文件失败 · {e}"))?;
        if downloaded == 0 {
            return Err("下载的更新包为空".into());
        }
        on_progress(downloaded, total.or(Some(downloaded)));
        Ok(())
    }
}

#[cfg(windows)]
fn fetch_latest_release_json() -> Result<String, String> {
    use std::ffi::c_void;

    type HInternet = *mut c_void;
    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            handle: HInternet,
            resolve: i32,
            connect: i32,
            send: i32,
            recv: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: HInternet,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            connect: HInternet,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            request: HInternet,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: HInternet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: HInternet,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(request: HInternet, size: *mut u32) -> i32;
        fn WinHttpReadData(
            request: HInternet,
            buffer: *mut u8,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: HInternet) -> i32;
    }

    struct HandleGuard(HInternet);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide(&format!("PlayerLand/{CURRENT_VERSION} ({AUTHOR_GITHUB_URL})"));
    let host = wide("api.github.com");
    let verb = wide("GET");
    let object = wide(RELEASES_API_PATH);
    let headers = wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("无法初始化更新请求".into());
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 4000, 5000, 5000, 7000);

        let connect = WinHttpConnect(session, host.as_ptr(), 443, 0);
        if connect.is_null() {
            return Err("无法连接 GitHub，请检查网络".into());
        }
        let _c = HandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err("无法创建 GitHub 更新请求".into());
        }
        let _r = HandleGuard(request);

        if WinHttpSendRequest(
            request,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return Err("连接 GitHub 超时，请稍后再试".into());
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return Err("GitHub 服务器无响应".into());
        }
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err("无法读取更新响应状态".into());
        }
        if status == 404 {
            return Ok(format!(
                "{{\"tag_name\":\"v{CURRENT_VERSION}\",\"name\":\"v{CURRENT_VERSION}\",\"body\":\"\"}}"
            ));
        }
        if status == 403 {
            return Err("GitHub API 请求频率受限，请稍后再试".into());
        }
        if !(200..300).contains(&status) {
            return Err(format!("检查更新失败（HTTP {status}）"));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                break;
            }
            if body.len() + avail as usize > MAX_RELEASE_BYTES {
                return Err("更新响应体积过大".into());
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(request, body[start..].as_mut_ptr(), avail, &mut read) == 0 {
                return Err("读取更新内容失败".into());
            }
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok(String::from_utf8_lossy(&body).into_owned())
    }
}

#[cfg(not(windows))]
fn fetch_latest_release_json() -> Result<String, String> {
    Err("当前平台暂不支持自动检查更新".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("V1.4.12-beta.1"), Some((1, 4, 12)));
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("invalid-tag", "0.1.0"));
    }

    #[test]
    fn github_release_parser_extracts_newer_release_notes_and_windows_asset() {
        let json = r###"{
            "tag_name": "v0.2.0",
            "name": "Player Land v0.2.0 · 均衡器与更新岛",
            "draft": false,
            "published_at": "2026-12-22T08:00:00Z",
            "html_url": "https://github.com/zhangyuzhangyu233/Player-Land/releases/tag/v0.2.0",
            "body": "## 本次更新\n- **新增** 顶部灵动更新岛与 GitHub Releases 检查更新\n- 优化设置页下拉列表与均衡器作用域\n- 修复 8kHz 音频切换时的频段过滤问题",
            "assets": [
                {"name": "source.tar.gz", "browser_download_url": "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/source.tar.gz"},
                {"name": "PlayerLand-Windows-x64.zip", "browser_download_url": "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/PlayerLand-Windows-x64.zip"}
            ]
        }"###;
        let rel = parse_github_release(json, "0.1.0").unwrap().unwrap();
        assert_eq!(rel.tag, "v0.2.0");
        assert_eq!(rel.published_at.as_deref(), Some("2026-12-22"));
        assert_eq!(rel.asset_name.as_deref(), Some("PlayerLand-Windows-x64.zip"));
        assert_eq!(
            rel.download_url.as_deref(),
            Some("https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/PlayerLand-Windows-x64.zip")
        );
        let lines = format_release_notes(&rel.notes);
        assert!(lines.len() >= 3);
        assert!(lines[0].0);
        assert_eq!(lines[0].1, "本次更新");
        assert_eq!(lines[1].1, "新增 顶部灵动更新岛与 GitHub Releases 检查更新");

        assert!(parse_github_release(json, "0.2.0").unwrap().is_none());
        assert!(parse_github_release(json, "0.3.0").unwrap().is_none());
    }

    #[test]
    fn github_release_parser_rejects_draft_and_untrusted_urls() {
        let draft = r#"{"tag_name":"v9.0.0","draft":true,"html_url":"https://github.com/zhangyuzhangyu233/Player-Land/releases"}"#;
        assert!(parse_github_release(draft, "0.1.0").unwrap().is_none());

        let hostile_url = r#"{
            "tag_name": "v0.2.0",
            "html_url": "javascript:alert(1)",
            "assets": [{"name": "win.exe", "browser_download_url": "file:///C:/evil.exe"}]
        }"#;
        let rel = parse_github_release(hostile_url, "0.1.0").unwrap().unwrap();
        assert_eq!(rel.url, RELEASES_PAGE_URL);
        assert!(rel.download_url.is_none());
    }

    #[test]
    fn payload_discovery_and_restart_script_unwrap_nested_release_folder() {
        let root = std::env::temp_dir().join(format!("ktp-upd-stage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let nested = root.join("PlayerLand");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("KTP-Island.exe"), b"MZdummy").unwrap();
        fs::write(nested.join("libmpv-2.dll"), b"dll").unwrap();

        let (src, exe_name) = find_extracted_payload(&root, "KTP-Island.exe").unwrap();
        assert_eq!(src, nested);
        assert_eq!(exe_name, "KTP-Island.exe");

        let script = build_windows_apply_script(
            4242,
            &src,
            Path::new(r"C:\Apps\Player Land"),
            Path::new(r"C:\Apps\Player Land\KTP-Island.exe"),
            &root,
        );
        assert!(script.contains("Wait-Process -Id 4242"));
        assert!(script.contains("Copy-Item"));
        assert!(script.contains("Start-Process -FilePath"));
        assert!(script.contains("Remove-Item -LiteralPath $stage"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn same_version_patch_detection_triggers_only_for_newer_asset_and_prefers_zip() {
        let json = r#"{
            "tag_name": "v0.1.0",
            "name": "Player Land v0.1.0",
            "body": "修复双语歌词排版",
            "published_at": "2026-12-21T17:30:00Z",
            "assets": [
                {
                    "name": "PlayerLand-0.1.0-Windows-x64-Setup.exe",
                    "updated_at": "2026-12-22T06:30:00Z",
                    "browser_download_url": "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.1.0/PlayerLand-0.1.0-Windows-x64-Setup.exe"
                },
                {
                    "name": "PlayerLand-0.1.0-Windows-x64-Portable.zip",
                    "updated_at": "2026-12-22T06:30:00Z",
                    "browser_download_url": "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.1.0/PlayerLand-0.1.0-Windows-x64-Portable.zip"
                }
            ]
        }"#;
        let asset_ts = parse_iso8601_utc_secs("2026-12-22T06:30:00Z").unwrap();

        // Older local build of v0.1.0 (compiled 10 minutes before patch upload) -> triggers patch island!
        let rel = parse_github_release_at(json, "0.1.0", asset_ts - 600, None)
            .unwrap()
            .expect("should detect same-version patch");
        assert!(rel.is_patch);
        assert_eq!(rel.tag, "v0.1.0");
        assert_eq!(
            rel.asset_name.as_deref(),
            Some("PlayerLand-0.1.0-Windows-x64-Portable.zip")
        );
        assert_eq!(
            rel.revision_stamp.as_deref(),
            Some("v0.1.0@2026-12-22T06:30:00Z")
        );

        // Fresh build within 180s grace window -> does NOT loop.
        assert!(
            parse_github_release_at(json, "0.1.0", asset_ts - 60, None)
                .unwrap()
                .is_none()
        );

        // Already installed matching patch stamp -> does NOT loop.
        assert!(
            parse_github_release_at(
                json,
                "0.1.0",
                asset_ts - 3600,
                Some("v0.1.0@2026-12-22T06:30:00Z")
            )
            .unwrap()
            .is_none()
        );
    }
}
