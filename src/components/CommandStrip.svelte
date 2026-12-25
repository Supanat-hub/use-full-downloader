<script lang="ts">
  import { extractUrlsFromText } from "../lib/format";
  import { appState } from "../lib/stores.svelte";
  import type { UiMode } from "../lib/types";

  const uiMode = $derived<UiMode>(appState.config?.ui_mode ?? "simple");
  const isLoading = $derived(appState.intake.loading);
  const urlValue = $derived(appState.intake.url);
  const hasContent = $derived(
    urlValue.length > 0 || appState.intake.media !== null || appState.intake.error !== null,
  );

  let inputEl = $state<HTMLInputElement | null>(null);

  function handleInput(event: Event): void {
    const target = event.currentTarget as HTMLInputElement;
    appState.setIntakeUrl(target.value);
  }

  async function handleSubmit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const target = urlValue.trim();
    if (!target || isLoading) {
      return;
    }
    await appState.fetchMedia(target, false);
  }

  async function handlePasteClick(): Promise<void> {
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) {
        appState.setNotice({
          kind: "info",
          message: "ไม่พบข้อความในคลิปบอร์ด",
        });
        return;
      }
      const urls = extractUrlsFromText(text);
      if (urls.length >= 2) {
        await appState.enqueueBatchUrls(urls);
        return;
      }
      const target = urls[0] ?? text;
      appState.setIntakeUrl(target);
      await appState.fetchMedia(target, false);
    } catch (err) {
      appState.setNotice({
        kind: "error",
        message: `อ่านคลิปบอร์ดไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }

  function handleInputPaste(event: ClipboardEvent): void {
    const text = event.clipboardData?.getData("text")?.trim() ?? "";
    if (!text) {
      return;
    }
    const urls = extractUrlsFromText(text);
    if (urls.length >= 2) {
      event.preventDefault();
      void appState.enqueueBatchUrls(urls);
    } else if (urls.length === 1) {
      event.preventDefault();
      appState.setIntakeUrl(urls[0]);
      void appState.fetchMedia(urls[0], false);
    }
  }

  function handleClear(): void {
    appState.clearIntake();
    inputEl?.focus();
  }

  async function handleModeChange(mode: UiMode): Promise<void> {
    await appState.setUiMode(mode);
  }
</script>

<header class="command-strip">
  <div class="wordmark brand" aria-label="Use Full Downloader">[ ufd ]</div>

  <form class="command-form" onsubmit={handleSubmit} novalidate>
    <label for="ufd-url-input" class="sr-only">วางลิงก์วิดีโอหรือเพลย์ลิสต์</label>
    <input
      bind:this={inputEl}
      id="ufd-url-input"
      type="url"
      class="input-field url-input"
      placeholder="วางลิงก์วิดีโอหรือเพลย์ลิสต์ที่นี่..."
      value={urlValue}
      oninput={handleInput}
      onpaste={handleInputPaste}
      autocomplete="off"
      spellcheck="false"
      data-state={isLoading ? "loading" : appState.intake.error ? "error" : undefined}
    />

    <button
      type="button"
      class="btn"
      onclick={handlePasteClick}
      disabled={isLoading}
      title="วางจากคลิปบอร์ดและดึงข้อมูลทันที"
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
        <rect x="4" y="3.5" width="8" height="10" rx="1.25" />
        <path d="M6 3.5V2.75A.75.75 0 0 1 6.75 2h2.5a.75.75 0 0 1 .75.75v.75" />
      </svg>
      <span>วาง</span>
    </button>

    {#if hasContent}
      <button
        type="button"
        class="btn btn-ghost"
        onclick={handleClear}
        disabled={isLoading}
        title="ล้างช่องลิงก์"
        aria-label="ล้างช่องลิงก์"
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
          <path d="M4 4l8 8" />
          <path d="M12 4l-8 8" />
        </svg>
        <span>ล้าง</span>
      </button>
    {/if}

    {#if isLoading}
      <button
        type="button"
        class="btn"
        onclick={() => appState.cancelFetch()}
        title="ยกเลิกการดึงข้อมูล"
      >
        ยกเลิก
      </button>
    {:else}
      <button
        type="submit"
        class="btn"
        disabled={!urlValue.trim()}
      >
        ดึงข้อมูล
      </button>
    {/if}
  </form>

  <div class="seg-toggle mode-toggle" role="group" aria-label="โหมดการทำงาน">
    <button
      type="button"
      aria-pressed={uiMode === "simple"}
      onclick={() => handleModeChange("simple")}
    >
      Simple
    </button>
    <button
      type="button"
      aria-pressed={uiMode === "advanced"}
      onclick={() => handleModeChange("advanced")}
    >
      Advanced
    </button>
  </div>
</header>

<style>
  .command-strip {
    height: var(--height-command-strip);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    background: var(--color-paper);
    border-bottom: 1px solid var(--color-rule);
    flex-shrink: 0;
  }

  .brand {
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 500;
    color: var(--color-ink);
    white-space: nowrap;
    flex-shrink: 0;
    letter-spacing: -0.02em;
  }

  .command-form {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .url-input {
    flex: 1;
    min-width: 0;
  }

  .mode-toggle {
    flex-shrink: 0;
  }
</style>
