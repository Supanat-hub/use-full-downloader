export type UiMode = "simple" | "advanced";

export type ThemeMode = "auto" | "light" | "dark";

export type CloseBehavior = "hide_to_tray" | "ask" | "quit";

export type DefaultPreset =
  | "best_mp4"
  | "best_mkv"
  | "p1080"
  | "p720"
  | "audio_m4a"
  | "audio_mp3";

export type YtDlpChannel = "stable" | "nightly";

export type CookiesBrowser = "chrome" | "edge" | "firefox" | "brave";

export interface CustomToolPaths {
  ytdlp: string | null;
  ffmpeg: string | null;
  deno: string | null;
  node: string | null;
}

export interface AppConfig {
  output_dir: string;
  ui_mode: UiMode;
  theme: ThemeMode;
  max_concurrent: number;
  default_preset: DefaultPreset;
  ytdlp_channel: YtDlpChannel;
  cookies_browser: CookiesBrowser | null;
  cookies_file: string | null;
  custom_paths: CustomToolPaths;
  filename_template: string;
  custom_ytdlp_args: string[];
  close_behavior: CloseBehavior;
  notify_on_complete: boolean;
  embed_metadata: boolean;
  sponsorblock_remove: boolean;
  rate_limit: string | null;
}

export interface CookieTestResult {
  ok: boolean;
  kind: ErrorKind | null;
  message: string;
  detail: string;
}

export type ToolId = "yt_dlp" | "ffmpeg" | "ffprobe" | "deno";

export type ToolSource = "custom" | "managed" | "system_path";

export type JsRuntimeKind = "deno" | "node";

export interface ResolvedJsRuntime {
  kind: JsRuntimeKind;
  path: string;
  source: ToolSource;
}

export interface UpdateCandidate {
  tool_id: ToolId;
  version: string;
  channel: string | null;
  asset_name: string;
  asset_url: string;
  asset_size: number | null;
  checksum_url: string | null;
  api_digest_sha256: string | null;
  etag: string | null;
}

export type CheckResult =
  | { status: "not_modified" }
  | { status: "up_to_date"; version: string }
  | ({ status: "update_available" } & UpdateCandidate);

export interface UpdateProgress {
  tool_id: ToolId;
  stage: string;
  downloaded: number;
  total: number | null;
}

export interface ToolStatusItem {
  id: ToolId;
  path: string | null;
  source: ToolSource | null;
  version: string | null;
  channel: string | null;
  has_rollback: boolean;
  last_checked_at: string | null;
  sha256: string | null;
}

export interface ToolSnapshot {
  ytdlp: ToolStatusItem;
  ffmpeg: ToolStatusItem;
  ffprobe: ToolStatusItem;
  deno: ToolStatusItem;
  js_runtime: ResolvedJsRuntime | null;
  needs_setup: boolean;
}

export interface ToolRollbackNotice {
  tool_id: ToolId;
  reason: string;
}

export type ErrorKind =
  | "extractor_broken"
  | "auth_required"
  | "cookie_access_error"
  | "rate_limited"
  | "network_error"
  | "disk_full"
  | "unsupported_js_runtime_flag"
  | "cancelled"
  | "unknown";

export interface FetchErrorPayload {
  kind: ErrorKind;
  detail: string;
}

export interface FormatOption {
  format_id: string;
  ext: string;
  label: string;
  height: number | null;
  fps: number | null;
  filesize: number | null;
  vcodec: string | null;
  acodec: string | null;
  tbr: number | null;
  abr: number | null;
  is_audio_only: boolean;
  is_video_only: boolean;
}

export interface PlaylistEntry {
  id: string;
  title: string;
  url: string;
  uploader: string | null;
  duration: number | null;
  thumbnail_url: string | null;
}

export interface MediaInfo {
  id: string;
  title: string;
  uploader: string;
  duration: number | null;
  thumbnail_url: string | null;
  extractor: string;
  webpage_url: string;
  is_playlist: boolean;
  playlist_count: number | null;
  has_mixed_playlist: boolean;
  formats: FormatOption[];
  entries: PlaylistEntry[];
}

export interface DownloadRequest {
  url: string;
  preset: DefaultPreset | null;
  format_expr: string | null;
  container_override: string | null;
  output_dir: string;
  filename_template: string;
  is_playlist_item: boolean;
  playlist_title: string | null;
  write_subs: boolean;
  sub_langs: string | null;
  cookies_browser: CookiesBrowser | null;
  cookies_file: string | null;
  custom_args: string[];
  ffmpeg_dir: string | null;
  js_runtime: ResolvedJsRuntime | null;
  disable_js_runtime_flag: boolean;
  clip_start: string | null;
  clip_end: string | null;
  embed_metadata: boolean;
  sponsorblock_remove: boolean;
  rate_limit: string | null;
}

export type JobStatus =
  | { type: "queued" }
  | { type: "fetching" }
  | { type: "downloading" }
  | { type: "post_processing" }
  | { type: "done" }
  | { type: "cancelled" }
  | { type: "failed"; kind: ErrorKind; message: string; raw_stderr: string };

export interface DownloadJob {
  id: string;
  url: string;
  title: string;
  format_label: string;
  status: JobStatus;
  progress: number;
  downloaded: number;
  total: number | null;
  speed: number | null;
  eta: number | null;
  output_path: string | null;
  stream_index: number;
  stream_label: string | null;
  request: DownloadRequest;
}

export interface EnqueueItem {
  url: string;
  title: string;
  format_label: string;
  preset: DefaultPreset | null;
  format_expr: string | null;
  container_override: string | null;
  is_playlist_item: boolean;
  playlist_title: string | null;
  write_subs: boolean;
  sub_langs: string | null;
  clip_start: string | null;
  clip_end: string | null;
  embed_metadata: boolean;
  sponsorblock_remove: boolean;
}

export interface AppUpdateInfo {
  version: string;
  current_version: string;
  body: string | null;
  date: string | null;
}

export type RecoveryAction =
  | "update_ytdlp"
  | "open_cookies"
  | "change_dir"
  | "retry"
  | "none";

export type DrawerName = "none" | "settings" | "tools";
