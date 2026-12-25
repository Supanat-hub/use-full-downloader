import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppUpdateInfo,
  CheckResult,
  CookiesBrowser,
  CookieTestResult,
  DownloadJob,
  EnqueueItem,
  MediaInfo,
  ToolId,
  ToolRollbackNotice,
  ToolSnapshot,
  UpdateProgress,
  YtDlpChannel,
} from "./types";

export const EVENTS = {
  QUEUE_JOB_UPDATED: "queue-job-updated",
  TOOL_UPDATE_PROGRESS: "tool-update-progress",
  TOOL_ROLLBACK_NOTICE: "tool-rollback-notice",
  APP_UPDATE_AVAILABLE: "app-update-available",
  CLOSE_CONFIRM_REQUESTED: "close-confirm-requested",
} as const;

export function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export function saveConfig(cfg: AppConfig): Promise<AppConfig> {
  return invoke<AppConfig>("save_config", { cfg });
}

export function scanTools(): Promise<ToolSnapshot> {
  return invoke<ToolSnapshot>("scan_tools");
}

export function checkToolUpdates(force: boolean): Promise<CheckResult[]> {
  return invoke<CheckResult[]>("check_tool_updates", { force });
}

export function installOrUpdateTool(
  toolId: ToolId,
  channel: YtDlpChannel | null = null,
): Promise<ToolSnapshot> {
  return invoke<ToolSnapshot>("install_or_update_tool", { toolId, channel });
}

export function rollbackTool(toolId: ToolId): Promise<ToolSnapshot> {
  return invoke<ToolSnapshot>("rollback_tool", { toolId });
}

export function fetchMedia(
  url: string,
  includePlaylist = false,
): Promise<MediaInfo> {
  return invoke<MediaInfo>("fetch_media", { url, includePlaylist });
}

export function cancelFetch(): Promise<boolean> {
  return invoke<boolean>("cancel_fetch");
}

export function testCookies(
  cookiesBrowser: CookiesBrowser | null,
  cookiesFile: string | null,
): Promise<CookieTestResult> {
  return invoke<CookieTestResult>("test_cookies", {
    cookiesBrowser,
    cookiesFile,
  });
}

export function getThumbnail(url: string): Promise<string> {
  return invoke<string>("get_thumbnail", { url });
}

export function enqueueDownload(items: EnqueueItem[]): Promise<DownloadJob[]> {
  return invoke<DownloadJob[]>("enqueue_download", { items });
}

export function listJobs(): Promise<DownloadJob[]> {
  return invoke<DownloadJob[]>("list_jobs");
}

export function cancelJob(jobId: string): Promise<boolean> {
  return invoke<boolean>("cancel_job", { jobId });
}

export function removeJob(jobId: string): Promise<boolean> {
  return invoke<boolean>("remove_job", { jobId });
}

export function clearFinished(): Promise<void> {
  return invoke<void>("clear_finished");
}

export function hideToTray(): Promise<void> {
  return invoke<void>("hide_to_tray");
}

export function quitApp(): Promise<void> {
  return invoke<void>("quit_app");
}

export function retryWithYtDlpUpdate(jobId: string): Promise<void> {
  return invoke<void>("retry_with_ytdlp_update", { jobId });
}

export function openOutputFile(path: string): Promise<void> {
  return invoke<void>("open_output_file", { path });
}

export function revealInExplorer(path: string): Promise<void> {
  return invoke<void>("reveal_in_explorer", { path });
}

export function checkAppUpdate(): Promise<AppUpdateInfo | null> {
  return invoke<AppUpdateInfo | null>("check_app_update");
}

export function installAppUpdate(): Promise<void> {
  return invoke<void>("install_app_update");
}

export function onQueueJobUpdated(
  handler: (job: DownloadJob) => void,
): Promise<UnlistenFn> {
  return listen<DownloadJob>(EVENTS.QUEUE_JOB_UPDATED, (event) => {
    handler(event.payload);
  });
}

export function onToolUpdateProgress(
  handler: (progress: UpdateProgress) => void,
): Promise<UnlistenFn> {
  return listen<UpdateProgress>(EVENTS.TOOL_UPDATE_PROGRESS, (event) => {
    handler(event.payload);
  });
}

export function onToolRollbackNotice(
  handler: (notice: ToolRollbackNotice) => void,
): Promise<UnlistenFn> {
  return listen<ToolRollbackNotice>(EVENTS.TOOL_ROLLBACK_NOTICE, (event) => {
    handler(event.payload);
  });
}

export function onAppUpdateAvailable(
  handler: (info: AppUpdateInfo) => void,
): Promise<UnlistenFn> {
  return listen<AppUpdateInfo>(EVENTS.APP_UPDATE_AVAILABLE, (event) => {
    handler(event.payload);
  });
}

export function onCloseConfirmRequested(handler: () => void): Promise<UnlistenFn> {
  return listen(EVENTS.CLOSE_CONFIRM_REQUESTED, () => {
    handler();
  });
}
