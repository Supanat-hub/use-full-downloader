<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    cookieAccessHint,
    dedupeErrorLines,
    errorKindLabel,
    errorRecoveryAction,
    formatDuration,
    isChromiumCookiesBrowser,
    isValidClipTimestamp,
  } from "../lib/format";
  import {
    PRESET_OPTIONS,
    appState,
    playlistEntryKey,
    presetLabel,
  } from "../lib/stores.svelte";
  import type {
    CookiesBrowser,
    DefaultPreset,
    EnqueueItem,
    FormatOption,
    UiMode,
  } from "../lib/types";
  import PlaylistPicker from "./PlaylistPicker.svelte";
  import StreamMatrix from "./StreamMatrix.svelte";

  interface Props {
    onOpenCookiesSettings?: () => void;
    onOpenOutputDirSettings?: () => void;
  }

  let { onOpenCookiesSettings, onOpenOutputDirSettings }: Props = $props();

  const BROWSER_OPTIONS: readonly { value: "" | CookiesBrowser; label: string }[] = [
    { value: "", label: "ไม่ใช้" },
    { value: "chrome", label: "Chrome" },
    { value: "edge", label: "Edge" },
    { value: "firefox", label: "Firefox" },
    { value: "brave", label: "Brave" },
  ];

  const intake = $derived(appState.intake);
  const media = $derived(intake.media);
  const uiMode = $derived<UiMode>(appState.config?.ui_mode ?? "simple");

  let selectedPreset = $state<DefaultPreset>("best_mp4");
  let selectedVideoId = $state<string | null>(null);
  let selectedAudioId = $state<string | null>(null);
  let containerOverride = $state<string>("");
  let clipStart = $state("");
  let clipEnd = $state("");
  let embedMetadata = $state(false);
  let sponsorblockRemove = $state(false);
  let selectedPlaylistIds = $state<Set<string>>(new Set());
  let writeSubs = $state(false);
  let subLangs = $state("th,en");
  let cookiesBrowser = $state<"" | CookiesBrowser>("");
  let cookiesFile = $state<string | null>(null);
  let filenameTemplate = $state("%(title)s [%(id)s].%(ext)s");
  let customArgsText = $state("");
  let enqueueBusy = $state(false);
  let recoveryBusy = $state(false);

  let lastConfigSyncKey = "";
  let lastMediaKey = "";

  $effect(() => {
    const cfg = appState.config;
    if (!cfg) {
      return;
    }
    const key = JSON.stringify([
      cfg.default_preset,
      cfg.cookies_browser,
      cfg.cookies_file,
      cfg.filename_template,
      cfg.custom_ytdlp_args,
      cfg.embed_metadata,
      cfg.sponsorblock_remove,
    ]);
    if (key !== lastConfigSyncKey) {
      lastConfigSyncKey = key;
      selectedPreset = cfg.default_preset;
      cookiesBrowser = cfg.cookies_browser ?? "";
      cookiesFile = cfg.cookies_file;
      filenameTemplate = cfg.filename_template;
      customArgsText = cfg.custom_ytdlp_args.join("\n");
      embedMetadata = cfg.embed_metadata;
      sponsorblockRemove = cfg.sponsorblock_remove;
    }
  });

  $effect(() => {
    const current = media;
    const key = current
      ? `${current.id}:${current.is_playlist}:${current.entries.length}`
      : "";
    if (key !== lastMediaKey) {
      lastMediaKey = key;
      selectedVideoId = null;
      selectedAudioId = null;
      containerOverride = "";
      clipStart = "";
      clipEnd = "";
      selectedPlaylistIds = current?.is_playlist
        ? new Set(current.entries.map((entry, index) => playlistEntryKey(entry, index)))
        : new Set();
    }
  });

  const selectedVideoFmt = $derived<FormatOption | null>(
    media && selectedVideoId
      ? (media.formats.find((fmt) => fmt.format_id === selectedVideoId) ?? null)
      : null,
  );

  const selectedAudioFmt = $derived<FormatOption | null>(
    media && selectedAudioId
      ? (media.formats.find((fmt) => fmt.format_id === selectedAudioId) ?? null)
      : null,
  );

  const computedFormatExpr = $derived.by((): {
    expr: string | null;
    label: string;
    container: string | null;
  } => {
    const container =
      uiMode === "advanced" && containerOverride ? containerOverride : null;
    if (uiMode === "advanced" && media && !media.is_playlist) {
      if (selectedVideoFmt && selectedAudioFmt) {
        return {
          expr: `${selectedVideoFmt.format_id}+${selectedAudioFmt.format_id}`,
          label: `${selectedVideoFmt.height ? `${selectedVideoFmt.height}p` : selectedVideoFmt.format_id} + ${selectedAudioFmt.ext.toUpperCase()}`,
          container,
        };
      }
      if (selectedVideoFmt) {
        return {
          expr: selectedVideoFmt.format_id,
          label: selectedVideoFmt.label,
          container,
        };
      }
      if (selectedAudioFmt) {
        return {
          expr: selectedAudioFmt.format_id,
          label: selectedAudioFmt.label,
          container,
        };
      }
    }
    return {
      expr: null,
      label: presetLabel(selectedPreset),
      container,
    };
  });

  const clipValidationError = $derived.by((): string | null => {
    if (uiMode !== "advanced" || !media || media.is_playlist) {
      return null;
    }
    if (!isValidClipTimestamp(clipStart)) {
      return "เวลาเริ่มต้นไม่ถูกต้อง (ใช้รูปแบบ 01:20 หรือ 00:01:20)";
    }
    if (!isValidClipTimestamp(clipEnd)) {
      return "เวลาสิ้นสุดไม่ถูกต้อง (ใช้รูปแบบ 03:45 หรือ 00:03:45)";
    }
    return null;
  });

  const hasAdvancedConfigDiff = $derived.by((): boolean => {
    const cfg = appState.config;
    if (!cfg) {
      return false;
    }
    const parsedArgs = parseCustomArgs(customArgsText);
    return (
      (cfg.cookies_browser ?? "") !== cookiesBrowser ||
      (cfg.cookies_file ?? null) !== cookiesFile ||
      cfg.filename_template !== filenameTemplate ||
      cfg.embed_metadata !== embedMetadata ||
      cfg.sponsorblock_remove !== sponsorblockRemove ||
      JSON.stringify(cfg.custom_ytdlp_args) !== JSON.stringify(parsedArgs)
    );
  });

  function parseCustomArgs(text: string): string[] {
    return text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0);
  }

  async function persistAdvancedConfigIfNeeded(): Promise<void> {
    if (!appState.config || !hasAdvancedConfigDiff) {
      return;
    }
    await appState.saveConfig({
      ...appState.config,
      cookies_browser: cookiesBrowser === "" ? null : cookiesBrowser,
      cookies_file: cookiesFile,
      filename_template: filenameTemplate.trim() || "%(title)s [%(id)s].%(ext)s",
      embed_metadata: embedMetadata,
      sponsorblock_remove: sponsorblockRemove,
      custom_ytdlp_args: parseCustomArgs(customArgsText),
    });
  }

  async function pickCookiesFile(): Promise<void> {
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "เลือกไฟล์ cookies.txt",
        filters: [{ name: "Cookies", extensions: ["txt"] }],
      });
      if (typeof picked === "string" && picked.trim().length > 0) {
        cookiesFile = picked;
        cookiesBrowser = "";
        await persistAdvancedConfigIfNeeded();
      }
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `เลือกไฟล์ cookies ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }

  async function clearCookiesFile(): Promise<void> {
    const prev = cookiesFile;
    cookiesFile = null;
    try {
      await persistAdvancedConfigIfNeeded();
    } catch (err) {
      cookiesFile = prev;
      appState.setNotice({
        kind: "error",
        message: `ล้างไฟล์ cookies ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }

  async function handleSaveAdvancedConfig(): Promise<void> {
    try {
      await persistAdvancedConfigIfNeeded();
      appState.setNotice({
        kind: "ok",
        message: "บันทึกการตั้งค่าขั้นสูงแล้ว",
      });
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `บันทึกการตั้งค่าไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }

  async function handleLoadPlaylist(): Promise<void> {
    if (!media) {
      return;
    }
    const targetUrl = intake.url.trim() || media.webpage_url;
    await appState.fetchMedia(targetUrl, true);
  }

  async function handleRecoveryAction(): Promise<void> {
    if (!intake.error) {
      return;
    }
    const action = errorRecoveryAction(intake.error.kind);
    if (action === "update_ytdlp") {
      const updated = await appState.installOrUpdateTool("yt_dlp");
      if (updated && intake.url.trim()) {
        await appState.fetchMedia(intake.url, intake.includePlaylist);
      }
      return;
    }
    if (action === "open_cookies") {
      if (onOpenCookiesSettings) {
        onOpenCookiesSettings();
      } else {
        appState.setDrawer("settings");
      }
      return;
    }
    if (action === "change_dir") {
      if (onOpenOutputDirSettings) {
        onOpenOutputDirSettings();
      } else {
        appState.setDrawer("settings");
      }
      return;
    }
    if (action === "retry" && intake.url.trim()) {
      await appState.fetchMedia(intake.url, intake.includePlaylist);
    }
  }

  async function pickCookiesAndRetry(): Promise<void> {
    if (recoveryBusy || !appState.config) {
      return;
    }
    recoveryBusy = true;
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "เลือกไฟล์ cookies.txt",
        filters: [{ name: "Cookies", extensions: ["txt"] }],
      });
      if (typeof picked !== "string" || picked.trim().length === 0) {
        return;
      }
      await appState.saveConfig({
        ...appState.config,
        cookies_file: picked,
        cookies_browser: null,
      });
      appState.setNotice({
        kind: "ok",
        message: "ตั้งค่าไฟล์ cookies.txt แล้ว กำลังลองดึงข้อมูลใหม่",
      });
      if (intake.url.trim()) {
        await appState.fetchMedia(intake.url, intake.includePlaylist);
      }
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `เลือกไฟล์ cookies.txt ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      recoveryBusy = false;
    }
  }

  async function disableCookiesAndRetry(): Promise<void> {
    if (recoveryBusy || !appState.config) {
      return;
    }
    recoveryBusy = true;
    try {
      await appState.saveConfig({
        ...appState.config,
        cookies_browser: null,
        cookies_file: null,
      });
      appState.setNotice({
        kind: "info",
        message: "ปิดการใช้ Cookies ชั่วคราวแล้ว กำลังลองดึงข้อมูลใหม่",
      });
      if (intake.url.trim()) {
        await appState.fetchMedia(intake.url, intake.includePlaylist);
      }
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `ปิดการใช้ Cookies ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      recoveryBusy = false;
    }
  }

  function recoveryButtonLabel(kind: NonNullable<typeof intake.error>["kind"]): string {
    const action = errorRecoveryAction(kind);
    switch (action) {
      case "update_ytdlp":
        return "อัปเดต yt-dlp แล้วลองใหม่";
      case "open_cookies":
        return "เปิดการตั้งค่า Cookies";
      case "change_dir":
        return "เปลี่ยนโฟลเดอร์บันทึก";
      case "retry":
        return "ลองใหม่อีกครั้ง";
      case "none":
        return "";
    }
  }

  async function enqueueSingle(): Promise<void> {
    if (!media || enqueueBusy) {
      return;
    }
    if (clipValidationError) {
      appState.setNotice({ kind: "error", message: clipValidationError });
      return;
    }
    enqueueBusy = true;
    try {
      await persistAdvancedConfigIfNeeded();
      const chosen = computedFormatExpr;
      const startTrim = uiMode === "advanced" ? clipStart.trim() : "";
      const endTrim = uiMode === "advanced" ? clipEnd.trim() : "";
      const item: EnqueueItem = {
        url: media.webpage_url || intake.url,
        title: media.title,
        format_label: chosen.label,
        preset: chosen.expr ? null : selectedPreset,
        format_expr: chosen.expr,
        container_override: chosen.container,
        is_playlist_item: false,
        playlist_title: null,
        write_subs: uiMode === "advanced" && writeSubs,
        sub_langs: uiMode === "advanced" && writeSubs ? subLangs.trim() || "th,en" : null,
        clip_start: startTrim || null,
        clip_end: endTrim || null,
        embed_metadata:
          uiMode === "advanced" ? embedMetadata : (appState.config?.embed_metadata ?? false),
        sponsorblock_remove:
          uiMode === "advanced"
            ? sponsorblockRemove
            : (appState.config?.sponsorblock_remove ?? false),
      };
      await appState.enqueue([item]);
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `บันทึกการตั้งค่าก่อนเพิ่มลงคิวไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      enqueueBusy = false;
    }
  }

  async function enqueuePlaylist(mode: "all" | "selected"): Promise<void> {
    if (!media || !media.is_playlist || enqueueBusy) {
      return;
    }
    const entries =
      mode === "all"
        ? media.entries
        : media.entries.filter((entry, index) =>
            selectedPlaylistIds.has(playlistEntryKey(entry, index)),
          );

    if (entries.length === 0) {
      appState.setNotice({
        kind: "warn",
        message: "กรุณาเลือกอย่างน้อย 1 รายการในเพลย์ลิสต์",
      });
      return;
    }

    enqueueBusy = true;
    try {
      await persistAdvancedConfigIfNeeded();
      const label = presetLabel(selectedPreset);
      const playlistContainer =
        uiMode === "advanced" && containerOverride ? containerOverride : null;
      const items: EnqueueItem[] = entries.map((entry) => ({
        url: entry.url,
        title: entry.title,
        format_label: label,
        preset: selectedPreset,
        format_expr: null,
        container_override: playlistContainer,
        is_playlist_item: true,
        playlist_title: media.title,
        write_subs: uiMode === "advanced" && writeSubs,
        sub_langs: uiMode === "advanced" && writeSubs ? subLangs.trim() || "th,en" : null,
        clip_start: null,
        clip_end: null,
        embed_metadata:
          uiMode === "advanced" ? embedMetadata : (appState.config?.embed_metadata ?? false),
        sponsorblock_remove:
          uiMode === "advanced"
            ? sponsorblockRemove
            : (appState.config?.sponsorblock_remove ?? false),
      }));
      await appState.enqueue(items);
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `บันทึกการตั้งค่าก่อนเพิ่มเพลย์ลิสต์ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      enqueueBusy = false;
    }
  }
</script>

<section class="inspector-shell" aria-label="รายละเอียดสื่อและตัวเลือกการดาวน์โหลด">
  {#if intake.loading}
    <div class="state-loading">
      <div class="progress-rail" data-state="loading" data-indeterminate="true">
        <div class="progress-fill"></div>
      </div>
      <div class="loading-row">
        <span class="status-dot" data-state="loading" aria-hidden="true"></span>
        <span>กำลังดึงข้อมูลสื่อจากลิงก์...</span>
      </div>
    </div>
  {:else if intake.error}
    {@const action = errorRecoveryAction(intake.error.kind)}
    {@const cleanDetail = dedupeErrorLines(intake.error.detail)}
    <div class="state-error" role="alert">
      <div class="error-header">
        <span class="status-dot" data-state="error" aria-hidden="true"></span>
        <strong>{errorKindLabel(intake.error.kind)}</strong>
      </div>
      {#if intake.error.kind === "cookie_access_error"}
        <p class="error-hint">{cookieAccessHint(intake.error.detail)}</p>
      {:else if intake.error.kind === "auth_required"}
        <p class="error-hint">
          สำหรับ Chrome, Edge และ Brave บน Windows แนะนำให้ใช้ไฟล์ cookies.txt
          (Export ด้วยส่วนขยาย Get cookies.txt LOCALLY) หรือเลือก Firefox
        </p>
      {/if}
      {#if cleanDetail}
        <p class="error-detail mono-num">{cleanDetail}</p>
      {/if}
      {#if action === "open_cookies"}
        <div class="error-actions">
          <button
            type="button"
            class="btn btn-primary"
            disabled={recoveryBusy}
            data-state={recoveryBusy ? "loading" : undefined}
            onclick={pickCookiesAndRetry}
          >
            เลือกไฟล์ cookies.txt แล้วลองใหม่
          </button>
          <button
            type="button"
            class="btn"
            onclick={handleRecoveryAction}
          >
            เปิดการตั้งค่า Cookies
          </button>
          {#if intake.error.kind === "cookie_access_error" && (appState.config?.cookies_browser || appState.config?.cookies_file)}
            <button
              type="button"
              class="btn btn-ghost"
              disabled={recoveryBusy}
              onclick={disableCookiesAndRetry}
            >
              ลองใหม่โดยไม่ใช้ Cookies
            </button>
          {/if}
        </div>
      {:else if action !== "none"}
        <div class="error-actions">
          <button
            type="button"
            class="btn btn-primary"
            disabled={action === "update_ytdlp" && Boolean(appState.toolBusy.yt_dlp)}
            data-state={action === "update_ytdlp" && appState.toolBusy.yt_dlp ? "loading" : undefined}
            onclick={handleRecoveryAction}
          >
            {recoveryButtonLabel(intake.error.kind)}
          </button>
        </div>
      {/if}
    </div>
  {:else if !media}
    <div class="empty-state">
      <p class="empty-hint">
        กด <kbd class="keycap mono-num">Ctrl+V</kbd> เพื่อวางและดึงข้อมูลทันที
      </p>
      <p class="empty-sub">รองรับ YouTube, วิดีโอเดี่ยว และเพลย์ลิสต์</p>
    </div>
  {:else}
    <div class="media-layout">
      <div class="media-thumb-wrap">
        {#if intake.thumbnailDataUrl}
          <img
            src={intake.thumbnailDataUrl}
            alt={media.title}
            class="media-thumb"
          />
        {:else}
          <div class="media-thumb-fallback" aria-hidden="true">
            <svg
              width="28"
              height="28"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <rect x="3" y="5" width="18" height="14" rx="2" />
              <polygon points="10,9 15,12 10,15" />
            </svg>
          </div>
        {/if}

        {#if media.duration !== null}
          <span class="duration-tag mono-num">{formatDuration(media.duration)}</span>
        {:else if media.is_playlist}
          <span class="duration-tag mono-num">
            {media.playlist_count ?? media.entries.length} รายการ
          </span>
        {/if}
      </div>

      <div class="media-meta">
        <div class="media-badges">
          <span class="badge">{media.extractor}</span>
          {#if media.is_playlist}
            <span class="badge" data-state="ok">Playlist</span>
          {/if}
        </div>
        <h2 class="media-title">{media.title}</h2>
        <p class="media-uploader">{media.uploader || "ไม่ระบุผู้เผยแพร่"}</p>

        {#if media.has_mixed_playlist && !media.is_playlist}
          <div class="mixed-playlist-bar">
            <button
              type="button"
              class="mixed-pill"
              onclick={handleLoadPlaylist}
            >
              <svg
                width="13"
                height="13"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <path d="M2.5 4.5h8" />
                <path d="M2.5 8h8" />
                <path d="M2.5 11.5h5" />
                <path d="M11.5 9.5l2.5 2-2.5 2" />
              </svg>
              <span>ลิงก์นี้มี Playlist ด้วย — โหลดทั้งชุด?</span>
            </button>
          </div>
        {/if}
      </div>
    </div>

    {#if uiMode === "simple"}
      <div class="simple-panel">
        <div class="preset-grid" role="group" aria-label="เลือกรูปแบบการดาวน์โหลด">
          {#each PRESET_OPTIONS as preset (preset.id)}
            <button
              type="button"
              class="preset-btn"
              aria-pressed={selectedPreset === preset.id}
              onclick={() => (selectedPreset = preset.id)}
            >
              <span class="preset-label">{preset.label}</span>
              <span class="preset-detail">{preset.detail}</span>
            </button>
          {/each}
        </div>

        <div class="cta-bar">
          {#if media.is_playlist}
            <button
              type="button"
              class="btn btn-primary cta-primary"
              disabled={enqueueBusy}
              data-state={enqueueBusy ? "loading" : undefined}
              onclick={() => enqueuePlaylist("all")}
            >
              โหลดทั้งหมด ({media.playlist_count ?? media.entries.length})
            </button>
            <button
              type="button"
              class="btn"
              onclick={() => appState.setShowPlaylistPicker(!intake.showPlaylistPicker)}
            >
              {intake.showPlaylistPicker ? "ซ่อนรายการเลือก" : "เลือกเฉพาะบางรายการ"}
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-primary cta-primary"
              disabled={enqueueBusy}
              data-state={enqueueBusy ? "loading" : undefined}
              onclick={enqueueSingle}
            >
              ดาวน์โหลด · {presetLabel(selectedPreset)}
            </button>
          {/if}
        </div>

        {#if media.is_playlist && intake.showPlaylistPicker}
          <div class="inline-picker">
            <PlaylistPicker
              entries={media.entries}
              selectedIds={selectedPlaylistIds}
              onChangeSelection={(next) => (selectedPlaylistIds = next)}
            />
            <div class="picker-cta-row">
              <button
                type="button"
                class="btn btn-primary"
                disabled={enqueueBusy || selectedPlaylistIds.size === 0}
                onclick={() => enqueuePlaylist("selected")}
              >
                เพิ่มที่เลือก ({selectedPlaylistIds.size}) ลงคิว
              </button>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <div class="advanced-panel">
        {#if media.is_playlist}
          <PlaylistPicker
            entries={media.entries}
            selectedIds={selectedPlaylistIds}
            onChangeSelection={(next) => (selectedPlaylistIds = next)}
          />
          <div class="adv-preset-row">
            <span class="field-label">Preset สำหรับรายการที่เลือก</span>
            <div class="seg-toggle adv-preset-toggle" role="group" aria-label="Preset สำหรับเพลย์ลิสต์">
              {#each PRESET_OPTIONS as preset (preset.id)}
                <button
                  type="button"
                  aria-pressed={selectedPreset === preset.id}
                  onclick={() => (selectedPreset = preset.id)}
                >
                  {preset.label}
                </button>
              {/each}
            </div>
          </div>
        {:else}
          <StreamMatrix
            formats={media.formats}
            {selectedVideoId}
            {selectedAudioId}
            onSelectVideo={(id) => (selectedVideoId = id)}
            onSelectAudio={(id) => (selectedAudioId = id)}
          />
          <div class="adv-summary-bar">
            <span class="mono-num">
              รูปแบบที่จะใช้: {computedFormatExpr.label}
              {#if computedFormatExpr.expr}
                ({computedFormatExpr.expr})
              {/if}
            </span>
            {#if selectedVideoId || selectedAudioId}
              <button
                type="button"
                class="btn btn-ghost"
                onclick={() => {
                  selectedVideoId = null;
                  selectedAudioId = null;
                }}
              >
                ใช้ Preset แทน
              </button>
            {/if}
          </div>
        {/if}

        <div class="adv-options-grid">
          <div class="adv-field">
            <label class="field-label" for="ufd-adv-container">
              Container ปลายทาง (--merge-output-format)
            </label>
            <select
              id="ufd-adv-container"
              class="input-field"
              bind:value={containerOverride}
            >
              <option value="">อัตโนมัติ (ตาม Preset)</option>
              <option value="mp4">MP4</option>
              <option value="mkv">MKV</option>
              <option value="webm">WebM</option>
            </select>
          </div>

          {#if !media.is_playlist}
            <div class="adv-field">
              <span class="field-label">ตัดช่วงเวลา (Clip / Trim)</span>
              <div class="clip-row">
                <input
                  type="text"
                  class="input-field mono-num"
                  placeholder="00:00"
                  bind:value={clipStart}
                  aria-label="เวลาเริ่มต้น"
                  data-state={clipStart && !isValidClipTimestamp(clipStart) ? "error" : undefined}
                />
                <span class="clip-sep" aria-hidden="true">–</span>
                <input
                  type="text"
                  class="input-field mono-num"
                  placeholder="01:30"
                  bind:value={clipEnd}
                  aria-label="เวลาสิ้นสุด"
                  data-state={clipEnd && !isValidClipTimestamp(clipEnd) ? "error" : undefined}
                />
              </div>
              {#if clipValidationError}
                <span class="field-hint field-hint-err">{clipValidationError}</span>
              {/if}
            </div>
          {/if}

          <div class="adv-field">
            <label class="checkbox-label">
              <input type="checkbox" bind:checked={embedMetadata} />
              <span>ฝังปก + Metadata + Chapters</span>
            </label>
          </div>

          <div class="adv-field">
            <label class="checkbox-label">
              <input type="checkbox" bind:checked={sponsorblockRemove} />
              <span>ข้ามช่วงโฆษณา (SponsorBlock)</span>
            </label>
          </div>

          <div class="adv-field">
            <label class="checkbox-label">
              <input type="checkbox" bind:checked={writeSubs} />
              <span>ดาวน์โหลดคำบรรยาย (Subtitles)</span>
            </label>
            <input
              type="text"
              class="input-field"
              placeholder="th,en"
              bind:value={subLangs}
              disabled={!writeSubs}
              aria-label="รหัสภาษาคำบรรยาย"
            />
          </div>

          <div class="adv-field">
            <label class="field-label" for="ufd-adv-browser">Cookies จากเบราว์เซอร์</label>
            <select
              id="ufd-adv-browser"
              class="input-field"
              bind:value={cookiesBrowser}
              onchange={() => {
                if (cookiesBrowser !== "") {
                  cookiesFile = null;
                }
              }}
            >
              {#each BROWSER_OPTIONS as opt (opt.value)}
                <option value={opt.value}>{opt.label}</option>
              {/each}
            </select>
            {#if isChromiumCookiesBrowser(cookiesBrowser)}
              <span class="field-hint">
                บน Windows แนะนำใช้ไฟล์ cookies.txt หรือ Firefox แทน (Chrome/Edge/Brave ล็อกไฟล์ขณะเปิด)
              </span>
            {/if}
          </div>

          <div class="adv-field">
            <span class="field-label">ไฟล์ cookies.txt</span>
            <div class="file-picker-row">
              <input
                type="text"
                class="input-field mono-num"
                value={cookiesFile ?? ""}
                placeholder="ยังไม่เลือกไฟล์"
                readonly
                aria-label="เส้นทางไฟล์ cookies.txt"
              />
              <button type="button" class="btn" onclick={pickCookiesFile}>
                เลือกไฟล์
              </button>
              {#if cookiesFile}
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={clearCookiesFile}
                >
                  ล้าง
                </button>
              {/if}
            </div>
          </div>

          <div class="adv-field">
            <label class="field-label" for="ufd-adv-template">
              รูปแบบชื่อไฟล์ (Filename Template)
            </label>
            <input
              id="ufd-adv-template"
              type="text"
              class="input-field mono-num"
              bind:value={filenameTemplate}
              spellcheck="false"
            />
          </div>

          <div class="adv-field adv-field-full">
            <label class="field-label" for="ufd-adv-args">
              Custom yt-dlp args (หนึ่งตัวเลือกต่อบรรทัด)
            </label>
            <textarea
              id="ufd-adv-args"
              class="input-field mono-num"
              rows="2"
              placeholder={`--proxy "http://127.0.0.1:8080"\n--no-mtime`}
              bind:value={customArgsText}
              spellcheck="false"
            ></textarea>
          </div>
        </div>

        <div class="cta-bar">
          {#if media.is_playlist}
            <button
              type="button"
              class="btn btn-primary cta-primary"
              disabled={enqueueBusy || selectedPlaylistIds.size === 0}
              data-state={enqueueBusy ? "loading" : undefined}
              onclick={() => enqueuePlaylist("selected")}
            >
              ดาวน์โหลดที่เลือก ({selectedPlaylistIds.size})
            </button>
            <button
              type="button"
              class="btn"
              disabled={enqueueBusy}
              onclick={() => enqueuePlaylist("all")}
            >
              โหลดทั้งหมด ({media.playlist_count ?? media.entries.length})
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-primary cta-primary"
              disabled={enqueueBusy}
              data-state={enqueueBusy ? "loading" : undefined}
              onclick={enqueueSingle}
            >
              เพิ่มลงคิว · {computedFormatExpr.label}
            </button>
          {/if}

          {#if hasAdvancedConfigDiff}
            <button
              type="button"
              class="btn btn-ghost"
              onclick={handleSaveAdvancedConfig}
            >
              บันทึกค่าเริ่มต้น
            </button>
          {/if}
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .inspector-shell {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-4) var(--space-6);
    border-bottom: 1px solid var(--color-rule);
    background: var(--color-paper);
  }

  /* Empty state */
  .empty-state {
    min-height: 180px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    text-align: center;
  }

  .empty-hint {
    font-size: 14px;
    color: var(--color-ink);
  }

  .empty-sub {
    font-size: 12px;
    color: var(--color-muted);
  }

  .keycap {
    display: inline-block;
    padding: 1px 6px;
    font-size: 12px;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius-frame);
    background: var(--color-paper-2);
    color: var(--color-ink);
  }

  /* Loading state */
  .state-loading {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4) 0;
  }

  .loading-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 13px;
    color: var(--color-muted);
  }

  /* Error state */
  .state-error {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-left: 2px solid var(--color-err);
    background: var(--color-paper-2);
  }

  .error-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--color-ink);
    font-size: 13px;
  }

  .error-hint {
    font-size: 12px;
    color: var(--color-ink);
    line-height: 1.45;
  }

  .error-detail {
    font-size: 11px;
    color: var(--color-muted);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 96px;
    overflow-y: auto;
  }

  .error-actions {
    margin-top: var(--space-1);
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  /* Media header */
  .media-layout {
    display: grid;
    grid-template-columns: 240px minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }

  .media-thumb-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-frame);
    border: 1px solid var(--color-rule);
    background: var(--color-paper-2);
    overflow: hidden;
  }

  .media-thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .media-thumb-fallback {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--color-neutral);
  }

  .duration-tag {
    position: absolute;
    right: var(--space-2);
    bottom: var(--space-2);
    padding: 1px 6px;
    border-radius: var(--radius-frame);
    background: var(--color-ink);
    color: var(--color-paper);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.4;
  }

  .media-meta {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .media-badges {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-bottom: var(--space-1);
  }

  .media-title {
    font-size: 18px;
    font-weight: var(--weight-bold);
    color: var(--color-ink);
    line-height: 1.3;
    word-break: break-word;
  }

  .media-uploader {
    font-size: 13px;
    color: var(--color-muted);
  }

  .mixed-playlist-bar {
    margin-top: var(--space-2);
  }

  .mixed-pill {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-ctrl);
    border: 1px solid var(--color-accent);
    background: var(--color-paper-2);
    color: var(--color-accent);
    font-size: 12px;
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  .mixed-pill:hover {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }

  .mixed-pill:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
  }

  /* Simple mode */
  .simple-panel,
  .advanced-panel {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--color-rule);
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-2);
  }

  .preset-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-ctrl);
    border: 1px solid var(--color-rule);
    background: var(--color-paper-2);
    color: var(--color-ink);
    cursor: pointer;
    text-align: left;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      border-color var(--duration-fast) var(--ease-standard);
  }

  .preset-btn:hover {
    background: var(--color-paper-3);
    border-color: var(--color-neutral);
  }

  .preset-btn:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
  }

  .preset-btn[aria-pressed="true"] {
    background: var(--color-paper);
    border-color: var(--color-accent);
    box-shadow: inset 0 -2px 0 var(--color-accent);
  }

  .preset-label {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: var(--weight-semibold);
    color: var(--color-ink);
  }

  .preset-detail {
    font-size: 11px;
    color: var(--color-muted);
  }

  .cta-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .cta-primary {
    min-width: 200px;
  }

  .inline-picker {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-top: var(--space-2);
  }

  .picker-cta-row {
    display: flex;
    justify-content: flex-end;
  }

  /* Advanced mode */
  .adv-preset-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .adv-preset-toggle {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    width: 100%;
  }

  .adv-preset-toggle > button {
    min-width: 0;
  }

  .adv-summary-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    font-size: 12px;
    color: var(--color-muted);
  }

  .adv-options-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
    padding-top: var(--space-2);
    border-top: 1px solid var(--color-rule);
  }

  .adv-field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .adv-field-full {
    grid-column: 1 / -1;
  }

  .field-label {
    font-size: 12px;
    font-weight: var(--weight-medium);
    color: var(--color-muted);
  }

  .field-hint {
    font-size: 11px;
    color: var(--color-muted);
    line-height: 1.4;
  }

  .checkbox-label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 12px;
    font-weight: var(--weight-medium);
    color: var(--color-ink);
    cursor: pointer;
  }

  .checkbox-label input[type="checkbox"] {
    accent-color: var(--color-accent);
  }

  .file-picker-row,
  .clip-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .clip-sep {
    color: var(--color-muted);
    font-size: 12px;
    flex-shrink: 0;
  }

  .field-hint-err {
    color: var(--color-err);
  }

  @media (max-width: 900px) {
    .media-layout {
      grid-template-columns: minmax(0, 1fr);
    }

    .media-thumb-wrap {
      max-width: 320px;
    }

    .preset-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .adv-preset-toggle {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .adv-options-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
