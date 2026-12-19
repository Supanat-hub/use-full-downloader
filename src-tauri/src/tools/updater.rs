use crate::config::YtDlpChannel;
use crate::tools::{ToolError, ToolId};
use chrono::{DateTime, Duration};
use reqwest::header::{ACCEPT, ETAG, IF_NONE_MATCH, USER_AGENT};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration as StdDuration, Instant};
use tokio::io::AsyncWriteExt;

const USER_AGENT_VALUE: &str = "use-full-downloader/3.0";
const GITHUB_ACCEPT_VALUE: &str = "application/vnd.github+json";
const SMOKE_CHECK_TIMEOUT: StdDuration = StdDuration::from_secs(10);
const SMOKE_PIPE_READ_TIMEOUT: StdDuration = StdDuration::from_millis(500);
const UPDATE_CHECK_INTERVAL_HOURS: i64 = 24;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UpdateCandidate {
    pub tool_id: ToolId,
    pub version: String,
    pub channel: Option<String>,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: Option<u64>,
    pub checksum_url: Option<String>,
    pub api_digest_sha256: Option<String>,
    pub etag: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CheckResult {
    NotModified,
    UpToDate { version: String },
    UpdateAvailable(UpdateCandidate),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UpdateProgress {
    pub tool_id: ToolId,
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
    digest: Option<String>,
}

/// Returns the GitHub Releases API endpoint for a managed sidecar tool and channel.
pub fn release_endpoint(tool_id: ToolId, channel: YtDlpChannel) -> &'static str {
    match tool_id {
        ToolId::YtDlp => match channel {
            YtDlpChannel::Stable => "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
            YtDlpChannel::Nightly => {
                "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest"
            }
        },
        ToolId::Ffmpeg | ToolId::Ffprobe => {
            "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest"
        }
        ToolId::Deno => "https://api.github.com/repos/denoland/deno/releases/latest",
    }
}

fn is_valid_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_api_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let (prefix, hex_part) = raw.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("sha256") {
        return None;
    }
    let hex_part = hex_part.trim();
    is_valid_sha256_hex(hex_part).then(|| hex_part.to_ascii_lowercase())
}

/// Parses a `SHA2-256SUMS`-style file and returns the lowercase hex digest matching `asset_name` exactly.
pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(split_idx) = trimmed.find(char::is_whitespace) else {
            continue;
        };
        let hash = &trimmed[..split_idx];
        let filename = trimmed[split_idx..].trim_start();
        let filename = filename.strip_prefix('*').unwrap_or(filename);
        if filename == asset_name && is_valid_sha256_hex(hash) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Computes the SHA-256 digest of `path` and verifies it matches `expected_hex` (case-insensitive).
pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), ToolError> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual == expected {
        Ok(())
    } else {
        Err(ToolError::ChecksumMismatch { expected, actual })
    }
}

fn normalize_version(version: &str) -> &str {
    let trimmed = version.trim();
    trimmed
        .strip_prefix('v')
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(trimmed)
}

fn select_asset(tool_id: ToolId, assets: &[GitHubAsset]) -> Option<(&GitHubAsset, Option<&GitHubAsset>)> {
    match tool_id {
        ToolId::YtDlp => {
            let asset = assets.iter().find(|a| a.name == "yt-dlp.exe")?;
            let checksum = assets.iter().find(|a| a.name == "SHA2-256SUMS");
            Some((asset, checksum))
        }
        ToolId::Deno => {
            let asset = assets
                .iter()
                .find(|a| a.name == "deno-x86_64-pc-windows-msvc.zip")?;
            let checksum = assets
                .iter()
                .find(|a| a.name == "deno-x86_64-pc-windows-msvc.zip.sha256sum");
            Some((asset, checksum))
        }
        ToolId::Ffmpeg | ToolId::Ffprobe => {
            let asset = assets
                .iter()
                .find(|a| a.name == "ffmpeg-master-latest-win64-gpl.zip")
                .or_else(|| {
                    assets.iter().find(|a| {
                        let lower = a.name.to_ascii_lowercase();
                        lower.ends_with("win64-gpl.zip") && !lower.contains("-shared")
                    })
                })?;
            let expected_sum_name = format!("{}.sha256", asset.name);
            let checksum = assets
                .iter()
                .find(|a| a.name == expected_sum_name || a.name == "checksums.sha256");
            Some((asset, checksum))
        }
    }
}

/// Checks a GitHub Releases endpoint for updates using conditional ETag requests.
pub async fn check_github_release(
    client: &reqwest::Client,
    endpoint: &str,
    tool_id: ToolId,
    channel: YtDlpChannel,
    current_version: Option<&str>,
    prev_etag: Option<&str>,
) -> Result<CheckResult, ToolError> {
    let mut req = client
        .get(endpoint)
        .header(USER_AGENT, USER_AGENT_VALUE)
        .header(ACCEPT, GITHUB_ACCEPT_VALUE);

    if let Some(etag) = prev_etag.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_NONE_MATCH, etag);
    }

    let response = req
        .send()
        .await
        .map_err(|err| ToolError::Http(err.to_string()))?;

    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(CheckResult::NotModified);
    }

    if !response.status().is_success() {
        return Err(ToolError::Http(format!(
            "GitHub API returned {} for {endpoint}",
            response.status()
        )));
    }

    let etag = response
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let body = response
        .text()
        .await
        .map_err(|err| ToolError::Http(err.to_string()))?;
    let release: GitHubRelease = serde_json::from_str(&body)?;

    let raw_tag = release.tag_name.trim();
    let version = if raw_tag.eq_ignore_ascii_case("latest") {
        release
            .published_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(raw_tag)
            .to_string()
    } else {
        normalize_version(raw_tag).to_string()
    };

    if current_version.is_some_and(|cur| normalize_version(cur) == normalize_version(&version)) {
        return Ok(CheckResult::UpToDate { version });
    }

    let (asset, checksum_asset) = select_asset(tool_id, &release.assets).ok_or_else(|| {
        ToolError::NotFound(format!(
            "No matching Windows asset for {} in release {version}",
            tool_id.manifest_key()
        ))
    })?;

    let channel_label = match tool_id {
        ToolId::YtDlp => Some(
            match channel {
                YtDlpChannel::Stable => "stable",
                YtDlpChannel::Nightly => "nightly",
            }
            .to_string(),
        ),
        _ => None,
    };

    Ok(CheckResult::UpdateAvailable(UpdateCandidate {
        tool_id,
        version,
        channel: channel_label,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        checksum_url: checksum_asset.map(|a| a.browser_download_url.clone()),
        api_digest_sha256: parse_api_digest(asset.digest.as_deref()),
        etag,
    }))
}

/// Streams `url` to `staging_path`, emitting progress updates and deleting partial files on error.
pub async fn download_to_staging(
    client: &reqwest::Client,
    url: &str,
    staging_path: &Path,
    tool_id: ToolId,
    on_progress: impl Fn(UpdateProgress),
) -> Result<u64, ToolError> {
    if let Some(parent) = staging_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let mut response = client
        .get(url)
        .header(USER_AGENT, USER_AGENT_VALUE)
        .send()
        .await
        .map_err(|err| ToolError::Http(err.to_string()))?;

    if !response.status().is_success() {
        return Err(ToolError::Http(format!(
            "Download returned {} for {url}",
            response.status()
        )));
    }

    let total = response.content_length();
    let mut file = tokio::fs::File::create(staging_path).await?;
    let mut downloaded: u64 = 0;

    let stream_res = async {
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| ToolError::Http(err.to_string()))?
        {
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            on_progress(UpdateProgress {
                tool_id,
                stage: "downloading".to_string(),
                downloaded,
                total,
            });
        }
        file.flush().await?;
        file.sync_all().await?;
        Ok::<(), ToolError>(())
    }
    .await;

    if let Err(err) = stream_res {
        drop(file);
        let _ = std::fs::remove_file(staging_path);
        return Err(err);
    }

    if downloaded == 0 {
        on_progress(UpdateProgress {
            tool_id,
            stage: "downloading".to_string(),
            downloaded: 0,
            total,
        });
    }

    Ok(downloaded)
}

/// Executes a staged binary with `--version` (or `-version` for ffmpeg/ffprobe) and a 10s timeout.
pub fn default_smoke_check(path: &Path) -> Result<String, ToolError> {
    let flag = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.starts_with("ffmpeg") || s.starts_with("ffprobe"))
        .map(|_| "-version")
        .unwrap_or("--version");

    let mut cmd = Command::new(path);
    cmd.arg(flag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|err| ToolError::SmokeTestFailed(format!("Failed to launch {}: {err}", path.display())))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let (stdout_tx, stdout_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = stdout_tx.send(buf);
    });
    let (stderr_tx, stderr_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = stderr_tx.send(buf);
    });

    let deadline = Instant::now() + SMOKE_CHECK_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ToolError::SmokeTestFailed(format!(
                        "Smoke check timed out after {}s for {}",
                        SMOKE_CHECK_TIMEOUT.as_secs(),
                        path.display()
                    )));
                }
                std::thread::sleep(StdDuration::from_millis(50));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ToolError::SmokeTestFailed(format!(
                    "Failed waiting for {}: {err}",
                    path.display()
                )));
            }
        }
    };

    let pipe_deadline = Instant::now() + SMOKE_PIPE_READ_TIMEOUT;
    let stdout_bytes = stdout_rx
        .recv_timeout(pipe_deadline.saturating_duration_since(Instant::now()))
        .unwrap_or_default();
    let stderr_bytes = stderr_rx
        .recv_timeout(pipe_deadline.saturating_duration_since(Instant::now()))
        .unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

    if !status.success() {
        let detail = first_non_empty_line(&stderr)
            .or_else(|| first_non_empty_line(&stdout))
            .unwrap_or("no output");
        return Err(ToolError::SmokeTestFailed(format!(
            "{} exited with {status}: {detail}",
            path.display()
        )));
    }

    let line = first_non_empty_line(&stdout)
        .or_else(|| first_non_empty_line(&stderr))
        .unwrap_or("")
        .to_string();
    Ok(line)
}

fn first_non_empty_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| !l.is_empty())
}

fn prev_exe_name_for(exe_name: &str) -> String {
    let path = Path::new(exe_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    match path.extension().map(|e| e.to_string_lossy()) {
        Some(ext) if !ext.is_empty() => format!("{stem}.prev.{ext}"),
        _ => format!("{stem}.prev"),
    }
}

fn classify_rename_error_with_context(err: std::io::Error, context: String) -> ToolError {
    #[cfg(windows)]
    if matches!(err.raw_os_error(), Some(32 | 33 | 5)) {
        return ToolError::TargetLocked(format!("{context}: {err}"));
    }
    ToolError::Io(std::io::Error::new(err.kind(), format!("{context}: {err}")))
}

/// Runs `smoke_check` on `staging_file`, moves the current binary to `<stem>.prev.<ext>`,
/// and atomically swaps the staged binary into place, restoring the previous binary on failure.
pub fn atomic_swap_binary(
    bin_dir: &Path,
    exe_name: &str,
    staging_file: &Path,
    smoke_check: impl Fn(&Path) -> Result<String, ToolError>,
) -> Result<String, ToolError> {
    if !staging_file.is_file() {
        return Err(ToolError::NotFound(format!(
            "Staged binary not found at {}",
            staging_file.display()
        )));
    }

    let version = smoke_check(staging_file)?;

    if !bin_dir.as_os_str().is_empty() {
        std::fs::create_dir_all(bin_dir)?;
    }

    let target = bin_dir.join(exe_name);
    let prev_name = prev_exe_name_for(exe_name);
    let prev = bin_dir.join(&prev_name);
    let prev_backup = bin_dir.join(format!("{prev_name}.bak"));

    let mut moved_prev_to_backup = false;
    let mut moved_target_to_prev = false;

    if target.exists() {
        if prev.exists() {
            std::fs::rename(&prev, &prev_backup).map_err(|err| {
                classify_rename_error_with_context(
                    err,
                    format!("{} -> {}", prev.display(), prev_backup.display()),
                )
            })?;
            moved_prev_to_backup = true;
        }

        if let Err(err) = std::fs::rename(&target, &prev) {
            let mut context = format!("{} -> {}", target.display(), prev.display());
            if moved_prev_to_backup {
                if let Err(restore_err) = std::fs::rename(&prev_backup, &prev) {
                    context.push_str(&format!(
                        " (rollback error: failed to restore {} -> {}: {restore_err})",
                        prev_backup.display(),
                        prev.display()
                    ));
                }
            }
            return Err(classify_rename_error_with_context(err, context));
        }
        moved_target_to_prev = true;
    }

    if let Err(err) = std::fs::rename(staging_file, &target) {
        let mut rollback_notes = Vec::new();
        if moved_target_to_prev {
            if let Err(restore_err) = std::fs::rename(&prev, &target) {
                rollback_notes.push(format!(
                    "failed to restore {} -> {}: {restore_err}",
                    prev.display(),
                    target.display()
                ));
            }
        }
        if moved_prev_to_backup {
            if let Err(restore_err) = std::fs::rename(&prev_backup, &prev) {
                rollback_notes.push(format!(
                    "failed to restore {} -> {}: {restore_err}",
                    prev_backup.display(),
                    prev.display()
                ));
            }
        }
        let context = if rollback_notes.is_empty() {
            format!("{} -> {}", staging_file.display(), target.display())
        } else {
            format!(
                "{} -> {} (rollback errors: {})",
                staging_file.display(),
                target.display(),
                rollback_notes.join("; ")
            )
        };
        return Err(classify_rename_error_with_context(err, context));
    }

    if moved_prev_to_backup {
        let _ = std::fs::remove_file(&prev_backup);
    }

    Ok(version)
}

/// Restores `<stem>.prev.<ext>` back over `exe_name` inside `bin_dir`.
pub fn rollback_binary(bin_dir: &Path, exe_name: &str) -> Result<PathBuf, ToolError> {
    let target = bin_dir.join(exe_name);
    let prev = bin_dir.join(prev_exe_name_for(exe_name));
    if !prev.is_file() {
        return Err(ToolError::RollbackUnavailable(format!(
            "No rollback backup found at {}",
            prev.display()
        )));
    }
    std::fs::rename(&prev, &target).map_err(|err| {
        classify_rename_error_with_context(
            err,
            format!("{} -> {}", prev.display(), target.display()),
        )
    })?;
    Ok(target)
}

fn extract_named_binaries(
    zip_path: &Path,
    staging_dir: &Path,
    target_names: &[&str],
    require_bin_or_root: bool,
) -> Result<BTreeMap<String, PathBuf>, ToolError> {
    struct CleanupGuard {
        paths: Vec<PathBuf>,
        disarmed: bool,
    }

    impl Drop for CleanupGuard {
        fn drop(&mut self) {
            if !self.disarmed {
                for path in &self.paths {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|err| ToolError::InvalidArchive(format!("Failed to read zip archive: {err}")))?;

    std::fs::create_dir_all(staging_dir)?;

    let mut cleanup = CleanupGuard {
        paths: Vec::new(),
        disarmed: false,
    };
    let mut extracted: BTreeMap<String, PathBuf> = BTreeMap::new();
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| ToolError::InvalidArchive(format!("Corrupt zip entry: {err}")))?;
        if !entry.is_file() {
            continue;
        }
        let Some(safe_path) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = safe_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(&target_name) = target_names
            .iter()
            .find(|t| file_name.eq_ignore_ascii_case(t))
        else {
            continue;
        };

        if require_bin_or_root {
            let parent_name = safe_path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str());
            let allowed = parent_name.is_none()
                || parent_name.is_some_and(|p| p.eq_ignore_ascii_case("bin"));
            if !allowed {
                continue;
            }
        }

        if extracted.contains_key(target_name) {
            continue;
        }

        let dest = staging_dir.join(target_name);
        cleanup.paths.push(dest.clone());
        let mut out = std::fs::File::create(&dest)?;
        let copy_res = std::io::copy(&mut entry, &mut out);
        drop(out);
        copy_res?;
        extracted.insert(target_name.to_string(), dest);

        if extracted.len() == target_names.len() {
            break;
        }
    }

    if extracted.len() != target_names.len() {
        let missing: Vec<&str> = target_names
            .iter()
            .copied()
            .filter(|name| !extracted.contains_key(*name))
            .collect();
        return Err(ToolError::InvalidArchive(format!(
            "Archive missing expected file(s): {}",
            missing.join(", ")
        )));
    }

    cleanup.disarmed = true;
    Ok(extracted)
}

/// Extracts `ffmpeg` and `ffprobe` binaries from an FFmpeg zip archive into `staging_dir`.
pub fn extract_ffmpeg_pair(
    zip_path: &Path,
    staging_dir: &Path,
) -> Result<(PathBuf, PathBuf), ToolError> {
    let ffmpeg_name = ToolId::Ffmpeg.exe_name();
    let ffprobe_name = ToolId::Ffprobe.exe_name();
    let mut extracted =
        extract_named_binaries(zip_path, staging_dir, &[ffmpeg_name, ffprobe_name], true)?;
    let ffmpeg = extracted
        .remove(ffmpeg_name)
        .ok_or_else(|| ToolError::InvalidArchive(format!("Missing {ffmpeg_name}")))?;
    let ffprobe = extracted
        .remove(ffprobe_name)
        .ok_or_else(|| ToolError::InvalidArchive(format!("Missing {ffprobe_name}")))?;
    Ok((ffmpeg, ffprobe))
}

/// Extracts the `deno` binary from a Deno release zip archive into `staging_dir`.
pub fn extract_deno_exe(zip_path: &Path, staging_dir: &Path) -> Result<PathBuf, ToolError> {
    let deno_name = ToolId::Deno.exe_name();
    let mut extracted = extract_named_binaries(zip_path, staging_dir, &[deno_name], false)?;
    extracted
        .remove(deno_name)
        .ok_or_else(|| ToolError::InvalidArchive(format!("Missing {deno_name}")))
}

/// Returns `true` if at least 24 hours have passed since `last_checked_at` (or if missing/invalid).
pub fn should_check_now(last_checked_at: Option<&str>, now_rfc3339: &str) -> bool {
    let Some(last_str) = last_checked_at else {
        return true;
    };
    let Ok(last) = DateTime::parse_from_rfc3339(last_str) else {
        return true;
    };
    let Ok(now) = DateTime::parse_from_rfc3339(now_rfc3339) else {
        return true;
    };
    now.signed_duration_since(last) >= Duration::hours(UPDATE_CHECK_INTERVAL_HOURS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex::encode(hasher.finalize())
    }

    fn create_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap();
    }

    async fn spawn_one_shot_server(
        status_line: &'static str,
        extra_headers: &'static str,
        body: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let response = format!(
                "{status_line}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            req
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn parse_sha256sums_matches_exact_asset_name() {
        let sums = "\
# Comment line
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *yt-dlp.exe
cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc  yt-dlp.exe.sig
DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD  deno-x86_64-pc-windows-msvc.zip
";
        assert_eq!(
            parse_sha256sums(sums, "yt-dlp.exe"),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string())
        );
        assert_eq!(
            parse_sha256sums(sums, "yt-dlp"),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string())
        );
        assert_eq!(
            parse_sha256sums(sums, "deno-x86_64-pc-windows-msvc.zip"),
            Some("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".to_string())
        );
        assert_eq!(parse_sha256sums(sums, "missing.exe"), None);
        assert_eq!(
            parse_sha256sums(
                "not-a-hash  yt-dlp.exe\n",
                "yt-dlp.exe"
            ),
            None
        );
    }

    #[test]
    fn verify_sha256_accepts_valid_and_rejects_mismatch() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("sample.bin");
        std::fs::write(&file, b"hello downloader").unwrap();
        let valid_lower = sha256_hex(b"hello downloader");
        let valid_upper = valid_lower.to_ascii_uppercase();

        assert!(verify_file_sha256(&file, &valid_lower).is_ok());
        assert!(verify_file_sha256(&file, &valid_upper).is_ok());

        std::fs::write(&file, b"hello downloadeX").unwrap();
        let err = verify_file_sha256(&file, &valid_lower).unwrap_err();
        match err {
            ToolError::ChecksumMismatch { expected, actual } => {
                assert_eq!(expected, valid_lower);
                assert_eq!(actual, sha256_hex(b"hello downloadeX"));
            }
            other => panic!("expected ChecksumMismatch, got {other:?}"),
        }
    }

    #[test]
    fn atomic_swap_moves_current_to_prev_and_installs_new() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let staging_dir = bin_dir.join(".staging");
        std::fs::create_dir_all(&staging_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");
        let staging = staging_dir.join("yt-dlp.exe");

        std::fs::write(&current, b"old-binary").unwrap();
        std::fs::write(&staging, b"new-binary").unwrap();

        let version = atomic_swap_binary(&bin_dir, "yt-dlp.exe", &staging, |p| {
            assert_eq!(p, staging.as_path());
            Ok("2025.02.01".to_string())
        })
        .unwrap();

        assert_eq!(version, "2025.02.01");
        assert_eq!(std::fs::read(&prev).unwrap(), b"old-binary");
        assert_eq!(std::fs::read(&current).unwrap(), b"new-binary");
        assert!(!staging.exists());
    }

    #[test]
    fn atomic_swap_aborts_on_failed_smoke_test_without_touching_current() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let staging_dir = bin_dir.join(".staging");
        std::fs::create_dir_all(&staging_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");
        let staging = staging_dir.join("yt-dlp.exe");

        std::fs::write(&current, b"old-binary").unwrap();
        std::fs::write(&prev, b"older-backup").unwrap();
        std::fs::write(&staging, b"broken-binary").unwrap();

        let err = atomic_swap_binary(&bin_dir, "yt-dlp.exe", &staging, |_| {
            Err(ToolError::SmokeTestFailed("exit code 1".to_string()))
        })
        .unwrap_err();

        assert!(matches!(err, ToolError::SmokeTestFailed(_)));
        assert_eq!(std::fs::read(&current).unwrap(), b"old-binary");
        assert_eq!(std::fs::read(&prev).unwrap(), b"older-backup");
        assert!(staging.exists());
    }

    #[test]
    fn atomic_swap_locked_target_leaves_current_intact() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let staging_dir = bin_dir.join(".staging");
        std::fs::create_dir_all(&staging_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");
        let staging = staging_dir.join("yt-dlp.exe");

        std::fs::write(&current, b"original-running").unwrap();
        std::fs::write(&prev, b"existing-prev").unwrap();
        std::fs::write(&staging, b"candidate-new").unwrap();

        #[cfg(windows)]
        let _lock = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&current)
                .unwrap()
        };

        let result = atomic_swap_binary(&bin_dir, "yt-dlp.exe", &staging, |_| {
            Ok("2025.03.01".to_string())
        });

        #[cfg(windows)]
        {
            let err = result.unwrap_err();
            assert!(
                matches!(err, ToolError::TargetLocked(_)),
                "expected TargetLocked, got {err:?}"
            );
            drop(_lock);
            assert_eq!(std::fs::read(&current).unwrap(), b"original-running");
            assert_eq!(std::fs::read(&prev).unwrap(), b"existing-prev");
            assert!(staging.exists());
            assert!(!bin_dir.join("yt-dlp.prev.exe.bak").exists());
        }
        #[cfg(not(windows))]
        {
            assert!(result.is_ok());
        }
    }

    #[cfg(windows)]
    #[test]
    fn atomic_swap_restores_current_if_staging_move_fails() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let staging_dir = bin_dir.join(".staging");
        std::fs::create_dir_all(&staging_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");
        let staging = staging_dir.join("yt-dlp.exe");

        std::fs::write(&current, b"original-v1").unwrap();
        std::fs::write(&prev, b"backup-v0").unwrap();
        std::fs::write(&staging, b"candidate-v2").unwrap();

        let _staging_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&staging)
            .unwrap();

        let err = atomic_swap_binary(&bin_dir, "yt-dlp.exe", &staging, |_| {
            Ok("2025.03.02".to_string())
        })
        .unwrap_err();

        match err {
            ToolError::TargetLocked(msg) => {
                assert!(
                    msg.contains(&staging.display().to_string()),
                    "expected staging path in error: {msg}"
                );
                assert!(
                    msg.contains(&current.display().to_string()),
                    "expected target path in error: {msg}"
                );
            }
            other => panic!("expected TargetLocked, got {other:?}"),
        }
        drop(_staging_lock);
        assert_eq!(std::fs::read(&current).unwrap(), b"original-v1");
        assert_eq!(std::fs::read(&prev).unwrap(), b"backup-v0");
        assert!(staging.exists());
        assert!(!bin_dir.join("yt-dlp.prev.exe.bak").exists());
    }

    #[cfg(windows)]
    #[test]
    fn rollback_binary_locked_target_preserves_prev() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");
        std::fs::write(&current, b"running-new-binary").unwrap();
        std::fs::write(&prev, b"known-good-binary").unwrap();

        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&current)
            .unwrap();

        let err = rollback_binary(&bin_dir, "yt-dlp.exe").unwrap_err();
        assert!(
            matches!(err, ToolError::TargetLocked(_)),
            "expected TargetLocked, got {err:?}"
        );
        drop(_lock);
        assert_eq!(std::fs::read(&current).unwrap(), b"running-new-binary");
        assert_eq!(std::fs::read(&prev).unwrap(), b"known-good-binary");
    }

    #[test]
    fn rollback_restores_prev_binary() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();

        let current = bin_dir.join("yt-dlp.exe");
        let prev = bin_dir.join("yt-dlp.prev.exe");

        // Error when no backup exists
        assert!(matches!(
            rollback_binary(&bin_dir, "yt-dlp.exe"),
            Err(ToolError::RollbackUnavailable(_))
        ));

        std::fs::write(&current, b"bad-new-binary").unwrap();
        std::fs::write(&prev, b"known-good-binary").unwrap();

        let restored = rollback_binary(&bin_dir, "yt-dlp.exe").unwrap();
        assert_eq!(restored, current);
        assert_eq!(std::fs::read(&current).unwrap(), b"known-good-binary");
        assert!(!prev.exists());
    }

    #[test]
    fn extract_ffmpeg_pair_extracts_both_ffmpeg_and_ffprobe() {
        let dir = TempDir::new().unwrap();
        let zip_path = dir.path().join("ffmpeg.zip");
        let staging_dir = dir.path().join("staging");

        create_zip(
            &zip_path,
            &[
                ("ffmpeg-x/bin/ffmpeg.exe", b"ffmpeg-bytes"),
                ("ffmpeg-x/bin/ffprobe.exe", b"ffprobe-bytes"),
                ("ffmpeg-x/LICENSE.txt", b"gpl"),
            ],
        );

        let (ffmpeg, ffprobe) = extract_ffmpeg_pair(&zip_path, &staging_dir).unwrap();
        assert_eq!(ffmpeg, staging_dir.join("ffmpeg.exe"));
        assert_eq!(ffprobe, staging_dir.join("ffprobe.exe"));
        assert_eq!(std::fs::read(&ffmpeg).unwrap(), b"ffmpeg-bytes");
        assert_eq!(std::fs::read(&ffprobe).unwrap(), b"ffprobe-bytes");
    }

    #[test]
    fn extract_deno_exe_extracts_binary() {
        let dir = TempDir::new().unwrap();
        let zip_path = dir.path().join("deno.zip");
        let staging_dir = dir.path().join("staging");

        create_zip(&zip_path, &[("deno.exe", b"deno-bytes")]);
        let deno = extract_deno_exe(&zip_path, &staging_dir).unwrap();
        assert_eq!(deno, staging_dir.join("deno.exe"));
        assert_eq!(std::fs::read(&deno).unwrap(), b"deno-bytes");
    }

    #[test]
    fn should_check_now_respects_24h_throttle() {
        let now = "2025-02-02T12:00:00Z";
        assert!(should_check_now(None, now));
        assert!(!should_check_now(Some("2025-02-02T10:00:00Z"), now)); // 2h ago
        assert!(should_check_now(Some("2025-02-01T11:00:00Z"), now)); // 25h ago
        assert!(should_check_now(Some("not-a-timestamp"), now));
    }

    #[test]
    fn release_endpoint_returns_expected_github_urls() {
        assert_eq!(
            release_endpoint(ToolId::YtDlp, YtDlpChannel::Stable),
            "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"
        );
        assert_eq!(
            release_endpoint(ToolId::YtDlp, YtDlpChannel::Nightly),
            "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest"
        );
        assert_eq!(
            release_endpoint(ToolId::Ffmpeg, YtDlpChannel::Stable),
            "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest"
        );
        assert_eq!(
            release_endpoint(ToolId::Ffprobe, YtDlpChannel::Nightly),
            "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest"
        );
        assert_eq!(
            release_endpoint(ToolId::Deno, YtDlpChannel::Stable),
            "https://api.github.com/repos/denoland/deno/releases/latest"
        );
    }

    #[tokio::test]
    async fn check_github_release_handles_304_up_to_date_and_update_available() {
        let client = reqwest::Client::new();

        // 1. 304 Not Modified sends If-None-Match and User-Agent
        let (url, handle) = spawn_one_shot_server("HTTP/1.1 304 Not Modified", "", String::new()).await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::YtDlp,
            YtDlpChannel::Stable,
            Some("2025.01.15"),
            Some("\"etag-prev\""),
        )
        .await
        .unwrap();
        let req = handle.await.unwrap().to_ascii_lowercase();
        assert!(req.contains("user-agent: use-full-downloader/3.0"));
        assert!(req.contains("if-none-match: \"etag-prev\""));
        assert_eq!(res, CheckResult::NotModified);

        // 2. 200 UpToDate when version matches
        let ytdlp_body = serde_json::json!({
            "tag_name": "2025.01.15",
            "assets": [
                {
                    "name": "yt-dlp.exe",
                    "browser_download_url": "https://example.invalid/yt-dlp.exe",
                    "size": 17_891_234u64,
                    "digest": format!("sha256:{}", "a".repeat(64))
                },
                {
                    "name": "SHA2-256SUMS",
                    "browser_download_url": "https://example.invalid/SHA2-256SUMS"
                }
            ]
        })
        .to_string();
        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/json\r\nETag: \"etag-new\"\r\n",
            ytdlp_body.clone(),
        )
        .await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::YtDlp,
            YtDlpChannel::Stable,
            Some("2025.01.15"),
            None,
        )
        .await
        .unwrap();
        handle.await.unwrap();
        assert_eq!(
            res,
            CheckResult::UpToDate {
                version: "2025.01.15".to_string()
            }
        );

        // 3. 200 UpdateAvailable extracts digest, checksum_url, and etag
        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/json\r\nETag: \"etag-new\"\r\n",
            ytdlp_body,
        )
        .await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::YtDlp,
            YtDlpChannel::Nightly,
            Some("2025.01.01"),
            None,
        )
        .await
        .unwrap();
        handle.await.unwrap();
        assert_eq!(
            res,
            CheckResult::UpdateAvailable(UpdateCandidate {
                tool_id: ToolId::YtDlp,
                version: "2025.01.15".to_string(),
                channel: Some("nightly".to_string()),
                asset_name: "yt-dlp.exe".to_string(),
                asset_url: "https://example.invalid/yt-dlp.exe".to_string(),
                asset_size: Some(17_891_234),
                checksum_url: Some("https://example.invalid/SHA2-256SUMS".to_string()),
                api_digest_sha256: Some("a".repeat(64)),
                etag: Some("\"etag-new\"".to_string()),
            })
        );

        // 4. FFmpeg excludes -shared and matches win64-gpl.zip
        let ffmpeg_body = serde_json::json!({
            "tag_name": "autobuild-2025-02-01",
            "assets": [
                {
                    "name": "ffmpeg-master-latest-win64-gpl-shared.zip",
                    "browser_download_url": "https://example.invalid/shared.zip",
                    "size": 100u64
                },
                {
                    "name": "ffmpeg-master-latest-win64-gpl.zip",
                    "browser_download_url": "https://example.invalid/static.zip",
                    "size": 123_456_789u64
                }
            ]
        })
        .to_string();
        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/json\r\n",
            ffmpeg_body,
        )
        .await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::Ffmpeg,
            YtDlpChannel::Stable,
            None,
            None,
        )
        .await
        .unwrap();
        handle.await.unwrap();
        match res {
            CheckResult::UpdateAvailable(c) => {
                assert_eq!(c.asset_name, "ffmpeg-master-latest-win64-gpl.zip");
                assert_eq!(c.asset_url, "https://example.invalid/static.zip");
                assert_eq!(c.asset_size, Some(123_456_789));
                assert_eq!(c.api_digest_sha256, None);
            }
            other => panic!("expected UpdateAvailable, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn check_github_release_handles_btbn_latest_published_at_and_asset_size() {
        let client = reqwest::Client::new();
        let body = serde_json::json!({
            "tag_name": "latest",
            "published_at": "2025-02-10T12:34:56Z",
            "assets": [
                {
                    "name": "ffmpeg-master-latest-win64-gpl.zip",
                    "browser_download_url": "https://example.invalid/static.zip",
                    "size": 98_765_432u64
                }
            ]
        })
        .to_string();

        // Different published_at reports UpdateAvailable with published_at as version and parsed asset_size
        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/json\r\n",
            body.clone(),
        )
        .await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::Ffmpeg,
            YtDlpChannel::Stable,
            Some("2025-02-09T00:00:00Z"),
            None,
        )
        .await
        .unwrap();
        handle.await.unwrap();
        match res {
            CheckResult::UpdateAvailable(c) => {
                assert_eq!(c.version, "2025-02-10T12:34:56Z");
                assert_eq!(c.asset_size, Some(98_765_432));
                assert_eq!(c.api_digest_sha256, None);
            }
            other => panic!("expected UpdateAvailable, got {other:?}"),
        }

        // Same published_at reports UpToDate
        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/json\r\n",
            body,
        )
        .await;
        let res = check_github_release(
            &client,
            &url,
            ToolId::Ffmpeg,
            YtDlpChannel::Stable,
            Some("2025-02-10T12:34:56Z"),
            None,
        )
        .await
        .unwrap();
        handle.await.unwrap();
        assert_eq!(
            res,
            CheckResult::UpToDate {
                version: "2025-02-10T12:34:56Z".to_string()
            }
        );
    }

    #[tokio::test]
    async fn download_to_staging_streams_progress_and_cleans_on_error() {
        let dir = TempDir::new().unwrap();
        let staging = dir.path().join(".staging").join("tool.bin");
        let client = reqwest::Client::new();

        let (url, handle) = spawn_one_shot_server(
            "HTTP/1.1 200 OK",
            "Content-Type: application/octet-stream\r\n",
            "0123456789abcdef".to_string(),
        )
        .await;
        let seen = std::sync::Mutex::new(Vec::<UpdateProgress>::new());
        let bytes = download_to_staging(&client, &url, &staging, ToolId::Deno, |p| {
            seen.lock().unwrap().push(p);
        })
        .await
        .unwrap();
        handle.await.unwrap();

        assert_eq!(bytes, 16);
        assert_eq!(std::fs::read(&staging).unwrap(), b"0123456789abcdef");
        let progress = seen.lock().unwrap().clone();
        assert!(!progress.is_empty());
        let last = progress.last().unwrap();
        assert_eq!(last.tool_id, ToolId::Deno);
        assert_eq!(last.downloaded, 16);
        assert_eq!(last.total, Some(16));

        // HTTP error cleans up / does not create staging file
        let err_staging = dir.path().join(".staging").join("err.bin");
        let (err_url, err_handle) =
            spawn_one_shot_server("HTTP/1.1 404 Not Found", "", "missing".to_string()).await;
        let err = download_to_staging(&client, &err_url, &err_staging, ToolId::Deno, |_| {})
            .await
            .unwrap_err();
        err_handle.await.unwrap();
        assert!(matches!(err, ToolError::Http(_)));
        assert!(!err_staging.exists());

        // Truncated mid-stream response deletes partially written staging file
        let partial_staging = dir.path().join(".staging").join("partial.bin");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let trunc_handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await.unwrap();
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n0123456789",
                )
                .await
                .unwrap();
            socket.flush().await.unwrap();
            drop(socket);
        });
        let partial_url = format!("http://{addr}");
        let partial_seen = std::sync::Mutex::new(Vec::<u64>::new());
        let err = download_to_staging(
            &client,
            &partial_url,
            &partial_staging,
            ToolId::Deno,
            |p| {
                partial_seen.lock().unwrap().push(p.downloaded);
            },
        )
        .await
        .unwrap_err();
        trunc_handle.await.unwrap();
        assert!(matches!(err, ToolError::Http(_)));
        assert!(
            partial_seen.lock().unwrap().iter().any(|&n| n > 0),
            "expected partial chunk to be written before truncation"
        );
        assert!(!partial_staging.exists());
    }

    #[test]
    fn default_smoke_check_runs_expected_flag_and_reports_errors() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("does-not-exist.exe");
        assert!(matches!(
            default_smoke_check(&missing),
            Err(ToolError::SmokeTestFailed(_))
        ));

        #[cfg(windows)]
        {
            let ytdlp = dir.path().join("yt-dlp.cmd");
            std::fs::write(&ytdlp, "@echo off\r\necho %1\r\n").unwrap();
            assert_eq!(default_smoke_check(&ytdlp).unwrap(), "--version");

            let ffmpeg = dir.path().join("ffmpeg.cmd");
            std::fs::write(&ffmpeg, "@echo off\r\necho %1\r\n").unwrap();
            assert_eq!(default_smoke_check(&ffmpeg).unwrap(), "-version");

            let failing = dir.path().join("bad.cmd");
            std::fs::write(&failing, "@echo off\r\necho boom 1>&2\r\nexit /b 2\r\n").unwrap();
            let err = default_smoke_check(&failing).unwrap_err();
            assert!(matches!(err, ToolError::SmokeTestFailed(msg) if msg.contains("boom")));
        }
    }
}
