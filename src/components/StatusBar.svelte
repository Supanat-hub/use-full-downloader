<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { appState } from "../lib/stores.svelte";
  import type { ThemeMode } from "../lib/types";

  interface Props {
    onOpenTools: () => void;
    onOpenSettings: () => void;
  }

  let { onOpenTools, onOpenSettings }: Props = $props();

  let pickingDir = $state(false);

  const tools = $derived(appState.tools);
  const config = $derived(appState.config);
  const currentTheme = $derived<ThemeMode>(config?.theme ?? "auto");

  const ytdlpUpdateAvailable = $derived(
    appState.toolUpdates.some(
      (entry) => entry.status === "update_available" && entry.tool_id === "yt_dlp",
    ),
  );

  const ytdlpVersion = $derived(tools?.ytdlp.version ?? (tools?.ytdlp.path ? "ok" : "missing"));
  const ytdlpChannel = $derived(tools?.ytdlp.channel ?? config?.ytdlp_channel ?? "stable");
  const ffmpegOk = $derived(Boolean(tools?.ffmpeg.path && tools?.ffprobe.path));
  const jsLabel = $derived.by(() => {
    if (!tools?.js_runtime) {
      return "js missing";
    }
    return tools.js_runtime.kind === "deno" ? "deno ok" : "node ok";
  });

  const outputDir = $derived(config?.output_dir ?? "");
  const outputBasename = $derived.by(() => {
    const raw = outputDir.trim();
    if (!raw) {
      return "เลือกโฟลเดอร์";
    }
    const normalized = raw.replace(/[\\/]+$/, "");
    if (!normalized) {
      return raw;
    }
    const segments = normalized.split(/[\\/]/);
    return segments[segments.length - 1] || normalized;
  });

  const themeLabel = $derived.by(() => {
    switch (currentTheme) {
      case "auto":
        return "Auto";
      case "light":
        return "Light";
      case "dark":
        return "Dark";
    }
  });

  async function cycleTheme(): Promise<void> {
    const next: ThemeMode =
      currentTheme === "auto" ? "light" : currentTheme === "light" ? "dark" : "auto";
    await appState.setTheme(next);
  }

  async function handleFolderClick(): Promise<void> {
    if (!config) {
      onOpenSettings();
      return;
    }
    if (pickingDir) {
      return;
    }
    pickingDir = true;
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "เลือกโฟลเดอร์ปลายทางสำหรับดาวน์โหลด",
        defaultPath: config.output_dir || undefined,
      });
      if (typeof selected === "string" && selected.trim().length > 0) {
        await appState.saveConfig({ ...config, output_dir: selected });
        appState.setNotice({
          kind: "ok",
          message: `เปลี่ยนโฟลเดอร์ปลายทางเป็น ${selected}`,
        });
      }
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `เลือกโฟลเดอร์ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      pickingDir = false;
    }
  }
</script>

<footer class="status-bar" aria-label="แถบสถานะระบบ">
  <button
    type="button"
    class="status-segment status-tools-btn"
    onclick={onOpenTools}
    title="เปิดหน้าจัดการเครื่องมือและตรวจสอบอัปเดต"
  >
    <span class="telemetry-item mono-num">
      <span
        class="status-dot"
        data-state={
          !tools?.ytdlp.path
            ? "error"
            : ytdlpUpdateAvailable
              ? "warn"
              : "ok"
        }
        aria-hidden="true"
      ></span>
      <span>yt-dlp {ytdlpVersion} [{ytdlpChannel}]</span>
    </span>

    <span class="sep" aria-hidden="true">·</span>

    <span class="telemetry-item mono-num">
      <span
        class="status-dot"
        data-state={ffmpegOk ? "ok" : "warn"}
        aria-hidden="true"
      ></span>
      <span>{ffmpegOk ? "ffmpeg ok" : "ffmpeg missing"}</span>
    </span>

    <span class="sep" aria-hidden="true">·</span>

    <span class="telemetry-item mono-num">
      <span
        class="status-dot"
        data-state={tools?.js_runtime ? "ok" : "warn"}
        aria-hidden="true"
      ></span>
      <span>{jsLabel}</span>
    </span>

    {#if appState.appUpdate}
      <span class="app-update-pill mono-num">
        อัปเดต v{appState.appUpdate.version}
      </span>
    {/if}
  </button>

  <div class="status-right">
    <button
      type="button"
      class="status-segment status-dir-btn"
      onclick={handleFolderClick}
      disabled={pickingDir}
      title={outputDir ? `โฟลเดอร์ปลายทาง: ${outputDir} (คลิกเพื่อเปลี่ยน)` : "เลือกโฟลเดอร์ปลายทาง"}
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M2 4.5h4l1.5 1.5H14v6.5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4.5z" />
      </svg>
      <span class="dir-name mono-num">{outputBasename}</span>
    </button>

    <button
      type="button"
      class="status-segment"
      onclick={() => appState.openOutputFile(outputDir)}
      disabled={!outputDir}
      title="เปิดโฟลเดอร์ดาวน์โหลด"
      aria-label="เปิดโฟลเดอร์ดาวน์โหลด"
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M6 3h7v7" />
        <path d="M13 3L6.5 9.5" />
        <path d="M11 9.5v3a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h3" />
      </svg>
    </button>

    <span class="rule-v" aria-hidden="true"></span>

    <button
      type="button"
      class="status-segment mono-num"
      onclick={cycleTheme}
      title="สลับธีม (Auto / Light / Dark)"
      aria-label="สลับธีม ปัจจุบัน {themeLabel}"
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        {#if currentTheme === "light"}
          <circle cx="8" cy="8" r="3" />
          <path d="M8 2v1.5M8 12.5V14M2 8h1.5M12.5 8H14" />
        {:else if currentTheme === "dark"}
          <path d="M12.5 9.8A5 5 0 1 1 6.2 3.5a4 4 0 0 0 6.3 6.3z" />
        {:else}
          <circle cx="8" cy="8" r="5" />
          <path d="M8 3v10" />
        {/if}
      </svg>
      <span>{themeLabel}</span>
    </button>

    <span class="rule-v" aria-hidden="true"></span>

    <button
      type="button"
      class="status-segment"
      onclick={onOpenSettings}
      title="ตั้งค่า (Ctrl+,)"
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <circle cx="8" cy="8" r="2.2" />
        <path d="M8 2v1.5M8 12.5V14M2 8h1.5M12.5 8H14M3.75 3.75l1.05 1.05M11.2 11.2l1.05 1.05M12.25 3.75L11.2 4.8M4.8 11.2l-1.05 1.05" />
      </svg>
      <span>ตั้งค่า</span>
    </button>
  </div>
</footer>

<style>
  .status-bar {
    height: var(--height-status-bar);
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    background: var(--color-paper-2);
    border-top: 1px solid var(--color-rule);
    font-size: 11px;
    color: var(--color-muted);
    flex-shrink: 0;
    overflow: hidden;
  }

  .status-right {
    display: flex;
    align-items: stretch;
    min-width: 0;
    flex-shrink: 0;
  }

  .status-segment {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2);
    border: none;
    background: transparent;
    color: var(--color-muted);
    font-size: 11px;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  .status-segment:hover:where(:not(:disabled)) {
    background: var(--color-paper-3);
    color: var(--color-ink);
  }

  .status-segment:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: -2px;
  }

  .status-segment:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .status-tools-btn {
    min-width: 0;
    overflow: hidden;
    gap: 6px;
  }

  .telemetry-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .sep {
    color: var(--color-neutral);
  }

  .rule-v {
    width: 1px;
    background: var(--color-rule);
    margin: 6px 0;
  }

  .dir-name {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .app-update-pill {
    margin-left: var(--space-1);
    padding: 1px 5px;
    border: 1px solid var(--color-accent);
    border-radius: var(--radius-frame);
    color: var(--color-accent);
    font-size: 10px;
    line-height: 1.25;
  }
</style>