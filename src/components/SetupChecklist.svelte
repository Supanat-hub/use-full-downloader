<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { formatBytes } from "../lib/format";
  import { appState } from "../lib/stores.svelte";
  import type { ToolId, ToolStatusItem, UpdateProgress } from "../lib/types";

  type CustomPathKey = "ytdlp" | "ffmpeg" | "deno";

  interface ChecklistRow {
    id: ToolId;
    customKey: CustomPathKey;
    label: string;
    tier: string;
    description: string;
    item: ToolStatusItem;
    satisfied: boolean;
    satisfiedNote: string | null;
    required: boolean;
  }

  let pickingKey = $state<CustomPathKey | null>(null);

  const tools = $derived(appState.tools);

  const rows = $derived.by((): ChecklistRow[] => {
    if (!tools) {
      return [];
    }
    const js = tools.js_runtime;
    const nodeSatisfiesJs = !tools.deno.path && js?.kind === "node";
    return [
      {
        id: "yt_dlp",
        customKey: "ytdlp",
        label: "yt-dlp",
        tier: "จำเป็น",
        description: "แกนหลักสำหรับดึงข้อมูลและดาวน์โหลดวิดีโอ/เสียง",
        item: tools.ytdlp,
        satisfied: tools.ytdlp.path !== null,
        satisfiedNote: null,
        required: true,
      },
      {
        id: "ffmpeg",
        customKey: "ffmpeg",
        label: "ffmpeg + ffprobe",
        tier: "แนะนำ",
        description: "รวมภาพและเสียงความละเอียดสูง รวมถึงแปลงไฟล์เสียง MP3/M4A",
        item: tools.ffmpeg,
        satisfied: tools.ffmpeg.path !== null && tools.ffprobe.path !== null,
        satisfiedNote:
          tools.ffmpeg.path !== null && tools.ffprobe.path === null
            ? "พบ ffmpeg แล้ว แต่ยังไม่พบ ffprobe"
            : null,
        required: false,
      },
      {
        id: "deno",
        customKey: "deno",
        label: "deno (JS Runtime)",
        tier: "เสริม",
        description: "ใช้ถอดรหัสสคริปต์ฝั่งเว็บที่ซับซ้อน (เช่น YouTube)",
        item: tools.deno,
        satisfied: js !== null,
        satisfiedNote: nodeSatisfiesJs
          ? `ใช้งาน node จากระบบแทนได้แล้ว (${js.path})`
          : null,
        required: false,
      },
    ];
  });

  const missingCount = $derived(rows.filter((row) => !row.satisfied).length);
  const anyBusy = $derived(
    appState.toolInstallingAll ||
      Boolean(appState.toolBusy.yt_dlp) ||
      Boolean(appState.toolBusy.ffmpeg) ||
      Boolean(appState.toolBusy.deno),
  );

  function sourceLabel(source: ToolStatusItem["source"]): string {
    switch (source) {
      case "custom":
        return "Custom";
      case "managed":
        return "Managed";
      case "system_path":
        return "System PATH";
      default:
        return "ยังไม่พบ";
    }
  }

  function stageLabel(progress: UpdateProgress): string {
    switch (progress.stage) {
      case "downloading":
        return progress.total
          ? `กำลังดาวน์โหลด ${formatBytes(progress.downloaded)} / ${formatBytes(progress.total)}`
          : `กำลังดาวน์โหลด ${formatBytes(progress.downloaded)}`;
      case "verifying":
        return "กำลังตรวจสอบความถูกต้อง (SHA-256)";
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

  async function pickCustomPath(key: CustomPathKey): Promise<void> {
    if (!appState.config) {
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
          ...appState.config,
          custom_paths: {
            ...appState.config.custom_paths,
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

  async function handleInstallSingle(id: ToolId): Promise<void> {
    await appState.installOrUpdateTool(id);
  }

  async function handleInstallMissing(): Promise<void> {
    await appState.installMissingTools();
  }
</script>

{#if tools}
  <section class="setup-shell" aria-label="การตั้งค่าเครื่องมือเริ่มต้น">
    <header class="setup-header">
      <div class="setup-title-group">
        <h2>เตรียมเครื่องมือสำหรับดาวน์โหลด</h2>
        <p class="setup-subtitle">
          ตรวจสอบและติดตั้งไฟล์ที่จำเป็นไว้ในเครื่องของคุณแบบอัตโนมัติ หรือเลือกไฟล์ที่มีอยู่แล้ว
        </p>
      </div>
      <div class="setup-header-actions">
        <button
          type="button"
          class="btn btn-primary"
          disabled={missingCount === 0 || anyBusy}
          data-state={appState.toolInstallingAll ? "loading" : undefined}
          onclick={handleInstallMissing}
        >
          <svg
            width="14"
            height="14"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="M8 2.5v7.5" />
            <path d="M4.75 7.25L8 10.5l3.25-3.25" />
            <path d="M2.5 13h11" />
          </svg>
          <span>
            {appState.toolInstallingAll
              ? "กำลังติดตั้ง..."
              : "ติดตั้งส่วนที่ขาดทั้งหมด"}
          </span>
        </button>
      </div>
    </header>

    <div class="setup-list" role="list">
      {#each rows as row (row.id)}
        {@const progress = appState.toolProgress[row.id]}
        {@const busy = Boolean(appState.toolBusy[row.id])}
        <div
          class="setup-row hairline-row"
          role="listitem"
          data-state={busy ? "loading" : row.satisfied ? "success" : undefined}
        >
          <div class="setup-row-main">
            <div class="setup-row-heading">
              <span
                class="status-dot"
                data-state={busy ? "loading" : row.satisfied ? "ok" : row.required ? "error" : "warn"}
                aria-hidden="true"
              ></span>
              <span class="setup-tool-name">{row.label}</span>
              <span
                class="badge"
                data-state={row.required ? "error" : "warn"}
              >
                {row.tier}
              </span>
              <span class="badge" data-state={row.satisfied ? "ok" : undefined}>
                {row.item.path ? sourceLabel(row.item.source) : row.satisfied ? "Node fallback" : "ยังไม่พบ"}
              </span>
              {#if row.item.version}
                <span class="setup-version mono-num">{row.item.version}</span>
              {/if}
            </div>

            <p class="setup-row-desc">{row.description}</p>

            {#if row.satisfiedNote}
              <p class="setup-row-note">{row.satisfiedNote}</p>
            {/if}

            {#if row.item.path}
              <p class="setup-row-path mono-num" title={row.item.path}>
                {row.item.path}
              </p>
            {/if}

            {#if row.id === "ffmpeg" && tools.ffprobe.path}
              <p class="setup-row-path mono-num" title={tools.ffprobe.path}>
                ffprobe: {tools.ffprobe.path}
              </p>
            {/if}

            {#if busy || (progress && progress.stage !== "done")}
              <div class="setup-progress">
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
                <span class="setup-progress-label mono-num">
                  {progress ? stageLabel(progress) : "กำลังเตรียมการ..."}
                </span>
              </div>
            {/if}
          </div>

          <div class="setup-row-actions">
            <button
              type="button"
              class="btn"
              disabled={anyBusy}
              data-state={busy ? "loading" : undefined}
              onclick={() => handleInstallSingle(row.id)}
            >
              {busy
                ? "กำลังติดตั้ง..."
                : row.item.path
                  ? "อัปเดต"
                  : "ติดตั้ง"}
            </button>
            <button
              type="button"
              class="btn btn-ghost"
              disabled={anyBusy || pickingKey !== null}
              onclick={() => pickCustomPath(row.customKey)}
            >
              เลือกไฟล์เอง
            </button>
          </div>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .setup-shell {
    max-width: 820px;
    margin: 0 auto;
    padding: var(--space-8) var(--space-6);
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
  }

  .setup-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    padding-bottom: var(--space-4);
    border-bottom: 1px solid var(--color-rule);
  }

  .setup-title-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    max-width: 520px;
  }

  .setup-title-group h2 {
    font-size: 20px;
    color: var(--color-ink);
  }

  .setup-subtitle {
    color: var(--color-muted);
    font-size: 13px;
  }

  .setup-header-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .setup-list {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--color-rule);
  }

  .setup-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-4) var(--space-2);
  }

  .setup-row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .setup-row-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .setup-tool-name {
    font-family: var(--font-display);
    font-weight: var(--weight-semibold);
    font-size: 14px;
    color: var(--color-ink);
  }

  .setup-version {
    font-size: 12px;
    color: var(--color-muted);
  }

  .setup-row-desc {
    font-size: 13px;
    color: var(--color-muted);
  }

  .setup-row-note {
    font-size: 12px;
    color: var(--color-ok);
  }

  .setup-row-path {
    font-size: 11px;
    color: var(--color-neutral);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setup-progress {
    margin-top: var(--space-2);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    max-width: 420px;
  }

  .setup-progress-label {
    font-size: 11px;
    color: var(--color-muted);
  }

  .setup-row-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }
</style>
