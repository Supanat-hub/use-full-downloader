<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { open } from "@tauri-apps/plugin-dialog";
  import { formatBytes } from "../lib/format";
  import { appState } from "../lib/stores.svelte";
  import type {
    CheckResult,
    ToolId,
    ToolStatusItem,
    UpdateProgress,
    YtDlpChannel,
  } from "../lib/types";

  type CustomPathKey = "ytdlp" | "ffmpeg" | "deno";
  type UpdateAvailable = Extract<CheckResult, { status: "update_available" }>;

  interface Props {
    isOpen: boolean;
    onClose: () => void;
  }

  let { isOpen, onClose }: Props = $props();

  let appVersion = $state("3.1.0");
  let checkingUpdates = $state(false);
  let checkingAppUpdate = $state(false);
  let installingAppUpdate = $state(false);
  let pickingKey = $state<CustomPathKey | null>(null);
  let changingChannel = $state(false);

  $effect(() => {
    if (!isOpen) {
      return;
    }
    let active = true;
    void getVersion()
      .then((ver) => {
        if (active && ver) {
          appVersion = ver;
        }
      })
      .catch(() => {
        // Fallback version already set for non-Tauri environments.
      });
    return () => {
      active = false;
    };
  });

  const tools = $derived(appState.tools);
  const config = $derived(appState.config);
  const hasActiveJobs = $derived(appState.hasActiveJobs);
  const ytdlpChannel = $derived<YtDlpChannel>(config?.ytdlp_channel ?? "stable");
  const displayAppVersion = $derived(appState.appUpdate?.current_version ?? appVersion);

  const anyToolBusy = $derived(
    appState.toolInstallingAll ||
      Boolean(appState.toolBusy.yt_dlp) ||
      Boolean(appState.toolBusy.ffmpeg) ||
      Boolean(appState.toolBusy.deno),
  );

  interface ToolEntry {
    id: ToolId;
    customKey: CustomPathKey;
    label: string;
    description: string;
    item: ToolStatusItem;
    satisfied: boolean;
    fallbackNote: string | null;
    mutationBlockedByJobs: boolean;
    update: UpdateAvailable | null;
  }

  function findUpdate(toolId: ToolId): UpdateAvailable | null {
    for (const entry of appState.toolUpdates) {
      if (entry.status === "update_available" && entry.tool_id === toolId) {
        return entry;
      }
    }
    return null;
  }

  const entries = $derived.by((): ToolEntry[] => {
    if (!tools) {
      return [];
    }
    const js = tools.js_runtime;
    const nodeFallback = !tools.deno.path && js?.kind === "node";
    return [
      {
        id: "yt_dlp",
        customKey: "ytdlp",
        label: "yt-dlp",
        description: "ตัวดึงข้อมูลและดาวน์โหลดสื่อหลัก",
        item: tools.ytdlp,
        satisfied: tools.ytdlp.path !== null,
        fallbackNote: null,
        mutationBlockedByJobs: hasActiveJobs,
        update: findUpdate("yt_dlp"),
      },
      {
        id: "ffmpeg",
        customKey: "ffmpeg",
        label: "ffmpeg / ffprobe",
        description: "รวมสตรีมภาพและเสียง รวมถึงแปลงไฟล์เสียง",
        item: tools.ffmpeg,
        satisfied: tools.ffmpeg.path !== null && tools.ffprobe.path !== null,
        fallbackNote:
          tools.ffmpeg.path !== null && tools.ffprobe.path === null
            ? "พบ ffmpeg แล้ว แต่ยังไม่พบ ffprobe"
            : null,
        mutationBlockedByJobs: hasActiveJobs,
        update: findUpdate("ffmpeg") ?? findUpdate("ffprobe"),
      },
      {
        id: "deno",
        customKey: "deno",
        label: "deno (JS Runtime)",
        description: "ใช้ถอดรหัสสคริปต์ฝั่งเว็บที่ซับซ้อน",
        item: tools.deno,
        satisfied: js !== null,
        fallbackNote: nodeFallback
          ? `ใช้งาน node จากระบบแทนได้แล้ว (${js.path})`
          : null,
        mutationBlockedByJobs: false,
        update: findUpdate("deno"),
      },
    ];
  });

  function sourceLabel(source: ToolStatusItem["source"]): string {
    switch (source) {
      case "managed":
        return "managed";
      case "system_path":
        return "system PATH";
      case "custom":
        return "custom";
      default:
        return "ยังไม่พบ";
    }
  }

  function formatCheckedAt(raw: string | null): string {
    if (!raw) {
      return "ยังไม่เคยตรวจ";
    }
    try {
      const date = new Date(raw);
      if (Number.isNaN(date.getTime())) {
        return raw;
      }
      return new Intl.DateTimeFormat("th-TH", {
        dateStyle: "short",
        timeStyle: "short",
      }).format(date);
    } catch {
      return raw;
    }
  }

  function stageLabel(progress: UpdateProgress): string {
    switch (progress.stage) {
      case "downloading":
        return progress.total
          ? `กำลังดาวน์โหลด ${formatBytes(progress.downloaded)} / ${formatBytes(progress.total)}`
          : `กำลังดาวน์โหลด ${formatBytes(progress.downloaded)}`;
      case "verifying":
        return "กำลังตรวจสอบ SHA-256";
      case "installing":
        return "กำลังติดตั้งไฟล์";
      case "done":
        return "ติดตั้งเรียบร้อย";
      default:
        return progress.stage;
    }
  }

  function progressPercent(progress: UpdateProgress | undefined): number {
    if (!progress) {
      return 0;
    }
    if (progress.stage === "done" || progress.stage === "verifying" || progress.stage === "installing") {
      return 100;
    }
    if (!progress.total || progress.total <= 0) {
      return 0;
    }
    return Math.min(100, Math.max(0, (progress.downloaded / progress.total) * 100));
  }

  function isIndeterminate(progress: UpdateProgress | undefined, busy: boolean): boolean {
    if (!busy) {
      return false;
    }
    if (!progress) {
      return true;
    }
    return progress.stage === "downloading" && (!progress.total || progress.total <= 0);
  }

  async function handleCheckAllUpdates(): Promise<void> {
    if (checkingUpdates) {
      return;
    }
    checkingUpdates = true;
    try {
      const results = await appState.checkToolUpdates(true);
      if (results === null) {
        return;
      }
      await appState.refreshTools();
      const count = results.filter((item) => item.status === "update_available").length;
      appState.setNotice({
        kind: count > 0 ? "info" : "ok",
        message:
          count > 0
            ? `พบอัปเดตเครื่องมือ ${count} รายการ`
            : "เครื่องมือทั้งหมดเป็นเวอร์ชันล่าสุดแล้ว",
      });
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `ตรวจสอบอัปเดตไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      checkingUpdates = false;
    }
  }

  async function handleChannelChange(nextChannel: YtDlpChannel): Promise<void> {
    if (!config || changingChannel || config.ytdlp_channel === nextChannel) {
      return;
    }
    changingChannel = true;
    try {
      await appState.saveConfig({ ...config, ytdlp_channel: nextChannel });
      await appState.checkToolUpdates(true);
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `สลับช่องทาง yt-dlp ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      changingChannel = false;
    }
  }

  async function handleInstallOrUpdate(id: ToolId): Promise<void> {
    const channel = id === "yt_dlp" ? ytdlpChannel : null;
    await appState.installOrUpdateTool(id, channel);
  }

  async function handleRollback(id: ToolId): Promise<void> {
    await appState.rollbackTool(id);
  }

  async function handlePickCustomPath(key: CustomPathKey): Promise<void> {
    if (!config) {
      return;
    }
    pickingKey = key;
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: `เลือกไฟล์ ${key}`,
      });
      if (typeof selected === "string" && selected.trim().length > 0) {
        await appState.saveConfig({
          ...config,
          custom_paths: {
            ...config.custom_paths,
            [key]: selected,
          },
        });
      }
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `เลือกไฟล์ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      pickingKey = null;
    }
  }

  async function handleClearCustomPath(key: CustomPathKey): Promise<void> {
    if (!config) {
      return;
    }
    try {
      await appState.saveConfig({
        ...config,
        custom_paths: {
          ...config.custom_paths,
          [key]: null,
        },
      });
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `ล้างค่า Custom path ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }

  async function handleCheckAppUpdate(): Promise<void> {
    if (checkingAppUpdate) {
      return;
    }
    checkingAppUpdate = true;
    try {
      const result = await appState.checkAppUpdate();
      if (!result.ok) {
        return;
      }
      appState.setNotice({
        kind: result.update ? "info" : "ok",
        message: result.update
          ? `พบเวอร์ชันใหม่ของแอป: v${result.update.version}`
          : "แอปเป็นเวอร์ชันล่าสุดแล้ว (หรือยังไม่ได้เปิดใช้งานตัวอัปเดต)",
      });
    } finally {
      checkingAppUpdate = false;
    }
  }

  async function handleInstallAppUpdate(): Promise<void> {
    if (hasActiveJobs || installingAppUpdate) {
      return;
    }
    installingAppUpdate = true;
    try {
      await appState.installAppUpdate();
    } finally {
      installingAppUpdate = false;
    }
  }
</script>

{#if isOpen}
  <button
    type="button"
    class="drawer-backdrop"
    aria-label="ปิดหน้าจัดการเครื่องมือ"
    onclick={onClose}
  ></button>
{/if}

<div
  class="drawer tool-drawer"
  data-open={isOpen ? "true" : "false"}
  role="dialog"
  aria-modal="true"
  aria-labelledby="ufd-tools-drawer-title"
  aria-hidden={!isOpen}
  inert={!isOpen}
>
  <header class="drawer-header">
    <div>
      <h2 id="ufd-tools-drawer-title">จัดการเครื่องมือและอัปเดต</h2>
      <p class="drawer-subtitle">ตรวจสอบเวอร์ชัน สลับช่องทาง และกำหนดไฟล์เครื่องมือ</p>
    </div>
    <button
      type="button"
      class="btn btn-ghost"
      onclick={onClose}
      aria-label="ปิด"
    >
      <svg
        width="16"
        height="16"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M4 4l8 8" />
        <path d="M12 4l-8 8" />
      </svg>
    </button>
  </header>

  <div class="drawer-body">
    <!-- App Version & Self-Update -->
    <section class="drawer-section" aria-label="เวอร์ชันและการอัปเดตแอป">
      <div class="section-head">
        <h3>เวอร์ชันแอป</h3>
        <button
          type="button"
          class="btn btn-ghost"
          disabled={checkingAppUpdate}
          data-state={checkingAppUpdate ? "loading" : undefined}
          onclick={handleCheckAppUpdate}
        >
          {checkingAppUpdate ? "กำลังตรวจ..." : "ตรวจอัปเดตแอป"}
        </button>
      </div>

      <div class="app-version-row">
        <span class="app-name mono-num">use-full-downloader v{displayAppVersion}</span>
        {#if appState.appUpdate}
          <span class="badge" data-state="loading">
            มีเวอร์ชันใหม่ v{appState.appUpdate.version}
          </span>
        {:else}
          <span class="badge" data-state="ok">ปกติ</span>
        {/if}
      </div>

      {#if appState.appUpdate}
        {#if appState.appUpdate.body}
          <p class="release-notes">{appState.appUpdate.body}</p>
        {/if}
        <div class="app-update-actions">
          <button
            type="button"
            class="btn btn-primary"
            disabled={hasActiveJobs || installingAppUpdate}
            data-state={installingAppUpdate ? "loading" : undefined}
            onclick={handleInstallAppUpdate}
          >
            {installingAppUpdate ? "กำลังติดตั้ง..." : "อัปเดตและรีสตาร์ทแอป"}
          </button>
          {#if hasActiveJobs}
            <p class="gate-note">
              กรุณารอหรือยกเลิกงานดาวน์โหลดที่กำลังทำงานอยู่ก่อนอัปเดตและรีสตาร์ทแอป
            </p>
          {/if}
        </div>
      {/if}
    </section>

    <!-- Sidecars -->
    <section class="drawer-section" aria-label="เครื่องมือเสริม">
      <div class="section-head">
        <h3>เครื่องมือดาวน์โหลด (Sidecars)</h3>
        <button
          type="button"
          class="btn"
          disabled={checkingUpdates || anyToolBusy}
          data-state={checkingUpdates ? "loading" : undefined}
          onclick={handleCheckAllUpdates}
        >
          {checkingUpdates ? "กำลังตรวจ..." : "ตรวจหาอัปเดต"}
        </button>
      </div>

      {#if hasActiveJobs}
        <p class="gate-note">
          กำลังมีงานดาวน์โหลดทำงานอยู่ — การอัปเดตหรือย้อนกลับ yt-dlp และ ffmpeg จะถูกปิดชั่วคราว
        </p>
      {/if}

      <div class="tools-list">
        {#each entries as entry (entry.id)}
          {@const busy = Boolean(appState.toolBusy[entry.id])}
          {@const progress = appState.toolProgress[entry.id]}
          {@const customPath = config?.custom_paths[entry.customKey] ?? null}
          <div class="tool-row hairline-row">
            <div class="tool-top">
              <div class="tool-title-line">
                <span
                  class="status-dot"
                  data-state={
                    busy
                      ? "loading"
                      : entry.update
                        ? "warn"
                        : entry.satisfied
                          ? "ok"
                          : "error"
                  }
                  aria-hidden="true"
                ></span>
                <span class="tool-name">{entry.label}</span>
                <span
                  class="badge"
                  data-state={entry.satisfied ? "ok" : entry.item.path ? "warn" : undefined}
                >
                  {entry.item.path
                    ? sourceLabel(entry.item.source)
                    : entry.satisfied
                      ? "node fallback"
                      : "ยังไม่พบ"}
                </span>
                {#if entry.update}
                  <span class="badge mono-num" data-state="warn">
                    มี v{entry.update.version}
                  </span>
                {:else if entry.item.path && entry.item.last_checked_at}
                  <span class="badge" data-state="ok">ล่าสุดแล้ว</span>
                {/if}
              </div>

              {#if entry.item.version}
                <span class="tool-version mono-num">v{entry.item.version}</span>
              {/if}
            </div>

            <p class="tool-desc">{entry.description}</p>

            {#if entry.fallbackNote}
              <p class="tool-fallback">{entry.fallbackNote}</p>
            {/if}

            <div class="tool-telemetry mono-num">
              <span>ตรวจล่าสุด: {formatCheckedAt(entry.item.last_checked_at)}</span>
              {#if entry.item.sha256}
                <span title={`SHA-256: ${entry.item.sha256}`}>
                  SHA-256: {entry.item.sha256.slice(0, 12)}…
                </span>
              {:else if entry.item.path}
                <span>SHA-256: ไม่ได้ระบุแฮช</span>
              {/if}
            </div>

            {#if entry.item.path}
              <p class="tool-path mono-num" title={entry.item.path}>{entry.item.path}</p>
            {/if}

            {#if entry.id === "yt_dlp"}
              <div class="channel-row">
                <span class="channel-label">ช่องทางอัปเดต</span>
                <div class="seg-toggle" role="group" aria-label="ช่องทาง yt-dlp">
                  <button
                    type="button"
                    aria-pressed={ytdlpChannel === "stable"}
                    disabled={changingChannel || busy}
                    onclick={() => handleChannelChange("stable")}
                  >
                    Stable
                  </button>
                  <button
                    type="button"
                    aria-pressed={ytdlpChannel === "nightly"}
                    disabled={changingChannel || busy}
                    onclick={() => handleChannelChange("nightly")}
                  >
                    Nightly
                  </button>
                </div>
              </div>
            {/if}

            {#if busy || (progress && progress.stage !== "done")}
              <div class="tool-progress">
                <div
                  class="progress-rail"
                  data-state="loading"
                  data-indeterminate={isIndeterminate(progress, busy) ? "true" : undefined}
                >
                  <div
                    class="progress-fill"
                    style={isIndeterminate(progress, busy)
                      ? undefined
                      : `width: ${progressPercent(progress)}%`}
                  ></div>
                </div>
                <span class="tool-progress-label mono-num">
                  {progress ? stageLabel(progress) : "กำลังเตรียมการ..."}
                </span>
              </div>
            {/if}

            <div class="tool-actions">
              <button
                type="button"
                class={entry.update || !entry.satisfied
                  ? "btn btn-primary"
                  : entry.item.path
                    ? "btn btn-ghost"
                    : "btn"}
                disabled={anyToolBusy || entry.mutationBlockedByJobs}
                data-state={busy ? "loading" : undefined}
                onclick={() => handleInstallOrUpdate(entry.id)}
              >
                {busy
                  ? "กำลังดำเนินการ..."
                  : entry.update
                    ? `อัปเดตเป็น v${entry.update.version}`
                    : entry.item.path
                      ? "ติดตั้งใหม่"
                      : "ติดตั้ง"}
              </button>

              {#if entry.item.source === "managed" && entry.item.has_rollback}
                <button
                  type="button"
                  class="btn btn-ghost"
                  disabled={anyToolBusy || entry.mutationBlockedByJobs}
                  onclick={() => handleRollback(entry.id)}
                >
                  ย้อนกลับ (Rollback)
                </button>
              {/if}

              <button
                type="button"
                class="btn btn-ghost"
                disabled={pickingKey !== null}
                onclick={() => handlePickCustomPath(entry.customKey)}
              >
                กำหนดไฟล์เอง
              </button>

              {#if customPath}
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={() => handleClearCustomPath(entry.customKey)}
                >
                  ล้าง Custom
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </section>
  </div>
</div>

<style>
  .drawer-backdrop {
    border: none;
    padding: 0;
    cursor: default;
  }

  .tool-drawer {
    transform: translateX(100%);
    pointer-events: none;
  }

  .tool-drawer[data-open="true"] {
    transform: translateX(0);
    pointer-events: auto;
  }

  .drawer-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--color-rule);
    flex-shrink: 0;
  }

  .drawer-header h2 {
    font-size: 16px;
    color: var(--color-ink);
  }

  .drawer-subtitle {
    margin-top: 2px;
    font-size: 12px;
    color: var(--color-muted);
  }

  .drawer-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .drawer-section {
    padding: var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--color-rule);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .section-head h3 {
    font-size: 13px;
    font-weight: var(--weight-semibold);
    color: var(--color-ink);
  }

  .section-head .btn {
    height: 28px;
    font-size: 12px;
  }

  .app-version-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule);
    border-radius: var(--radius-frame);
  }

  .app-name {
    font-size: 12px;
    color: var(--color-ink);
  }

  .release-notes {
    font-size: 12px;
    color: var(--color-muted);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .app-update-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .gate-note {
    padding: var(--space-2) var(--space-3);
    border-left: 2px solid var(--color-warn);
    background: var(--color-paper-2);
    font-size: 12px;
    color: var(--color-muted);
  }

  .tools-list {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--color-rule);
  }

  .tool-row {
    padding: var(--space-3) var(--space-1);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .tool-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .tool-title-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .tool-name {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: var(--weight-semibold);
    color: var(--color-ink);
  }

  .tool-version {
    font-size: 11px;
    color: var(--color-muted);
    flex-shrink: 0;
  }

  .tool-desc {
    font-size: 12px;
    color: var(--color-muted);
  }

  .tool-fallback {
    font-size: 12px;
    color: var(--color-ok);
  }

  .tool-telemetry {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    font-size: 11px;
    color: var(--color-neutral);
  }

  .tool-path {
    font-size: 11px;
    color: var(--color-neutral);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .channel-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .channel-label {
    font-size: 12px;
    color: var(--color-muted);
  }

  .tool-progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .tool-progress-label {
    font-size: 11px;
    color: var(--color-muted);
  }

  .tool-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .tool-actions .btn {
    height: 28px;
    padding: 0 var(--space-2);
    font-size: 12px;
  }
</style>