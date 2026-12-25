use crate::app_updater::{self, AppUpdateInfo};
use crate::config::{
    save_config_atomic, AppConfig, CookiesBrowser, CustomToolPaths, DefaultPreset, YtDlpChannel,
};
use crate::queue::win_job::ProcessGuard;
use crate::queue::{DownloadJob, QueueScheduler, YtDlpResolver};
use crate::thumbnail::ThumbnailCache;
use crate::tools::manifest::{save_manifest_atomic, ToolRecord, ToolsManifest};
use crate::tools::resolver::{resolve_js_runtime, resolve_tool, system_path_lookup, ResolvedJsRuntime};
use crate::tools::updater::{
    atomic_swap_binary, check_github_release, default_smoke_check, download_to_staging,
    extract_deno_exe, extract_ffmpeg_pair, parse_sha256sums, release_endpoint, rollback_binary,
    should_check_now, verify_file_sha256, CheckResult, UpdateProgress,
};
use crate::tools::{ToolError, ToolId, ToolSource};
use crate::ytdlp::{
    adapt_media_info, build_fetch_args, classify_stderr, expand_custom_args,
    format_download_section, normalize_rate_limit, DownloadRequest, ErrorKind, MediaInfo,
};
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

pub const QUEUE_JOB_UPDATED_EVENT: &str = "queue-job-updated";
pub const TOOL_UPDATE_PROGRESS_EVENT: &str = "tool-update-progress";
pub const TOOL_ROLLBACK_NOTICE_EVENT: &str = "tool-rollback-notice";

const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(80);
const FETCH_MEDIA_TIMEOUT: Duration = Duration::from_secs(90);
const TEST_COOKIES_TIMEOUT: Duration = Duration::from_secs(25);
const CHECKSUM_USER_AGENT: &str = "use-full-downloader/3.1";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type ActiveFetchCancelSlot = Arc<Mutex<Option<(u64, tokio::sync::watch::Sender<bool>)>>>;

pub struct AppState {
    pub config_path: PathBuf,
    pub config: Arc<Mutex<AppConfig>>,
    pub bin_dir: PathBuf,
    pub manifest: Mutex<ToolsManifest>,
    pub scheduler: QueueScheduler,
    pub thumb_cache: ThumbnailCache,
    pub http_client: reqwest::Client,
    pub updater_enabled: bool,
    pub is_quitting: AtomicBool,
    pub notified_tray_hide: AtomicBool,
    pub active_fetch_cancel: ActiveFetchCancelSlot,
    pub fetch_seq: AtomicU64,
    pub tool_update_lock: tokio::sync::Mutex<()>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CookieTestResult {
    pub ok: bool,
    pub kind: Option<ErrorKind>,
    pub message: String,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FetchErrorPayload {
    pub kind: ErrorKind,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ToolStatusItem {
    pub id: ToolId,
    pub path: Option<PathBuf>,
    pub source: Option<ToolSource>,
    pub version: Option<String>,
    pub channel: Option<String>,
    pub has_rollback: bool,
    pub last_checked_at: Option<String>,
    pub sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ToolSnapshot {
    pub ytdlp: ToolStatusItem,
    pub ffmpeg: ToolStatusItem,
    pub ffprobe: ToolStatusItem,
    pub deno: ToolStatusItem,
    pub js_runtime: Option<ResolvedJsRuntime>,
    pub needs_setup: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EnqueueItem {
    pub url: String,
    pub title: String,
    pub format_label: String,
    pub preset: Option<DefaultPreset>,
    pub format_expr: Option<String>,
    pub container_override: Option<String>,
    pub is_playlist_item: bool,
    pub playlist_title: Option<String>,
    pub write_subs: bool,
    pub sub_langs: Option<String>,
    #[serde(default)]
    pub clip_start: Option<String>,
    #[serde(default)]
    pub clip_end: Option<String>,
    #[serde(default)]
    pub embed_metadata: bool,
    #[serde(default)]
    pub sponsorblock_remove: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ToolRollbackNotice {
    pub tool_id: ToolId,
    pub reason: String,
}

struct StagingDirGuard(PathBuf);

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn make_ytdlp_resolver(config: Arc<Mutex<AppConfig>>, bin_dir: PathBuf) -> YtDlpResolver {
    Arc::new(move || {
        let custom = config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .custom_paths
            .clone();
        resolve_tool(ToolId::YtDlp, &custom, &bin_dir, system_path_lookup).map(|r| r.path)
    })
}

fn resolve_ffmpeg_dir(custom: &CustomToolPaths, bin_dir: &Path) -> Option<PathBuf> {
    resolve_tool(ToolId::Ffmpeg, custom, bin_dir, system_path_lookup)
        .and_then(|r| r.path.parent().map(Path::to_path_buf))
}

fn build_tool_status_item(
    id: ToolId,
    custom: &CustomToolPaths,
    bin_dir: &Path,
    manifest: &ToolsManifest,
) -> ToolStatusItem {
    let resolved = resolve_tool(id, custom, bin_dir, system_path_lookup);
    let record = manifest.tools.get(id.manifest_key());
    let is_managed = resolved
        .as_ref()
        .is_some_and(|r| r.source == ToolSource::Managed);

    ToolStatusItem {
        id,
        path: resolved.as_ref().map(|r| r.path.clone()),
        source: resolved.as_ref().map(|r| r.source),
        version: is_managed.then(|| record.map(|r| r.version.clone())).flatten(),
        channel: is_managed.then(|| record.and_then(|r| r.channel.clone())).flatten(),
        has_rollback: resolved.as_ref().is_some_and(|r| r.has_rollback),
        last_checked_at: record.and_then(|r| r.last_checked_at.clone()),
        sha256: is_managed.then(|| record.and_then(|r| r.sha256.clone())).flatten(),
    }
}

pub fn build_tool_snapshot(
    custom: &CustomToolPaths,
    bin_dir: &Path,
    manifest: &ToolsManifest,
) -> ToolSnapshot {
    let ytdlp = build_tool_status_item(ToolId::YtDlp, custom, bin_dir, manifest);
    let ffmpeg = build_tool_status_item(ToolId::Ffmpeg, custom, bin_dir, manifest);
    let ffprobe = build_tool_status_item(ToolId::Ffprobe, custom, bin_dir, manifest);
    let deno = build_tool_status_item(ToolId::Deno, custom, bin_dir, manifest);
    let js_runtime = resolve_js_runtime(custom, bin_dir, system_path_lookup);
    let needs_setup = ytdlp.path.is_none() || ffmpeg.path.is_none();

    ToolSnapshot {
        ytdlp,
        ffmpeg,
        ffprobe,
        deno,
        js_runtime,
        needs_setup,
    }
}

fn ensure_tool_mutation_allowed(tool_id: ToolId, has_active_jobs: bool) -> Result<(), String> {
    if has_active_jobs
        && matches!(tool_id, ToolId::YtDlp | ToolId::Ffmpeg | ToolId::Ffprobe)
    {
        return Err(format!(
            "Cannot update or roll back {} while downloads are active. Cancel or wait for active downloads to finish.",
            tool_id.manifest_key()
        ));
    }
    Ok(())
}

fn parse_powershell_filehash(content: &str, asset_name: &str) -> Option<String> {
    let mut algorithm: Option<String> = None;
    let mut hash: Option<String> = None;
    let mut path_value: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "algorithm" => algorithm = Some(value.to_ascii_uppercase()),
            "hash" => hash = Some(value.to_ascii_lowercase()),
            "path" => path_value = Some(value.to_string()),
            _ => {}
        }
    }

    let hash = hash?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if let Some(algo) = algorithm {
        if algo != "SHA256" && algo != "SHA-256" {
            return None;
        }
    }
    if let Some(path) = path_value {
        let base = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        if !base.eq_ignore_ascii_case(asset_name) {
            return None;
        }
    }
    Some(hash)
}

fn parse_checksum_for_asset(content: &str, asset_name: &str) -> Option<String> {
    if let Some(exact) = parse_sha256sums(content, asset_name) {
        return Some(exact);
    }

    if let Some(ps_hash) = parse_powershell_filehash(content, asset_name) {
        return Some(ps_hash);
    }

    // Handle single-asset checksum files (e.g., deno's `.sha256sum`) that contain only a hash.
    let mut non_empty = content
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let line = non_empty.next()?;
    if non_empty.next().is_some() {
        return None;
    }
    if line.len() == 64 && line.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(line.to_ascii_lowercase());
    }
    None
}

fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

fn emit_rollback_notice<R: Runtime>(app: &AppHandle<R>, tool_id: ToolId, reason: String) {
    let _ = app.emit(TOOL_ROLLBACK_NOTICE_EVENT, ToolRollbackNotice { tool_id, reason });
}

fn snapshot_from_state(state: &AppState) -> ToolSnapshot {
    let custom = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .custom_paths
        .clone();
    let manifest = state
        .manifest
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    build_tool_snapshot(&custom, &state.bin_dir, &manifest)
}

struct ActiveFetchGuard {
    slot: ActiveFetchCancelSlot,
    seq: u64,
}

impl Drop for ActiveFetchGuard {
    fn drop(&mut self) {
        let mut guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_some_and(|(s, _)| *s == self.seq) {
            *guard = None;
        }
    }
}

async fn wait_for_fetch_cancel(rx: &mut tokio::sync::watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}

async fn run_fetch_cancellable(
    ytdlp_path: &Path,
    args: &[String],
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
    timeout: Duration,
) -> Result<(bool, String, String), FetchErrorPayload> {
    if *cancel_rx.borrow() {
        return Err(FetchErrorPayload {
            kind: ErrorKind::Cancelled,
            detail: "ยกเลิกการดึงข้อมูลแล้ว".to_string(),
        });
    }

    let mut cmd = Command::new(ytdlp_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|err| FetchErrorPayload {
        kind: ErrorKind::Unknown,
        detail: format!("Failed to launch yt-dlp: {err}"),
    })?;

    let guard = ProcessGuard::new()
        .ok()
        .filter(|g| g.assign_process(&child).is_ok());

    let stdout_task = child.stdout.take().map(|mut stdout| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stdout.read_to_end(&mut buf).await;
            buf
        })
    });
    let stderr_task = child.stderr.take().map(|mut stderr| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            buf
        })
    });

    enum Outcome {
        Done(std::io::Result<std::process::ExitStatus>),
        TimedOut,
        Cancelled,
    }

    let outcome = tokio::select! {
        res = child.wait() => Outcome::Done(res),
        _ = tokio::time::sleep(timeout) => Outcome::TimedOut,
        _ = wait_for_fetch_cancel(cancel_rx) => Outcome::Cancelled,
    };

    match outcome {
        Outcome::Done(status_res) => {
            drop(guard);
            let status = status_res.map_err(|err| FetchErrorPayload {
                kind: ErrorKind::Unknown,
                detail: format!("Failed waiting for yt-dlp: {err}"),
            })?;
            let stdout = match stdout_task {
                Some(task) => task.await.unwrap_or_default(),
                None => Vec::new(),
            };
            let stderr = match stderr_task {
                Some(task) => task.await.unwrap_or_default(),
                None => Vec::new(),
            };
            Ok((
                status.success(),
                String::from_utf8_lossy(&stdout).into_owned(),
                String::from_utf8_lossy(&stderr).into_owned(),
            ))
        }
        Outcome::TimedOut => {
            drop(guard);
            let _ = child.start_kill();
            let _ = child.wait().await;
            if let Some(task) = stdout_task {
                task.abort();
            }
            if let Some(task) = stderr_task {
                task.abort();
            }
            Err(FetchErrorPayload {
                kind: ErrorKind::NetworkError,
                detail: format!("yt-dlp metadata fetch timed out after {}s", timeout.as_secs()),
            })
        }
        Outcome::Cancelled => {
            drop(guard);
            let _ = child.start_kill();
            let _ = child.wait().await;
            if let Some(task) = stdout_task {
                task.abort();
            }
            if let Some(task) = stderr_task {
                task.abort();
            }
            Err(FetchErrorPayload {
                kind: ErrorKind::Cancelled,
                detail: "ยกเลิกการดึงข้อมูลแล้ว".to_string(),
            })
        }
    }
}

pub(crate) fn validate_cookies_file_content(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("ไม่พบไฟล์ cookies.txt ที่ระบุ".to_string());
    }
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("ไม่สามารถอ่านไฟล์ cookies.txt ได้: {e}"))?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("ไฟล์ cookies.txt ว่างเปล่า".to_string());
    }
    let has_header = trimmed.lines().any(|line| {
        let l = line.trim();
        l.starts_with("# Netscape HTTP Cookie File") || l.starts_with("# HTTP Cookie File")
    });
    let has_cookie_row = trimmed.lines().any(|line| {
        let l = line.trim();
        !l.is_empty() && !l.starts_with('#') && l.split('\t').count() >= 7
    });
    if !has_header && !has_cookie_row {
        return Err(
            "รูปแบบไฟล์ cookies.txt ไม่ถูกต้อง (ต้องเป็นรูปแบบ Netscape คั่นด้วย Tab)".to_string(),
        );
    }
    Ok(())
}

async fn install_or_update_tool_impl<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    tool_id: ToolId,
    channel_override: Option<YtDlpChannel>,
) -> Result<ToolSnapshot, String> {
    let _update_guard = state.tool_update_lock.lock().await;
    ensure_tool_mutation_allowed(tool_id, state.scheduler.has_active_jobs())?;

    let channel = channel_override.unwrap_or_else(|| {
        state
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ytdlp_channel
            .clone()
    });

    let endpoint = release_endpoint(tool_id, channel.clone());
    let candidate = match check_github_release(
        &state.http_client,
        endpoint,
        tool_id,
        channel,
        None,
        None,
    )
    .await
    .map_err(|e| e.to_string())?
    {
        CheckResult::UpdateAvailable(c) => c,
        _ => return Err(format!("No downloadable release found for {}", tool_id.manifest_key())),
    };

    let staging_dir = state
        .bin_dir
        .join(".staging")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Failed to create staging directory: {e}"))?;
    let _staging_guard = StagingDirGuard(staging_dir.clone());

    let download_path = staging_dir.join(&candidate.asset_name);
    let last_emit = Mutex::new(None::<Instant>);
    let app_for_progress = app.clone();
    let downloaded = download_to_staging(
        &state.http_client,
        &candidate.asset_url,
        &download_path,
        tool_id,
        |progress| {
            let is_complete = progress.total.is_some_and(|t| progress.downloaded >= t);
            let now = Instant::now();
            let should_emit = {
                let mut last = last_emit.lock().unwrap_or_else(|e| e.into_inner());
                let emit = is_complete
                    || last.is_none_or(|prev| now.duration_since(prev) >= PROGRESS_EMIT_INTERVAL);
                if emit {
                    *last = Some(now);
                }
                emit
            };
            if should_emit {
                let _ = app_for_progress.emit(TOOL_UPDATE_PROGRESS_EVENT, &progress);
            }
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let _ = app.emit(
        TOOL_UPDATE_PROGRESS_EVENT,
        UpdateProgress {
            tool_id,
            stage: "verifying".to_string(),
            downloaded,
            total: Some(downloaded),
        },
    );

    let resolved_sha256: Result<Option<String>, String> =
        if let Some(checksum_url) = candidate.checksum_url.as_deref() {
            let fetch_and_parse = async {
                let resp = state
                    .http_client
                    .get(checksum_url)
                    .header(reqwest::header::USER_AGENT, CHECKSUM_USER_AGENT)
                    .send()
                    .await
                    .map_err(|e| format!("Failed to fetch checksum file: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!(
                        "Checksum file request returned HTTP {} for {checksum_url}",
                        resp.status()
                    ));
                }
                let body = resp
                    .text()
                    .await
                    .map_err(|e| format!("Failed to read checksum file: {e}"))?;
                parse_checksum_for_asset(&body, &candidate.asset_name).ok_or_else(|| {
                    format!(
                        "SHA-256 entry for {} not found in checksum file",
                        candidate.asset_name
                    )
                })
            }
            .await;

            match fetch_and_parse {
                Ok(expected) => Ok(Some(expected)),
                Err(checksum_err) => {
                    if let Some(api_digest) = candidate.api_digest_sha256.as_deref() {
                        eprintln!(
                            "Checksum file unavailable for {} ({checksum_err}); falling back to GitHub API digest",
                            candidate.asset_name
                        );
                        Ok(Some(api_digest.to_string()))
                    } else {
                        Err(checksum_err)
                    }
                }
            }
        } else {
            Ok(candidate.api_digest_sha256.clone())
        };

    let verified_sha256 = if let Some(expected) = resolved_sha256? {
        let path_clone = download_path.clone();
        let expected_clone = expected.clone();
        tokio::task::spawn_blocking(move || verify_file_sha256(&path_clone, &expected_clone))
            .await
            .map_err(|e| format!("Checksum verification task failed: {e}"))?
            .map_err(|e| e.to_string())?;
        Some(expected)
    } else {
        if let Some(expected_size) = candidate.asset_size {
            let actual_size = std::fs::metadata(&download_path)
                .map_err(|e| format!("Failed to stat downloaded file: {e}"))?
                .len();
            if actual_size != expected_size {
                return Err(format!(
                    "Downloaded asset size mismatch: expected {expected_size} bytes, got {actual_size} bytes"
                ));
            }
        }
        None
    };

    ensure_tool_mutation_allowed(tool_id, state.scheduler.has_active_jobs())?;

    let _ = app.emit(
        TOOL_UPDATE_PROGRESS_EVENT,
        UpdateProgress {
            tool_id,
            stage: "installing".to_string(),
            downloaded,
            total: Some(downloaded),
        },
    );

    let bin_dir = state.bin_dir.clone();
    let staging_dir_clone = staging_dir.clone();
    let download_path_clone = download_path.clone();
    let app_for_notice = app.clone();

    let installed_keys: Vec<ToolId> = tokio::task::spawn_blocking(move || -> Result<Vec<ToolId>, String> {
        match tool_id {
            ToolId::YtDlp => {
                atomic_swap_binary(&bin_dir, ToolId::YtDlp.exe_name(), &download_path_clone, default_smoke_check)
                    .map_err(|e| e.to_string())?;
                Ok(vec![ToolId::YtDlp])
            }
            ToolId::Deno => {
                let deno_staged = extract_deno_exe(&download_path_clone, &staging_dir_clone)
                    .map_err(|e| e.to_string())?;
                atomic_swap_binary(&bin_dir, ToolId::Deno.exe_name(), &deno_staged, default_smoke_check)
                    .map_err(|e| e.to_string())?;
                Ok(vec![ToolId::Deno])
            }
            ToolId::Ffmpeg | ToolId::Ffprobe => {
                let (ffmpeg_staged, ffprobe_staged) =
                    extract_ffmpeg_pair(&download_path_clone, &staging_dir_clone)
                        .map_err(|e| e.to_string())?;
                // Smoke-check both binaries before mutating either live file.
                default_smoke_check(&ffmpeg_staged).map_err(|e| e.to_string())?;
                default_smoke_check(&ffprobe_staged).map_err(|e| e.to_string())?;

                let ffmpeg_had_prev = bin_dir.join(ToolId::Ffmpeg.exe_name()).is_file();
                atomic_swap_binary(&bin_dir, ToolId::Ffmpeg.exe_name(), &ffmpeg_staged, |_| {
                    Ok(String::new())
                })
                .map_err(|e| e.to_string())?;

                if let Err(err) = atomic_swap_binary(
                    &bin_dir,
                    ToolId::Ffprobe.exe_name(),
                    &ffprobe_staged,
                    |_| Ok(String::new()),
                ) {
                    if ffmpeg_had_prev {
                        match rollback_binary(&bin_dir, ToolId::Ffmpeg.exe_name()) {
                            Ok(_) => {
                                emit_rollback_notice(
                                    &app_for_notice,
                                    ToolId::Ffmpeg,
                                    format!("Rolled back ffmpeg after ffprobe swap failed: {err}"),
                                );
                                return Err(err.to_string());
                            }
                            Err(rollback_err) => {
                                return Err(format!(
                                    "{err} (also failed to roll back ffmpeg: {rollback_err})"
                                ));
                            }
                        }
                    } else {
                        let _ = std::fs::remove_file(bin_dir.join(ToolId::Ffmpeg.exe_name()));
                    }
                    return Err(err.to_string());
                }

                Ok(vec![ToolId::Ffmpeg, ToolId::Ffprobe])
            }
        }
    })
    .await
    .map_err(|e| format!("Tool installation task failed: {e}"))??;

    // Persist manifest ONLY after atomic binary swap succeeds.
    let now = Utc::now().to_rfc3339();
    {
        let mut manifest = state.manifest.lock().unwrap_or_else(|e| e.into_inner());
        for installed_id in installed_keys {
            manifest.tools.insert(
                installed_id.manifest_key().to_string(),
                ToolRecord {
                    version: candidate.version.clone(),
                    channel: candidate.channel.clone(),
                    sha256: verified_sha256.clone(),
                    source_url: candidate.asset_url.clone(),
                    etag: candidate.etag.clone(),
                    last_checked_at: Some(now.clone()),
                    installed_at: Some(now.clone()),
                },
            );
        }
        save_manifest_atomic(&state.bin_dir, &manifest).map_err(|e| e.to_string())?;
    }

    let _ = app.emit(
        TOOL_UPDATE_PROGRESS_EVENT,
        UpdateProgress {
            tool_id,
            stage: "done".to_string(),
            downloaded,
            total: Some(downloaded),
        },
    );

    Ok(snapshot_from_state(state))
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
pub fn save_config(cfg: AppConfig, state: State<'_, AppState>) -> Result<AppConfig, String> {
    let mut normalized = cfg;
    normalized.max_concurrent = normalized.max_concurrent.clamp(1, 4);
    expand_custom_args(&normalized.custom_ytdlp_args)?;
    normalized.rate_limit = normalize_rate_limit(normalized.rate_limit.as_deref())?;

    {
        let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        save_config_atomic(&state.config_path, &normalized).map_err(|e| e.to_string())?;
        *guard = normalized.clone();
    }

    state.scheduler.set_max_concurrent(normalized.max_concurrent);
    state.scheduler.set_ytdlp_resolver(make_ytdlp_resolver(
        Arc::clone(&state.config),
        state.bin_dir.clone(),
    ));
    Ok(normalized)
}

#[tauri::command]
pub fn scan_tools(state: State<'_, AppState>) -> ToolSnapshot {
    snapshot_from_state(&state)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ToolCheckPlan<'a> {
    Skip {
        cached_version: Option<String>,
    },
    Fetch {
        current_version: Option<&'a str>,
        prev_etag: Option<&'a str>,
    },
}

fn channel_label(channel: &YtDlpChannel) -> &'static str {
    match channel {
        YtDlpChannel::Stable => "stable",
        YtDlpChannel::Nightly => "nightly",
    }
}

fn plan_tool_check<'a>(
    tool_id: ToolId,
    channel: &YtDlpChannel,
    record: Option<&'a ToolRecord>,
    force: bool,
    now_rfc3339: &str,
) -> ToolCheckPlan<'a> {
    let channel_changed = tool_id == ToolId::YtDlp
        && record
            .and_then(|r| r.channel.as_deref())
            .is_some_and(|prev| prev != channel_label(channel));

    if !force
        && !channel_changed
        && !should_check_now(
            record.and_then(|r| r.last_checked_at.as_deref()),
            now_rfc3339,
        )
    {
        return ToolCheckPlan::Skip {
            cached_version: record.map(|r| r.version.clone()).filter(|v| !v.is_empty()),
        };
    }

    if channel_changed {
        ToolCheckPlan::Fetch {
            current_version: None,
            prev_etag: None,
        }
    } else {
        ToolCheckPlan::Fetch {
            current_version: record.map(|r| r.version.as_str()).filter(|v| !v.is_empty()),
            prev_etag: if force {
                None
            } else {
                record.and_then(|r| r.etag.as_deref())
            },
        }
    }
}

fn apply_tool_check_result(entry: &mut ToolRecord, result: &CheckResult, now_rfc3339: &str) {
    match result {
        CheckResult::UpdateAvailable(_) => {
            // Do not overwrite etag or advance last_checked_at until the update is actually
            // installed, so restarting the app won't hit 304 Not Modified and silence it.
        }
        CheckResult::NotModified | CheckResult::UpToDate { .. } => {
            entry.last_checked_at = Some(now_rfc3339.to_string());
        }
    }
}

#[tauri::command]
pub async fn check_tool_updates(
    force: bool,
    state: State<'_, AppState>,
) -> Result<Vec<CheckResult>, String> {
    let channel = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ytdlp_channel
        .clone();
    let now = Utc::now().to_rfc3339();
    let targets = [ToolId::YtDlp, ToolId::Ffmpeg, ToolId::Deno];
    let mut results = Vec::with_capacity(targets.len());
    let mut errors = Vec::new();
    let mut checked_count = 0usize;

    for tool_id in targets {
        let record = state
            .manifest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tools
            .get(tool_id.manifest_key())
            .cloned();

        let (current_version, prev_etag) =
            match plan_tool_check(tool_id, &channel, record.as_ref(), force, &now) {
                ToolCheckPlan::Skip { cached_version } => {
                    if let Some(version) = cached_version {
                        results.push(CheckResult::UpToDate { version });
                    } else {
                        results.push(CheckResult::NotModified);
                    }
                    continue;
                }
                ToolCheckPlan::Fetch {
                    current_version,
                    prev_etag,
                } => (current_version, prev_etag),
            };

        checked_count += 1;
        let result = match check_github_release(
            &state.http_client,
            release_endpoint(tool_id, channel.clone()),
            tool_id,
            channel.clone(),
            current_version,
            prev_etag,
        )
        .await
        {
            Ok(res) => res,
            Err(err) => {
                let msg = format!("{}: {err}", tool_id.manifest_key());
                eprintln!("Tool update check failed for {msg}");
                errors.push(msg);
                continue;
            }
        };

        {
            let mut manifest = state.manifest.lock().unwrap_or_else(|e| e.into_inner());
            let entry = manifest
                .tools
                .entry(tool_id.manifest_key().to_string())
                .or_default();
            apply_tool_check_result(entry, &result, &now);
            save_manifest_atomic(&state.bin_dir, &manifest).map_err(|e| e.to_string())?;
        }

        results.push(result);
    }

    if checked_count > 0 && errors.len() == checked_count {
        return Err(errors.join("; "));
    }

    Ok(results)
}

#[tauri::command]
pub async fn install_or_update_tool(
    tool_id: ToolId,
    channel: Option<YtDlpChannel>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ToolSnapshot, String> {
    install_or_update_tool_impl(&app, &state, tool_id, channel).await
}

#[tauri::command]
pub async fn rollback_tool(
    tool_id: ToolId,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ToolSnapshot, String> {
    let _update_guard = state.tool_update_lock.lock().await;
    ensure_tool_mutation_allowed(tool_id, state.scheduler.has_active_jobs())?;

    let bin_dir = state.bin_dir.clone();
    let rolled_back_ids = tokio::task::spawn_blocking(move || -> Result<Vec<(ToolId, String)>, ToolError> {
        let mut restored = Vec::new();
        let target_path = rollback_binary(&bin_dir, tool_id.exe_name())?;
        let version = default_smoke_check(&target_path).unwrap_or_default();
        restored.push((tool_id, version));

        if matches!(tool_id, ToolId::Ffmpeg)
            && bin_dir.join(ToolId::Ffprobe.prev_exe_name()).is_file()
        {
            if let Ok(ffprobe_path) = rollback_binary(&bin_dir, ToolId::Ffprobe.exe_name()) {
                let v = default_smoke_check(&ffprobe_path).unwrap_or_default();
                restored.push((ToolId::Ffprobe, v));
            }
        }
        Ok(restored)
    })
    .await
    .map_err(|e| format!("Rollback task failed: {e}"))?
    .map_err(|e| e.to_string())?;

    let now = Utc::now().to_rfc3339();
    {
        let mut manifest = state.manifest.lock().unwrap_or_else(|e| e.into_inner());
        for (id, version) in rolled_back_ids {
            let entry = manifest.tools.entry(id.manifest_key().to_string()).or_default();
            entry.version = version;
            entry.sha256 = None;
            entry.etag = None;
            entry.installed_at = Some(now.clone());
        }
        save_manifest_atomic(&state.bin_dir, &manifest).map_err(|e| e.to_string())?;
    }

    emit_rollback_notice(&app, tool_id, "Rolled back to previous binary".to_string());
    Ok(snapshot_from_state(&state))
}

#[tauri::command]
pub async fn fetch_media(
    url: String,
    include_playlist: bool,
    state: State<'_, AppState>,
) -> Result<MediaInfo, FetchErrorPayload> {
    let cfg = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    let ytdlp_path = resolve_tool(
        ToolId::YtDlp,
        &cfg.custom_paths,
        &state.bin_dir,
        system_path_lookup,
    )
    .map(|r| r.path)
    .ok_or_else(|| FetchErrorPayload {
        kind: ErrorKind::Unknown,
        detail: "yt-dlp executable not found".to_string(),
    })?;

    let ffmpeg_dir = resolve_ffmpeg_dir(&cfg.custom_paths, &state.bin_dir);
    let js_runtime = resolve_js_runtime(&cfg.custom_paths, &state.bin_dir, system_path_lookup);

    let args = build_fetch_args(
        &url,
        include_playlist,
        ffmpeg_dir.as_deref(),
        js_runtime.as_ref(),
        false,
        cfg.cookies_browser.clone(),
        cfg.cookies_file.as_deref(),
    );

    let seq = state.fetch_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
    {
        let mut slot = state
            .active_fetch_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, prev_tx)) = slot.replace((seq, cancel_tx)) {
            prev_tx.send_replace(true);
        }
    }
    let _fetch_guard = ActiveFetchGuard {
        slot: Arc::clone(&state.active_fetch_cancel),
        seq,
    };

    let (ok, stdout, stderr) =
        run_fetch_cancellable(&ytdlp_path, &args, &mut cancel_rx, FETCH_MEDIA_TIMEOUT).await?;
    let (ok, stdout, stderr) = if !ok
        && classify_stderr(&stderr) == ErrorKind::UnsupportedJsRuntimeFlag
        && js_runtime.is_some()
    {
        let retry_args = build_fetch_args(
            &url,
            include_playlist,
            ffmpeg_dir.as_deref(),
            js_runtime.as_ref(),
            true,
            cfg.cookies_browser,
            cfg.cookies_file.as_deref(),
        );
        run_fetch_cancellable(&ytdlp_path, &retry_args, &mut cancel_rx, FETCH_MEDIA_TIMEOUT)
            .await?
    } else {
        (ok, stdout, stderr)
    };

    if !ok {
        let kind = classify_stderr(&stderr);
        return Err(FetchErrorPayload {
            kind,
            detail: stderr.trim().to_string(),
        });
    }

    adapt_media_info(&stdout, &url).map_err(|err| FetchErrorPayload {
        kind: ErrorKind::ExtractorBroken,
        detail: format!("Failed to parse yt-dlp metadata JSON: {err}"),
    })
}

#[tauri::command]
pub fn cancel_fetch(state: State<'_, AppState>) -> bool {
    let slot = state
        .active_fetch_cancel
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((_, tx)) = slot.as_ref() {
        tx.send_replace(true);
        true
    } else {
        false
    }
}

#[tauri::command]
pub async fn test_cookies(
    cookies_browser: Option<CookiesBrowser>,
    cookies_file: Option<PathBuf>,
    state: State<'_, AppState>,
) -> Result<CookieTestResult, String> {
    if cookies_browser.is_none() && cookies_file.is_none() {
        return Ok(CookieTestResult {
            ok: false,
            kind: None,
            message: "ยังไม่ได้เลือกแหล่ง Cookies".to_string(),
            detail: String::new(),
        });
    }

    if let Some(ref path) = cookies_file {
        if let Err(msg) = validate_cookies_file_content(path) {
            return Ok(CookieTestResult {
                ok: false,
                kind: Some(ErrorKind::CookieAccessError),
                message: msg,
                detail: String::new(),
            });
        }
    }

    let cfg = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(ytdlp_path) = resolve_tool(
        ToolId::YtDlp,
        &cfg.custom_paths,
        &state.bin_dir,
        system_path_lookup,
    )
    .map(|r| r.path) else {
        return Ok(CookieTestResult {
            ok: false,
            kind: Some(ErrorKind::Unknown),
            message: "ไม่พบ yt-dlp สำหรับทดสอบ Cookies".to_string(),
            detail: String::new(),
        });
    };

    let ffmpeg_dir = resolve_ffmpeg_dir(&cfg.custom_paths, &state.bin_dir);
    let js_runtime = resolve_js_runtime(&cfg.custom_paths, &state.bin_dir, system_path_lookup);
    let probe_url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
    let args = build_fetch_args(
        probe_url,
        false,
        ffmpeg_dir.as_deref(),
        js_runtime.as_ref(),
        false,
        cookies_browser.clone(),
        cookies_file.as_deref(),
    );

    let (_tx, mut rx) = tokio::sync::watch::channel(false);
    let (ok, _stdout, stderr) =
        match run_fetch_cancellable(&ytdlp_path, &args, &mut rx, TEST_COOKIES_TIMEOUT).await {
            Ok(res) => res,
            Err(err) => {
                return Ok(CookieTestResult {
                    ok: false,
                    kind: Some(err.kind),
                    message: "ทดสอบ Cookies ไม่สำเร็จ".to_string(),
                    detail: err.detail,
                });
            }
        };

    let (ok, _stdout, stderr) = if !ok
        && classify_stderr(&stderr) == ErrorKind::UnsupportedJsRuntimeFlag
        && js_runtime.is_some()
    {
        let retry_args = build_fetch_args(
            probe_url,
            false,
            ffmpeg_dir.as_deref(),
            js_runtime.as_ref(),
            true,
            cookies_browser,
            cookies_file.as_deref(),
        );
        match run_fetch_cancellable(&ytdlp_path, &retry_args, &mut rx, TEST_COOKIES_TIMEOUT).await {
            Ok(res) => res,
            Err(err) => {
                return Ok(CookieTestResult {
                    ok: false,
                    kind: Some(err.kind),
                    message: "ทดสอบ Cookies ไม่สำเร็จ".to_string(),
                    detail: err.detail,
                });
            }
        }
    } else {
        (ok, _stdout, stderr)
    };

    if ok {
        Ok(CookieTestResult {
            ok: true,
            kind: None,
            message: "อ่าน Cookies สำเร็จและพร้อมใช้งาน".to_string(),
            detail: String::new(),
        })
    } else {
        let kind = classify_stderr(&stderr);
        let message = match kind {
            ErrorKind::CookieAccessError => "อ่าน Cookies จากเบราว์เซอร์ไม่สำเร็จ".to_string(),
            ErrorKind::AuthRequired => "Cookies อาจหมดอายุหรือไม่สามารถยืนยันตัวตนได้".to_string(),
            ErrorKind::NetworkError => "เชื่อมต่อเครือข่ายเพื่อทดสอบ Cookies ไม่สำเร็จ".to_string(),
            _ => "ทดสอบ Cookies ไม่สำเร็จ".to_string(),
        };
        Ok(CookieTestResult {
            ok: false,
            kind: Some(kind),
            message,
            detail: stderr.trim().to_string(),
        })
    }
}

#[tauri::command]
pub async fn get_thumbnail(url: String, state: State<'_, AppState>) -> Result<String, String> {
    let bytes = state
        .thumb_cache
        .fetch_or_get(&state.http_client, &url)
        .await?;
    let mime = detect_image_mime(&bytes);
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

#[tauri::command]
pub async fn enqueue_download(
    items: Vec<EnqueueItem>,
    state: State<'_, AppState>,
) -> Result<Vec<DownloadJob>, String> {
    let cfg = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let ffmpeg_dir = resolve_ffmpeg_dir(&cfg.custom_paths, &state.bin_dir);
    let js_runtime = resolve_js_runtime(&cfg.custom_paths, &state.bin_dir, system_path_lookup);

    let mut jobs = Vec::with_capacity(items.len());
    for item in items {
        format_download_section(item.clip_start.as_deref(), item.clip_end.as_deref())?;
        let req = DownloadRequest {
            url: item.url,
            preset: item.preset,
            format_expr: item.format_expr,
            container_override: item.container_override,
            output_dir: cfg.output_dir.clone(),
            filename_template: cfg.filename_template.clone(),
            is_playlist_item: item.is_playlist_item,
            playlist_title: item.playlist_title,
            write_subs: item.write_subs,
            sub_langs: item.sub_langs,
            cookies_browser: cfg.cookies_browser.clone(),
            cookies_file: cfg.cookies_file.clone(),
            custom_args: cfg.custom_ytdlp_args.clone(),
            ffmpeg_dir: ffmpeg_dir.clone(),
            js_runtime: js_runtime.clone(),
            disable_js_runtime_flag: false,
            clip_start: item.clip_start,
            clip_end: item.clip_end,
            embed_metadata: item.embed_metadata,
            sponsorblock_remove: item.sponsorblock_remove,
            rate_limit: cfg.rate_limit.clone(),
        };
        jobs.push(state.scheduler.enqueue(item.title, item.format_label, req));
    }

    Ok(jobs)
}

#[tauri::command]
pub fn list_jobs(state: State<'_, AppState>) -> Vec<DownloadJob> {
    state.scheduler.list_jobs()
}

#[tauri::command]
pub fn cancel_job(job_id: String, state: State<'_, AppState>) -> bool {
    state.scheduler.cancel_job(&job_id)
}

#[tauri::command]
pub fn remove_job(job_id: String, state: State<'_, AppState>) -> bool {
    state.scheduler.remove_job(&job_id)
}

#[tauri::command]
pub fn clear_finished(state: State<'_, AppState>) {
    state.scheduler.clear_finished();
}

#[tauri::command]
pub fn hide_to_tray(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub async fn quit_app(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.is_quitting.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    state.scheduler.cancel_all_and_wait().await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn retry_with_ytdlp_update(
    job_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let job = state
        .scheduler
        .list_jobs()
        .into_iter()
        .find(|j| j.id == job_id)
        .ok_or_else(|| format!("Job not found: {job_id}"))?;

    if job.status.is_active() {
        return Err("Cannot retry an active job.".to_string());
    }

    let (title, format_label, mut req) = (job.title, job.format_label, job.request);
    install_or_update_tool_impl(&app, &state, ToolId::YtDlp, None).await?;

    let custom = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .custom_paths
        .clone();
    req.ffmpeg_dir = resolve_ffmpeg_dir(&custom, &state.bin_dir);
    req.js_runtime = resolve_js_runtime(&custom, &state.bin_dir, system_path_lookup);
    req.disable_js_runtime_flag = false;

    state.scheduler.enqueue(title, format_label, req);
    Ok(())
}

#[tauri::command]
pub fn open_output_file(path: String, app: AppHandle) -> Result<(), String> {
    let target = Path::new(&path);
    if !target.exists() {
        return Err(format!("File does not exist: {path}"));
    }
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("Failed to open file: {e}"))
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let target = Path::new(&path);
    if !target.exists() {
        return Err(format!("Path does not exist: {path}"));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let sanitized = target.to_string_lossy().replace('"', "");
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{sanitized}\""))
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| format!("Failed to reveal file in Finder: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let dir = target.parent().unwrap_or(target);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Failed to open containing folder: {e}"))?;
        Ok(())
    }
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<AppUpdateInfo>, String> {
    app_updater::check_app_update(&app, state.updater_enabled).await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    app_updater::install_app_update(&app, state.updater_enabled, || {
        state.scheduler.has_active_jobs()
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn active_job_gate_blocks_ytdlp_ffmpeg_and_ffprobe() {
        assert!(ensure_tool_mutation_allowed(ToolId::YtDlp, true).is_err());
        assert!(ensure_tool_mutation_allowed(ToolId::Ffmpeg, true).is_err());
        assert!(ensure_tool_mutation_allowed(ToolId::Ffprobe, true).is_err());
        assert!(ensure_tool_mutation_allowed(ToolId::YtDlp, false).is_ok());
        assert!(ensure_tool_mutation_allowed(ToolId::Ffmpeg, false).is_ok());
        assert!(ensure_tool_mutation_allowed(ToolId::Deno, true).is_ok());
    }

    #[test]
    fn parse_checksum_for_asset_supports_multi_and_single_hash_files() {
        let multi = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp.exe\n";
        assert_eq!(
            parse_checksum_for_asset(multi, "yt-dlp.exe").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let single = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\n";
        assert_eq!(
            parse_checksum_for_asset(single, "deno-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        let mismatch_multi =
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  other.exe\n";
        assert_eq!(parse_checksum_for_asset(mismatch_multi, "yt-dlp.exe"), None);
    }

    #[test]
    fn parse_checksum_for_asset_parses_powershell_get_filehash_format() {
        let ps = "\r\nAlgorithm : SHA256\r\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\r\nPath      : C:\\a\\deno\\deno\\target\\release\\deno-x86_64-pc-windows-msvc.zip\r\n\r\n";
        assert_eq!(
            parse_checksum_for_asset(ps, "deno-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade")
        );
    }

    #[test]
    fn parse_checksum_for_asset_rejects_powershell_format_with_wrong_algorithm_or_asset() {
        let wrong_algo = "\nAlgorithm : SHA1\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\nPath      : C:\\a\\deno-x86_64-pc-windows-msvc.zip\n";
        assert_eq!(
            parse_checksum_for_asset(wrong_algo, "deno-x86_64-pc-windows-msvc.zip"),
            None
        );
        let wrong_asset = "\nAlgorithm : SHA256\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\nPath      : C:\\a\\other-archive.zip\n";
        assert_eq!(
            parse_checksum_for_asset(wrong_asset, "deno-x86_64-pc-windows-msvc.zip"),
            None
        );
    }

    #[test]
    fn detect_image_mime_identifies_common_formats() {
        assert_eq!(detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(detect_image_mime(&[0x89, 0x50, 0x4E, 0x47, 0x0D]), "image/png");
        assert_eq!(detect_image_mime(b"RIFF\x00\x00\x00\x00WEBP"), "image/webp");
        assert_eq!(detect_image_mime(b"GIF89a"), "image/gif");
    }

    #[test]
    fn staging_dir_guard_cleans_up_on_drop() {
        let dir = TempDir::new().unwrap();
        let staging = dir.path().join("staging-job");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("partial.bin"), b"data").unwrap();
        {
            let _guard = StagingDirGuard(staging.clone());
        }
        assert!(!staging.exists());
    }

    #[test]
    fn plan_tool_check_bypasses_throttle_and_clears_etag_on_channel_switch() {
        let now = "2026-12-19T12:00:00Z";
        let recent = "2026-12-19T11:00:00Z";
        let record = ToolRecord {
            version: "2026.12.01".to_string(),
            channel: Some("stable".to_string()),
            sha256: None,
            source_url: "https://example.invalid/yt-dlp.exe".to_string(),
            etag: Some("\"etag-stable\"".to_string()),
            last_checked_at: Some(recent.to_string()),
            installed_at: Some(recent.to_string()),
        };

        // Same channel within 24h skips network check.
        assert_eq!(
            plan_tool_check(ToolId::YtDlp, &YtDlpChannel::Stable, Some(&record), false, now),
            ToolCheckPlan::Skip {
                cached_version: Some("2026.12.01".to_string()),
            }
        );

        // Switching stable -> nightly bypasses throttle and clears current_version & prev_etag.
        assert_eq!(
            plan_tool_check(ToolId::YtDlp, &YtDlpChannel::Nightly, Some(&record), false, now),
            ToolCheckPlan::Fetch {
                current_version: None,
                prev_etag: None,
            }
        );

        // Force on same channel clears prev_etag but keeps current_version.
        assert_eq!(
            plan_tool_check(ToolId::YtDlp, &YtDlpChannel::Stable, Some(&record), true, now),
            ToolCheckPlan::Fetch {
                current_version: Some("2026.12.01"),
                prev_etag: None,
            }
        );

        // Non-yt-dlp tools ignore channel field.
        assert_eq!(
            plan_tool_check(ToolId::Ffmpeg, &YtDlpChannel::Nightly, Some(&record), false, now),
            ToolCheckPlan::Skip {
                cached_version: Some("2026.12.01".to_string()),
            }
        );
    }

    #[test]
    fn apply_tool_check_result_persists_etag_and_preserves_throttle_on_update() {
        use crate::tools::updater::UpdateCandidate;

        let now = "2026-12-19T12:00:00Z";
        let prev_checked = "2026-12-18T10:00:00Z";
        let mut record = ToolRecord {
            version: "2026.12.01".to_string(),
            channel: Some("stable".to_string()),
            sha256: None,
            source_url: "https://example.invalid/yt-dlp.exe".to_string(),
            etag: Some("\"etag-old\"".to_string()),
            last_checked_at: Some(prev_checked.to_string()),
            installed_at: Some(prev_checked.to_string()),
        };

        let update = CheckResult::UpdateAvailable(UpdateCandidate {
            tool_id: ToolId::YtDlp,
            version: "2026.12.19".to_string(),
            channel: Some("stable".to_string()),
            asset_name: "yt-dlp.exe".to_string(),
            asset_url: "https://example.invalid/yt-dlp-new.exe".to_string(),
            asset_size: Some(1234),
            checksum_url: None,
            api_digest_sha256: None,
            etag: Some("\"etag-new\"".to_string()),
        });
        apply_tool_check_result(&mut record, &update, now);
        assert_eq!(record.etag.as_deref(), Some("\"etag-old\""));
        assert_eq!(record.last_checked_at.as_deref(), Some(prev_checked));

        // NotModified keeps existing etag and advances last_checked_at.
        apply_tool_check_result(&mut record, &CheckResult::NotModified, now);
        assert_eq!(record.etag.as_deref(), Some("\"etag-old\""));
        assert_eq!(record.last_checked_at.as_deref(), Some(now));

        // UpToDate keeps existing etag and advances last_checked_at.
        let later = "2026-12-20T12:00:00Z";
        apply_tool_check_result(
            &mut record,
            &CheckResult::UpToDate {
                version: "2026.12.01".to_string(),
            },
            later,
        );
        assert_eq!(record.etag.as_deref(), Some("\"etag-old\""));
        assert_eq!(record.last_checked_at.as_deref(), Some(later));
    }

    #[test]
    fn validate_cookies_file_content_checks_existence_and_format() {
        let dir = TempDir::new().unwrap();

        let missing = dir.path().join("missing.txt");
        assert!(validate_cookies_file_content(&missing).is_err());

        let empty = dir.path().join("empty.txt");
        std::fs::write(&empty, "   \n").unwrap();
        assert!(validate_cookies_file_content(&empty).is_err());

        let invalid = dir.path().join("invalid.txt");
        std::fs::write(&invalid, "just some random text without tabs").unwrap();
        assert!(validate_cookies_file_content(&invalid).is_err());

        let valid_header = dir.path().join("header.txt");
        std::fs::write(&valid_header, "# Netscape HTTP Cookie File\n").unwrap();
        assert!(validate_cookies_file_content(&valid_header).is_ok());

        let valid_row = dir.path().join("row.txt");
        std::fs::write(
            &valid_row,
            ".youtube.com\tTRUE\t/\tTRUE\t1800000000\tSID\tabcdef\n",
        )
        .unwrap();
        assert!(validate_cookies_file_content(&valid_row).is_ok());
    }
}
