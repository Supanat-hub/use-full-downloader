<script lang="ts">
  import { onMount } from "svelte";
  import CommandStrip from "./components/CommandStrip.svelte";
  import IntakeInspector from "./components/IntakeInspector.svelte";
  import SettingsDrawer from "./components/SettingsDrawer.svelte";
  import SetupChecklist from "./components/SetupChecklist.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import ToolManagerDrawer from "./components/ToolManagerDrawer.svelte";
  import TransferQueue from "./components/TransferQueue.svelte";
  import { appState } from "./lib/stores.svelte";

  type SettingsFocusSection = "none" | "cookies" | "output_dir";

  let settingsFocus = $state<SettingsFocusSection>("none");

  const needsSetup = $derived(Boolean(appState.tools?.needs_setup));
  const isToolsOpen = $derived(appState.activeDrawer === "tools");
  const isSettingsOpen = $derived(appState.activeDrawer === "settings");

  $effect(() => {
    const theme = appState.config?.theme;
    if (theme && typeof document !== "undefined") {
      document.documentElement.dataset.theme = theme;
    }
  });

  onMount(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    void appState.init().then((cleanup) => {
      if (!active) {
        cleanup();
        return;
      }
      unlisten = cleanup;
      if (
        appState.tools &&
        !appState.tools.needs_setup &&
        (typeof navigator === "undefined" || navigator.onLine !== false)
      ) {
        void appState.checkToolUpdates(false);
      }
    });

    return () => {
      active = false;
      unlisten?.();
    };
  });

  function openToolsDrawer(): void {
    appState.setDrawer("tools");
  }

  function openSettingsDrawer(focus: SettingsFocusSection = "none"): void {
    settingsFocus = focus;
    appState.setDrawer("settings");
  }

  function closeActiveDrawer(): void {
    appState.closeDrawer();
    settingsFocus = "none";
  }

  function isEditableElement(el: Element | null): boolean {
    if (!el || !(el instanceof HTMLElement)) {
      return false;
    }
    const tag = el.tagName.toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select") {
      return true;
    }
    if (el.isContentEditable) {
      return true;
    }
    return el.getAttribute("contenteditable") === "true" || el.closest('[contenteditable="true"]') !== null;
  }

  async function handleGlobalKeydown(event: KeyboardEvent): Promise<void> {
    if (event.key === "Escape") {
      if (appState.activeDrawer !== "none") {
        event.preventDefault();
        closeActiveDrawer();
      }
      return;
    }

    const mod = event.ctrlKey || event.metaKey;
    if (!mod || event.altKey) {
      return;
    }

    if (event.key === "," && !event.shiftKey) {
      event.preventDefault();
      if (isSettingsOpen) {
        closeActiveDrawer();
      } else {
        openSettingsDrawer("none");
      }
      return;
    }

    if (event.key.toLowerCase() === "v" && !event.shiftKey) {
      if (needsSetup || appState.activeDrawer !== "none") {
        return;
      }
      if (isEditableElement(document.activeElement)) {
        return;
      }
      event.preventDefault();
      try {
        const text = (await navigator.clipboard.readText()).trim();
        if (text && /^https?:\/\//i.test(text)) {
          appState.setIntakeUrl(text);
          await appState.fetchMedia(text, false);
        } else if (text) {
          appState.setIntakeUrl(text);
          appState.setNotice({
            kind: "info",
            message: "วางข้อความจากคลิปบอร์ดแล้ว — กด Enter เพื่อดึงข้อมูล",
          });
        }
      } catch (err) {
        appState.setNotice({
          kind: "error",
          message: `อ่านคลิปบอร์ดไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`,
        });
      }
    }
  }

  function noticeDotState(kind: NonNullable<typeof appState.notice>["kind"]): string {
    switch (kind) {
      case "ok":
        return "ok";
      case "warn":
        return "warn";
      case "error":
        return "error";
      case "info":
        return "loading";
    }
  }
</script>

<svelte:window onkeydown={handleGlobalKeydown} />

<div class="app-frame">
  {#if appState.initializing && !appState.tools}
    <main class="boot-state" aria-live="polite">
      <span class="wordmark">[ ufd ]</span>
      <div class="progress-rail boot-rail" data-state="loading" data-indeterminate="true">
        <div class="progress-fill"></div>
      </div>
      <p class="boot-label">กำลังตรวจสอบเครื่องมือและตั้งค่า...</p>
    </main>
  {:else if needsSetup}
    <div class="setup-layout">
      <header class="setup-top-bar">
        <span class="wordmark">[ ufd ]</span>
        <span class="setup-top-title">ตั้งค่าครั้งแรก</span>
      </header>
      <main class="setup-main">
        <SetupChecklist />
      </main>
      <StatusBar
        onOpenTools={openToolsDrawer}
        onOpenSettings={() => openSettingsDrawer("none")}
      />
    </div>
  {:else}
    <div class="workbench">
      <CommandStrip />

      <main class="workbench-body">
        <div class="pane pane-inspector">
          <IntakeInspector
            onOpenCookiesSettings={() => openSettingsDrawer("cookies")}
            onOpenOutputDirSettings={() => openSettingsDrawer("output_dir")}
          />
        </div>
        <div class="pane pane-queue">
          <TransferQueue
            onOpenCookiesSettings={() => openSettingsDrawer("cookies")}
            onOpenOutputDirSettings={() => openSettingsDrawer("output_dir")}
            onOpenToolManager={openToolsDrawer}
          />
        </div>
      </main>

      <StatusBar
        onOpenTools={openToolsDrawer}
        onOpenSettings={() => openSettingsDrawer("none")}
      />
    </div>
  {/if}

  {#if appState.notice}
    <div
      class="notice-strip"
      role={appState.notice.kind === "error" ? "alert" : "status"}
      data-kind={appState.notice.kind}
    >
      <span
        class="status-dot"
        data-state={noticeDotState(appState.notice.kind)}
        aria-hidden="true"
      ></span>
      <span class="notice-text">{appState.notice.message}</span>
      <button
        type="button"
        class="btn btn-ghost notice-close"
        aria-label="ปิดการแจ้งเตือน"
        onclick={() => appState.clearNotice()}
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
      </button>
    </div>
  {/if}

  <ToolManagerDrawer isOpen={isToolsOpen} onClose={closeActiveDrawer} />
  <SettingsDrawer
    isOpen={isSettingsOpen}
    focusSection={settingsFocus}
    onClose={closeActiveDrawer}
  />
</div>

<style>
  .app-frame {
    position: relative;
    height: 100%;
    width: 100%;
    overflow-x: clip;
    background: var(--color-paper);
    color: var(--color-ink);
  }

  .boot-state {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-6);
  }

  .boot-rail {
    width: 200px;
  }

  .boot-label {
    font-size: 13px;
    color: var(--color-muted);
  }

  .setup-layout,
  .workbench {
    height: 100%;
    width: 100%;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow-x: clip;
  }

  .setup-top-bar {
    height: var(--height-command-strip);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--color-rule);
    background: var(--color-paper);
    flex-shrink: 0;
  }

  .setup-top-title {
    font-size: 13px;
    color: var(--color-muted);
  }

  .setup-main {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .workbench-body {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(420px, 48%) minmax(0, 1fr);
    overflow: hidden;
  }

  .pane {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    overflow-x: clip;
  }

  .pane-inspector {
    border-right: 1px solid var(--color-rule);
  }

  .pane-queue {
    display: flex;
    flex-direction: column;
  }

  .notice-strip {
    position: fixed;
    right: var(--space-4);
    bottom: calc(var(--height-status-bar) + var(--space-3));
    z-index: 60;
    max-width: min(440px, calc(100vw - var(--space-8)));
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule);
    border-left: 2px solid var(--color-neutral);
    border-radius: var(--radius-frame);
    font-size: 12px;
    color: var(--color-ink);
  }

  .notice-strip[data-kind="ok"] {
    border-left-color: var(--color-ok);
  }

  .notice-strip[data-kind="warn"] {
    border-left-color: var(--color-warn);
  }

  .notice-strip[data-kind="error"] {
    border-left-color: var(--color-err);
  }

  .notice-strip[data-kind="info"] {
    border-left-color: var(--color-accent);
  }

  .notice-text {
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }

  .notice-close {
    height: 24px;
    width: 24px;
    padding: 0;
    flex-shrink: 0;
  }

  @media (max-width: 979px) {
    .workbench-body {
      display: flex;
      flex-direction: column;
      overflow-y: auto;
      overflow-x: clip;
    }

    .pane {
      overflow-y: visible;
    }

    .pane-inspector {
      border-right: none;
    }
  }
</style>