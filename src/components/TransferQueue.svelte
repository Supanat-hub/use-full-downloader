<script lang="ts">
  import {
    cookieAccessHint,
    dedupeErrorLines,
    errorKindLabel,
    errorRecoveryAction,
    formatBytes,
    formatEta,
    formatSpeed,
  } from "../lib/format";
  import { appState } from "../lib/stores.svelte";
  import type { DownloadJob, EnqueueItem, JobStatus } from "../lib/types";

  interface Props {
    onOpenCookiesSettings: () => void;
    onOpenOutputDirSettings: () => void;
    onOpenToolManager: () => void;
  }

  let {
    onOpenCookiesSettings,
    onOpenOutputDirSettings,
    onOpenToolManager,
  }: Props = $props();

  let retryingIds = $state<Set<string>>(new Set());

  function isActiveStatus(status: JobStatus): boolean {
    return (
      status.type === "queued" ||
      status.type === "fetching" ||
      status.type === "downloading" ||
      status.type === "post_processing"
    );
  }

  function isActiveJob(job: DownloadJob): boolean {
    return isActiveStatus(job.status);
  }

  const visibleJobs = $derived(appState.queue);
  const activeCount = $derived(appState.queue.filter(isActiveJob).length);
  const finishedCount = $derived(appState.queue.filter((job) => !isActiveJob(job)).length);
  const ytdlpChannel = $derived(appState.config?.ytdlp_channel ?? "stable");

  function statusLabel(job: DownloadJob): string {
    switch (job.status.type) {
      case "queued":
        return "รอคิว";
      case "fetching":
        return "กำลังเตรียมข้อมูล";
      case "downloading":
        if (job.stream_label) {
          return `กำลังดาวน์โหลด (${job.stream_label})`;
        }
        if (job.stream_index > 1) {
          return `กำลังดาวน์โหลด (สตรีม ${job.stream_index})`;
        }
        return "กำลังดาวน์โหลด";
      case "post_processing":
        return job.stream_label ? `กำลังรวมไฟล์ (${job.stream_label})` : "กำลังรวมไฟล์";
      case "done":
        return "เสร็จสมบูรณ์";
      case "cancelled":
        return "ยกเลิกแล้ว";
      case "failed":
        return "ล้มเหลว";
    }
  }

  function dotState(status: JobStatus): string | undefined {
    switch (status.type) {
      case "queued":
        return undefined;
      case "fetching":
      case "downloading":
      case "post_processing":
        return "loading";
      case "done":
        return "ok";
      case "cancelled":
        return "warn";
      case "failed":
        return "error";
    }
  }

  function rowState(status: JobStatus): string | undefined {
    switch (status.type) {
      case "fetching":
      case "downloading":
      case "post_processing":
        return "loading";
      case "done":
        return "success";
      case "failed":
        return "error";
      default:
        return undefined;
    }
  }

  function clampedProgress(job: DownloadJob): number {
    if (!Number.isFinite(job.progress)) {
      return 0;
    }
    return Math.min(100, Math.max(0, job.progress));
  }

  function isIndeterminate(job: DownloadJob): boolean {
    if (
      job.status.type === "queued" ||
      job.status.type === "fetching" ||
      job.status.type === "post_processing"
    ) {
      return true;
    }
    return job.status.type === "downloading" && job.total === null && clampedProgress(job) <= 0;
  }

  function telemetryText(job: DownloadJob): string {
    const parts: string[] = [];

    if (job.status.type === "downloading") {
      if (job.total !== null && job.total > 0) {
        parts.push(`${formatBytes(job.downloaded)} / ${formatBytes(job.total)}`);
      } else if (job.downloaded > 0) {
        parts.push(formatBytes(job.downloaded));
      }
      if (job.speed !== null && job.speed > 0) {
        parts.push(formatSpeed(job.speed));
      }
      if (job.eta !== null && job.eta >= 0) {
        parts.push(`ETA ${formatEta(job.eta)}`);
      }
      return parts.join(" · ");
    }

    if (job.status.type === "done") {
      if (job.total !== null && job.total > 0) {
        return formatBytes(job.total);
      }
      if (job.downloaded > 0) {
        return formatBytes(job.downloaded);
      }
      return "";
    }

    if (job.status.type === "post_processing") {
      return job.downloaded > 0 ? formatBytes(job.downloaded) : "ffmpeg";
    }

    return "";
  }

  async function dismissJob(jobId: string): Promise<void> {
    await appState.removeJob(jobId);
  }

  async function handleClearFinished(): Promise<void> {
    await appState.clearFinished();
  }

  async function handleRetry(job: DownloadJob): Promise<void> {
    if (retryingIds.has(job.id)) {
      return;
    }
    const next = new Set(retryingIds);
    next.add(job.id);
    retryingIds = next;

    try {
      const item: EnqueueItem = {
        url: job.url || job.request.url,
        title: job.title,
        format_label: job.format_label,
        preset: job.request.preset,
        format_expr: job.request.format_expr,
        container_override: job.request.container_override,
        is_playlist_item: job.request.is_playlist_item,
        playlist_title: job.request.playlist_title,
        write_subs: job.request.write_subs,
        sub_langs: job.request.sub_langs,
        clip_start: job.request.clip_start,
        clip_end: job.request.clip_end,
        embed_metadata: job.request.embed_metadata,
        sponsorblock_remove: job.request.sponsorblock_remove,
      };
      const added = await appState.enqueue([item]);
      if (added.length > 0) {
        await dismissJob(job.id);
      }
    } finally {
      const after = new Set(retryingIds);
      after.delete(job.id);
      retryingIds = after;
    }
  }

  async function handleRetryWithUpdate(jobId: string): Promise<void> {
    if (retryingIds.has(jobId)) {
      return;
    }
    const next = new Set(retryingIds);
    next.add(jobId);
    retryingIds = next;

    try {
      await appState.retryWithYtDlpUpdate(jobId);
    } finally {
      const after = new Set(retryingIds);
      after.delete(jobId);
      retryingIds = after;
    }
  }
</script>

<section class="queue-shell" aria-label="คิวดาวน์โหลด">
  <header class="queue-header">
    <div class="queue-heading">
      <h2>คิวดาวน์โหลด</h2>
      <span class="badge mono-num" data-state={activeCount > 0 ? "loading" : undefined}>
        ทำงาน {activeCount}
      </span>
      {#if visibleJobs.length > 0}
        <span class="queue-total mono-num">ทั้งหมด {visibleJobs.length}</span>
      {/if}
    </div>

    <button
      type="button"
      class="btn btn-ghost"
      disabled={finishedCount === 0}
      onclick={handleClearFinished}
    >
      ล้างรายการที่เสร็จแล้ว
    </button>
  </header>

  {#if visibleJobs.length === 0}
    <div class="queue-empty">
      <svg
        width="28"
        height="28"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M12 4v10" />
        <path d="M8 10l4 4 4-4" />
        <path d="M4 18h16" />
      </svg>
      <p class="empty-title">ยังไม่มีรายการในคิว</p>
      <p class="empty-note">
        รายการคิวจะถูกเก็บไว้ในหน่วยความจำสำหรับเซสชันนี้เท่านั้น
      </p>
    </div>
  {:else}
    <div class="queue-list" role="list">
      {#each visibleJobs as job (job.id)}
        {@const active = isActiveJob(job)}
        {@const pct = clampedProgress(job)}
        {@const telemetry = telemetryText(job)}
        {@const isRetrying = retryingIds.has(job.id)}
        <article
          class="queue-row hairline-row"
          role="listitem"
          data-state={rowState(job.status)}
        >
          <div class="row-top">
            <div class="row-title-block">
              <div class="row-title-line">
                <span class="row-icon" data-state={dotState(job.status)} aria-hidden="true">
                  {#if job.status.type === "done"}
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 16 16"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <path d="M3.5 8.5l3 3 6-6.5" />
                    </svg>
                  {:else if job.status.type === "failed"}
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 16 16"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <circle cx="8" cy="8" r="5.5" />
                      <path d="M8 5v3.5" />
                      <circle cx="8" cy="11" r="0.5" fill="currentColor" stroke="none" />
                    </svg>
                  {:else if job.status.type === "cancelled"}
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 16 16"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <circle cx="8" cy="8" r="5.5" />
                      <path d="M5.5 10.5l5-5" />
                    </svg>
                  {:else if job.status.type === "queued"}
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 16 16"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <circle cx="8" cy="8" r="5.5" />
                      <path d="M8 5v3.25l2 1.25" />
                    </svg>
                  {:else}
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 16 16"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <path d="M8 2.5v7.5" />
                      <path d="M5 7l3 3 3-3" />
                      <path d="M3 12.75h10" />
                    </svg>
                  {/if}
                </span>
                <span class="row-title" title={job.title}>{job.title}</span>
              </div>

              <div class="row-meta">
                <span class="badge">{job.format_label}</span>
                <span class="row-status-text" data-state={dotState(job.status)}>
                  {statusLabel(job)}
                </span>
                {#if telemetry}
                  <span class="row-telemetry mono-num">{telemetry}</span>
                {/if}
                {#if active && !isIndeterminate(job)}
                  <span class="row-pct mono-num">{pct.toFixed(0)}%</span>
                {/if}
              </div>
            </div>

            <div class="row-actions">
              {#if active}
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={() => appState.cancelJob(job.id)}
                >
                  ยกเลิก
                </button>
              {:else if job.status.type === "done"}
                {#if job.output_path}
                  <button
                    type="button"
                    class="btn"
                    onclick={() => appState.openOutputFile(job.output_path!)}
                  >
                    เปิดไฟล์
                  </button>
                  <button
                    type="button"
                    class="btn btn-ghost"
                    onclick={() => appState.revealInExplorer(job.output_path!)}
                  >
                    เปิดโฟลเดอร์
                  </button>
                {/if}
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={() => dismissJob(job.id)}
                >
                  ลบออก
                </button>
              {:else}
                <button
                  type="button"
                  class="btn"
                  disabled={isRetrying}
                  data-state={isRetrying ? "loading" : undefined}
                  onclick={() => handleRetry(job)}
                >
                  ลองใหม่
                </button>
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={() => dismissJob(job.id)}
                >
                  ลบออก
                </button>
              {/if}
            </div>
          </div>

          {#if active}
            <div
              class="progress-rail row-progress"
              data-state="loading"
              data-indeterminate={isIndeterminate(job) ? "true" : undefined}
            >
              <div
                class="progress-fill"
                style={isIndeterminate(job) ? undefined : `width: ${pct}%`}
              ></div>
            </div>
          {/if}

          {#if job.status.type === "failed"}
            {@const recovery = errorRecoveryAction(job.status.kind)}
            <div class="recovery-banner" role="alert">
              <div class="recovery-message">
                <strong>{errorKindLabel(job.status.kind)}</strong>
                {#if job.status.message && job.status.message !== errorKindLabel(job.status.kind)}
                  <span class="recovery-detail">{job.status.message}</span>
                {/if}
              </div>

              {#if job.status.kind === "cookie_access_error"}
                <span class="recovery-hint">{cookieAccessHint(job.status.raw_stderr)}</span>
              {/if}

              <div class="recovery-actions">
                {#if recovery === "update_ytdlp"}
                  <button
                    type="button"
                    class="btn btn-primary"
                    disabled={isRetrying || Boolean(appState.toolBusy.yt_dlp)}
                    data-state={isRetrying || appState.toolBusy.yt_dlp ? "loading" : undefined}
                    onclick={() => handleRetryWithUpdate(job.id)}
                  >
                    อัปเดต yt-dlp แล้วลองใหม่
                  </button>
                  {#if ytdlpChannel === "stable"}
                    <span class="recovery-hint">
                      หากยังพบปัญหาหลังอัปเดต ลองสลับเป็น Nightly ใน
                      <button
                        type="button"
                        class="inline-link"
                        onclick={onOpenToolManager}
                      >
                        ตัวจัดการเครื่องมือ
                      </button>
                    </span>
                  {/if}
                {:else if recovery === "open_cookies"}
                  <button
                    type="button"
                    class="btn"
                    onclick={onOpenCookiesSettings}
                  >
                    ตั้งค่า Cookies
                  </button>
                {:else if recovery === "change_dir"}
                  <button
                    type="button"
                    class="btn"
                    onclick={onOpenOutputDirSettings}
                  >
                    เปลี่ยนโฟลเดอร์ปลายทาง
                  </button>
                {/if}
              </div>

              {#if job.status.kind === "unknown" || job.status.raw_stderr.trim().length > 0}
                <details class="stderr-details">
                  <summary class="stderr-summary">รายละเอียดข้อผิดพลาด (stderr)</summary>
                  <pre class="stderr-box mono-num">{dedupeErrorLines(job.status.raw_stderr) || "ไม่มีข้อมูลเพิ่มเติมจาก stderr"}</pre>
                </details>
              {/if}
            </div>
          {/if}
        </article>
      {/each}
    </div>
  {/if}
</section>

<style>
  .queue-shell {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
    background: var(--color-paper);
  }

  .queue-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--color-rule);
    flex-shrink: 0;
  }

  .queue-heading {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .queue-heading h2 {
    font-size: 14px;
    font-weight: var(--weight-semibold);
    color: var(--color-ink);
    white-space: nowrap;
  }

  .queue-total {
    font-size: 12px;
    color: var(--color-muted);
    white-space: nowrap;
  }

  .queue-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    padding: var(--space-8) var(--space-6);
    text-align: center;
    color: var(--color-neutral);
  }

  .empty-title {
    font-size: 14px;
    font-weight: var(--weight-medium);
    color: var(--color-ink);
  }

  .empty-note {
    font-size: 12px;
    color: var(--color-muted);
    max-width: 320px;
  }

  .queue-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .queue-row {
    padding: var(--space-3) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .row-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .row-title-block {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .row-title-line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .row-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--color-neutral);
  }

  .row-icon[data-state="loading"] {
    color: var(--color-accent);
  }

  .row-icon[data-state="ok"] {
    color: var(--color-ok);
  }

  .row-icon[data-state="warn"] {
    color: var(--color-warn);
  }

  .row-icon[data-state="error"] {
    color: var(--color-err);
  }

  .row-title {
    font-size: 13px;
    font-weight: var(--weight-medium);
    color: var(--color-ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    font-size: 12px;
    color: var(--color-muted);
  }

  .row-status-text[data-state="loading"] {
    color: var(--color-accent);
  }

  .row-status-text[data-state="ok"] {
    color: var(--color-ok);
  }

  .row-status-text[data-state="warn"] {
    color: var(--color-warn);
  }

  .row-status-text[data-state="error"] {
    color: var(--color-err);
  }

  .row-telemetry,
  .row-pct {
    font-size: 11px;
    color: var(--color-muted);
  }

  .row-actions {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex-shrink: 0;
  }

  .row-actions .btn {
    height: 28px;
    padding: 0 var(--space-2);
    font-size: 12px;
  }

  .row-progress {
    margin-top: 2px;
  }

  .recovery-banner {
    margin-top: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-left: 2px solid var(--color-err);
    background: var(--color-paper-2);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .recovery-message {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--color-ink);
  }

  .recovery-detail {
    color: var(--color-muted);
    word-break: break-word;
  }

  .recovery-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .recovery-actions .btn {
    height: 28px;
    padding: 0 var(--space-3);
    font-size: 12px;
  }

  .recovery-hint {
    font-size: 12px;
    color: var(--color-muted);
  }

  .inline-link {
    background: none;
    border: none;
    padding: 0;
    color: var(--color-accent);
    font-size: 12px;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .inline-link:hover {
    color: var(--color-accent-hover);
  }

  .inline-link:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
    border-radius: 2px;
  }

  .stderr-details {
    font-size: 11px;
    color: var(--color-muted);
  }

  .stderr-summary {
    cursor: pointer;
    user-select: none;
    font-weight: var(--weight-medium);
    color: var(--color-muted);
  }

  .stderr-summary:hover {
    color: var(--color-ink);
  }

  .stderr-summary:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
    border-radius: 2px;
  }

  .stderr-box {
    margin: var(--space-1) 0 0;
    padding: var(--space-2);
    max-height: 140px;
    overflow: auto;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius-frame);
    background: var(--color-paper);
    color: var(--color-ink);
    font-size: 11px;
    white-space: pre-wrap;
    word-break: break-word;
  }

  @media (max-width: 979px) {
    .queue-shell {
      height: auto;
    }

    .queue-list {
      overflow-y: visible;
    }

    .row-top {
      flex-wrap: wrap;
    }
  }
</style>