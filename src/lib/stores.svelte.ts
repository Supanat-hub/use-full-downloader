import type { UnlistenFn } from "@tauri-apps/api/event";
import { pruneResolvedToolUpdates } from "./format";
import * as ipc from "./ipc";
import type {
  AppConfig,
  AppUpdateInfo,
  CheckResult,
  DefaultPreset,
  DownloadJob,
  DrawerName,
  EnqueueItem,
  FetchErrorPayload,
  MediaInfo,
  PlaylistEntry,
  ThemeMode,
  ToolId,
  ToolSnapshot,
  UiMode,
  UpdateProgress,
  YtDlpChannel,
} from "./types";

export interface NoticeBanner {
  kind: "info" | "warn" | "error" | "ok";
  message: string;
}

export interface IntakeState {
  url: string;
  loading: boolean;
  error: FetchErrorPayload | null;
  media: MediaInfo | null;
  includePlaylist: boolean;
  thumbnailDataUrl: string | null;
  thumbnailLoading: boolean;
  showPlaylistPicker: boolean;
}

export interface PresetOptionMeta {
  id: DefaultPreset;
  label: string;
  detail: string;
}

export const PRESET_OPTIONS: readonly PresetOptionMeta[] = [
  { id: "best_mp4", label: "Best MP4", detail: "สูงสุด · MP4" },
  { id: "best_mkv", label: "Best MKV", detail: "สูงสุด · MKV" },
  { id: "p1080", label: "1080p", detail: "Full HD · MP4" },
  { id: "p720", label: "720p", detail: "HD · MP4" },
  { id: "audio_m4a", label: "Audio M4A", detail: "เสียงต้นฉบับ" },
  { id: "audio_mp3", label: "Audio MP3", detail: "เสียง 192k" },
];

export function presetLabel(preset: DefaultPreset): string {
  return PRESET_OPTIONS.find((item) => item.id === preset)?.label ?? preset;
}

export function playlistEntryKey(entry: PlaylistEntry, index: number): string {
  const id = entry.id.trim();
  return id ? `${index}:${id}` : `idx:${index}:${entry.url}`;
}

function applyTheme(theme: ThemeMode): void {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = theme;
  }
}

function toErrorMessage(err: unknown): string {
  if (typeof err === "string") {
    return err;
  }
  if (err instanceof Error) {
    return err.message;
  }
  if (err && typeof err === "object" && "detail" in err) {
    const detail = (err as { detail?: unknown }).detail;
    if (typeof detail === "string" && detail.length > 0) {
      return detail;
    }
  }
  return String(err);
}

function isFetchErrorPayload(err: unknown): err is FetchErrorPayload {
  return (
    typeof err === "object" &&
    err !== null &&
    "kind" in err &&
    "detail" in err &&
    typeof (err as FetchErrorPayload).kind === "string" &&
    typeof (err as FetchErrorPayload).detail === "string"
  );
}

function upsertJob(list: DownloadJob[], incoming: DownloadJob): DownloadJob[] {
  const index = list.findIndex((item) => item.id === incoming.id);
  if (index === -1) {
    return [incoming, ...list];
  }
  const next = list.slice();
  next[index] = incoming;
  return next;
}

function isActiveJob(job: DownloadJob): boolean {
  return (
    job.status.type === "queued" ||
    job.status.type === "fetching" ||
    job.status.type === "downloading" ||
    job.status.type === "post_processing"
  );
}

function createInitialIntake(): IntakeState {
  return {
    url: "",
    loading: false,
    error: null,
    media: null,
    includePlaylist: false,
    thumbnailDataUrl: null,
    thumbnailLoading: false,
    showPlaylistPicker: false,
  };
}

let config = $state<AppConfig | null>(null);
let tools = $state<ToolSnapshot | null>(null);
let intake = $state<IntakeState>(createInitialIntake());
let queue = $state<DownloadJob[]>([]);
let appUpdate = $state<AppUpdateInfo | null>(null);
let activeDrawer = $state<DrawerName>("none");
let toolUpdates = $state<CheckResult[]>([]);
let toolProgress = $state<Partial<Record<ToolId, UpdateProgress>>>({});
let toolBusy = $state<Partial<Record<ToolId, boolean>>>({});
let toolInstallingAll = $state<boolean>(false);
let notice = $state<NoticeBanner | null>(null);
let closeConfirmOpen = $state<boolean>(false);
let initializing = $state<boolean>(false);

let fetchSeq = 0;
let thumbSeq = 0;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;

function clearNoticeTimer(): void {
  if (noticeTimer !== null) {
    clearTimeout(noticeTimer);
    noticeTimer = null;
  }
}

function setNoticeInternal(next: NoticeBanner | null): void {
  clearNoticeTimer();
  notice = next;
  if (next && (next.kind === "ok" || next.kind === "info")) {
    noticeTimer = setTimeout(() => {
      noticeTimer = null;
      if (notice === next) {
        notice = null;
      }
    }, 4000);
  }
}

function clearThumb(): void {
  thumbSeq += 1;
  intake.thumbnailDataUrl = null;
  intake.thumbnailLoading = false;
}

async function loadThumbnail(url: string | null): Promise<void> {
  clearThumb();
  if (!url) {
    return;
  }
  const current = thumbSeq;
  intake.thumbnailLoading = true;
  try {
    const dataUrl = await ipc.getThumbnail(url);
    if (current === thumbSeq) {
      intake.thumbnailDataUrl = dataUrl;
    }
  } catch {
    if (current === thumbSeq) {
      intake.thumbnailDataUrl = null;
    }
  } finally {
    if (current === thumbSeq) {
      intake.thumbnailLoading = false;
    }
  }
}

export const appState = {
  get config() {
    return config;
  },
  get tools() {
    return tools;
  },
  get intake() {
    return intake;
  },
  get queue() {
    return queue;
  },
  get appUpdate() {
    return appUpdate;
  },
  get activeDrawer() {
    return activeDrawer;
  },
  get toolUpdates() {
    return toolUpdates;
  },
  get toolProgress() {
    return toolProgress;
  },
  get toolBusy() {
    return toolBusy;
  },
  get toolInstallingAll() {
    return toolInstallingAll;
  },
  get notice() {
    return notice;
  },
  get closeConfirmOpen() {
    return closeConfirmOpen;
  },
  get initializing() {
    return initializing;
  },
  get hasActiveJobs() {
    return queue.some(isActiveJob);
  },

  setNotice(next: NoticeBanner | null) {
    setNoticeInternal(next);
  },

  clearNotice() {
    setNoticeInternal(null);
  },

  dismissCloseConfirm() {
    closeConfirmOpen = false;
  },

  async hideToTray(): Promise<void> {
    closeConfirmOpen = false;
    try {
      await ipc.hideToTray();
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `พับลง System Tray ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  async quitApp(): Promise<void> {
    closeConfirmOpen = false;
    try {
      await ipc.quitApp();
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ปิดโปรแกรมไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  setDrawer(drawer: DrawerName) {
    activeDrawer = drawer;
  },

  closeDrawer() {
    activeDrawer = "none";
  },

  setIntakeUrl(url: string) {
    intake.url = url;
  },

  setShowPlaylistPicker(open: boolean) {
    intake.showPlaylistPicker = open;
  },

  clearIntake() {
    fetchSeq += 1;
    clearThumb();
    intake.url = "";
    intake.loading = false;
    intake.error = null;
    intake.media = null;
    intake.includePlaylist = false;
    intake.showPlaylistPicker = false;
  },

  async init(): Promise<() => void> {
    initializing = true;
    const unlisteners: UnlistenFn[] = [];

    try {
      const [loadedCfg, snapshot, jobs] = await Promise.all([
        ipc.getConfig(),
        ipc.scanTools(),
        ipc.listJobs(),
      ]);
      config = loadedCfg;
      applyTheme(loadedCfg.theme);
      tools = snapshot;
      queue = jobs;

      unlisteners.push(
        await ipc.onQueueJobUpdated((job) => {
          queue = upsertJob(queue, job);
        }),
      );
      unlisteners.push(
        await ipc.onToolUpdateProgress((progress) => {
          toolProgress = { ...toolProgress, [progress.tool_id]: progress };
          if (progress.tool_id === "ffmpeg") {
            toolProgress = { ...toolProgress, ffprobe: progress };
          }
        }),
      );
      unlisteners.push(
        await ipc.onToolRollbackNotice((payload) => {
          setNoticeInternal({
            kind: "warn",
            message: `ย้อนกลับเวอร์ชันเครื่องมือ (${payload.tool_id}): ${payload.reason}`,
          });
        }),
      );
      unlisteners.push(
        await ipc.onAppUpdateAvailable((info) => {
          appUpdate = info;
        }),
      );
      unlisteners.push(
        await ipc.onCloseConfirmRequested(() => {
          closeConfirmOpen = true;
        }),
      );

      // Non-blocking background check for signed app updates.
      void ipc
        .checkAppUpdate()
        .then((info) => {
          if (info) {
            appUpdate = info;
          }
        })
        .catch(() => {
          // Offline or unsigned local build — ignore silently.
        });
    } catch (err) {
      for (const unlisten of unlisteners) {
        unlisten();
      }
      unlisteners.length = 0;
      setNoticeInternal({
        kind: "error",
        message: `เริ่มต้นโปรแกรมไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    } finally {
      initializing = false;
    }

    return () => {
      clearNoticeTimer();
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  },

  async refreshTools(): Promise<ToolSnapshot> {
    const snapshot = await ipc.scanTools();
    tools = snapshot;
    return snapshot;
  },

  async saveConfig(next: AppConfig): Promise<AppConfig> {
    const saved = await ipc.saveConfig(next);
    config = saved;
    applyTheme(saved.theme);
    tools = await ipc.scanTools();
    return saved;
  },

  async setUiMode(mode: UiMode): Promise<void> {
    if (!config || config.ui_mode === mode) {
      return;
    }
    try {
      await appState.saveConfig({ ...config, ui_mode: mode });
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `บันทึกโหมดการแสดงผลไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  async setTheme(theme: ThemeMode): Promise<void> {
    applyTheme(theme);
    if (!config || config.theme === theme) {
      return;
    }
    try {
      await appState.saveConfig({ ...config, theme });
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `บันทึกธีมไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  async fetchMedia(
    rawUrl: string,
    includePlaylist = false,
  ): Promise<MediaInfo | null> {
    const trimmed = rawUrl.trim();
    if (!trimmed) {
      return null;
    }

    const current = ++fetchSeq;
    intake.url = trimmed;
    intake.includePlaylist = includePlaylist;
    intake.loading = true;
    intake.error = null;
    intake.showPlaylistPicker = false;
    clearThumb();

    try {
      const media = await ipc.fetchMedia(trimmed, includePlaylist);
      if (current !== fetchSeq) {
        return null;
      }
      intake.media = media;
      void loadThumbnail(media.thumbnail_url);
      return media;
    } catch (err) {
      if (current !== fetchSeq) {
        return null;
      }
      intake.media = null;
      if (isFetchErrorPayload(err) && err.kind === "cancelled") {
        intake.error = null;
        setNoticeInternal({
          kind: "info",
          message: "ยกเลิกการดึงข้อมูลแล้ว",
        });
      } else {
        intake.error = isFetchErrorPayload(err)
          ? err
          : { kind: "unknown", detail: toErrorMessage(err) };
      }
      return null;
    } finally {
      if (current === fetchSeq) {
        intake.loading = false;
      }
    }
  },

  async cancelFetch(): Promise<void> {
    fetchSeq += 1;
    intake.loading = false;
    intake.error = null;
    try {
      await ipc.cancelFetch();
    } catch {
      // Ignore cancel error if request already finished.
    }
    setNoticeInternal({
      kind: "info",
      message: "ยกเลิกการดึงข้อมูลแล้ว",
    });
  },

  async enqueueBatchUrls(urls: string[]): Promise<DownloadJob[]> {
    const cleaned = urls.map((u) => u.trim()).filter((u) => u.length > 0);
    if (cleaned.length === 0) {
      return [];
    }
    const preset = config?.default_preset ?? "best_mp4";
    const label = presetLabel(preset);
    const embed_metadata = config?.embed_metadata ?? false;
    const sponsorblock_remove = config?.sponsorblock_remove ?? false;
    const items: EnqueueItem[] = cleaned.map((url) => ({
      url,
      title: url,
      format_label: label,
      preset,
      format_expr: null,
      container_override: null,
      is_playlist_item: false,
      playlist_title: null,
      write_subs: false,
      sub_langs: null,
      clip_start: null,
      clip_end: null,
      embed_metadata,
      sponsorblock_remove,
    }));
    return appState.enqueue(items);
  },

  async enqueue(items: EnqueueItem[]): Promise<DownloadJob[]> {
    if (items.length === 0) {
      return [];
    }
    try {
      const jobs = await ipc.enqueueDownload(items);
      for (let i = jobs.length - 1; i >= 0; i -= 1) {
        queue = upsertJob(queue, jobs[i]);
      }
      setNoticeInternal({
        kind: "ok",
        message:
          items.length === 1
            ? `เพิ่มลงคิวแล้ว: ${items[0].title}`
            : `เพิ่มลงคิวแล้ว ${items.length} รายการ`,
      });
      return jobs;
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `เพิ่มลงคิวไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return [];
    }
  },

  async cancelJob(jobId: string): Promise<boolean> {
    try {
      return await ipc.cancelJob(jobId);
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ยกเลิกงานไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return false;
    }
  },

  async removeJob(jobId: string): Promise<boolean> {
    try {
      const removed = await ipc.removeJob(jobId);
      if (removed) {
        queue = queue.filter((item) => item.id !== jobId);
      }
      return removed;
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ลบรายการออกจากคิวไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return false;
    }
  },

  async clearFinished(): Promise<boolean> {
    try {
      await ipc.clearFinished();
      queue = queue.filter(isActiveJob);
      return true;
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ล้างรายการที่เสร็จแล้วไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return false;
    }
  },

  async retryWithYtDlpUpdate(jobId: string): Promise<void> {
    toolBusy = { ...toolBusy, yt_dlp: true };
    try {
      setNoticeInternal({
        kind: "info",
        message: "กำลังอัปเดต yt-dlp และลองดาวน์โหลดใหม่อีกครั้ง...",
      });
      await ipc.retryWithYtDlpUpdate(jobId);
      tools = await ipc.scanTools();
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `อัปเดตและลองใหม่ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    } finally {
      toolBusy = { ...toolBusy, yt_dlp: false };
    }
  },

  async openOutputFile(path: string): Promise<void> {
    try {
      await ipc.openOutputFile(path);
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `เปิดไฟล์ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  async revealInExplorer(path: string): Promise<void> {
    try {
      await ipc.revealInExplorer(path);
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `เปิดโฟลเดอร์ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },

  async checkToolUpdates(force = false): Promise<CheckResult[] | null> {
    try {
      const results = await ipc.checkToolUpdates(force);
      toolUpdates = results;
      return results;
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ตรวจสอบอัปเดตเครื่องมือไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return null;
    }
  },

  async installOrUpdateTool(
    toolId: ToolId,
    channel: YtDlpChannel | null = null,
  ): Promise<ToolSnapshot | null> {
    const hadPrevious = Boolean(
      tools &&
        (toolId === "yt_dlp"
          ? tools.ytdlp.path
          : toolId === "ffmpeg"
            ? tools.ffmpeg.path
            : toolId === "ffprobe"
              ? tools.ffprobe.path
              : tools.deno.path),
    );
    toolBusy = { ...toolBusy, [toolId]: true };
    try {
      const snapshot = await ipc.installOrUpdateTool(toolId, channel);
      tools = snapshot;
      toolUpdates = pruneResolvedToolUpdates(toolUpdates, toolId);
      const nextProgress = { ...toolProgress };
      delete nextProgress[toolId];
      if (toolId === "ffmpeg") {
        delete nextProgress.ffprobe;
      }
      toolProgress = nextProgress;
      const installedItem =
        toolId === "yt_dlp"
          ? snapshot.ytdlp
          : toolId === "ffmpeg"
            ? snapshot.ffmpeg
            : toolId === "ffprobe"
              ? snapshot.ffprobe
              : snapshot.deno;
      const label =
        toolId === "yt_dlp"
          ? "yt-dlp"
          : toolId === "ffmpeg"
            ? "ffmpeg / ffprobe"
            : toolId;
      const verSuffix = installedItem.version ? ` v${installedItem.version}` : "";
      setNoticeInternal({
        kind: "ok",
        message: `${hadPrevious ? "อัปเดต" : "ติดตั้ง"} ${label}${verSuffix} เรียบร้อยแล้ว`,
      });
      return snapshot;
    } catch (err) {
      const nextProgress = { ...toolProgress };
      delete nextProgress[toolId];
      if (toolId === "ffmpeg") {
        delete nextProgress.ffprobe;
      }
      toolProgress = nextProgress;
      setNoticeInternal({
        kind: "error",
        message: `ติดตั้ง/อัปเดต ${toolId} ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return null;
    } finally {
      toolBusy = { ...toolBusy, [toolId]: false };
    }
  },

  async installMissingTools(): Promise<void> {
    if (!tools || toolInstallingAll) {
      return;
    }
    toolInstallingAll = true;
    try {
      const targets: ToolId[] = [];
      if (!tools.ytdlp.path) {
        targets.push("yt_dlp");
      }
      if (!tools.ffmpeg.path || !tools.ffprobe.path) {
        targets.push("ffmpeg");
      }
      if (!tools.js_runtime) {
        targets.push("deno");
      }

      for (const id of targets) {
        const updated = await appState.installOrUpdateTool(id);
        if (!updated) {
          break;
        }
      }
    } finally {
      toolInstallingAll = false;
    }
  },

  async rollbackTool(toolId: ToolId): Promise<ToolSnapshot | null> {
    toolBusy = { ...toolBusy, [toolId]: true };
    try {
      const snapshot = await ipc.rollbackTool(toolId);
      tools = snapshot;
      return snapshot;
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ย้อนกลับเวอร์ชัน ${toolId} ไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return null;
    } finally {
      toolBusy = { ...toolBusy, [toolId]: false };
    }
  },

  async checkAppUpdate(): Promise<
    { ok: true; update: AppUpdateInfo | null } | { ok: false }
  > {
    try {
      const info = await ipc.checkAppUpdate();
      appUpdate = info;
      return { ok: true, update: info };
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ตรวจสอบอัปเดตแอปไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
      return { ok: false };
    }
  },

  async installAppUpdate(): Promise<void> {
    try {
      await ipc.installAppUpdate();
    } catch (err) {
      setNoticeInternal({
        kind: "error",
        message: `ติดตั้งอัปเดตโปรแกรมไม่สำเร็จ: ${toErrorMessage(err)}`,
      });
    }
  },
};
