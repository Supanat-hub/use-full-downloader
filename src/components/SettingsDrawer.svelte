<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { tick } from "svelte";
  import { cookieAccessHint, isChromiumCookiesBrowser } from "../lib/format";
  import * as ipc from "../lib/ipc";
  import { PRESET_OPTIONS, appState } from "../lib/stores.svelte";
  import type {
    CloseBehavior,
    CookiesBrowser,
    CookieTestResult,
    DefaultPreset,
    ThemeMode,
  } from "../lib/types";

  type FocusSection = "none" | "cookies" | "output_dir";

  interface Props {
    isOpen: boolean;
    focusSection?: FocusSection;
    onClose: () => void;
  }

  let { isOpen, focusSection = "none", onClose }: Props = $props();

  const BROWSER_OPTIONS: readonly { value: "" | CookiesBrowser; label: string }[] = [
    { value: "", label: "ไม่ใช้ (none)" },
    { value: "chrome", label: "Chrome" },
    { value: "edge", label: "Edge" },
    { value: "firefox", label: "Firefox" },
    { value: "brave", label: "Brave" },
  ];

  const THEME_OPTIONS: readonly { value: ThemeMode; label: string }[] = [
    { value: "auto", label: "Auto" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  const CLOSE_BEHAVIOR_OPTIONS: readonly { value: CloseBehavior; label: string }[] = [
    { value: "hide_to_tray", label: "พับลง Tray" },
    { value: "ask", label: "ถามยืนยัน" },
    { value: "quit", label: "ปิดทันที" },
  ];

  const CONCURRENCY_OPTIONS = [1, 2, 3, 4] as const;
  const DEFAULT_TEMPLATE = "%(title)s [%(id)s].%(ext)s";

  let outputDir = $state("");
  let maxConcurrent = $state(2);
  let defaultPreset = $state<DefaultPreset>("best_mp4");
  let cookiesBrowser = $state<"" | CookiesBrowser>("");
  let cookiesFile = $state<string | null>(null);
  let filenameTemplate = $state(DEFAULT_TEMPLATE);
  let theme = $state<ThemeMode>("auto");
  let closeBehavior = $state<CloseBehavior>("hide_to_tray");
  let notifyOnComplete = $state(true);
  let embedMetadata = $state(false);
  let sponsorblockRemove = $state(false);
  let rateLimit = $state("");
  let customArgsText = $state("");

  let saving = $state(false);
  let saveError = $state<string | null>(null);
  let pickingDir = $state(false);
  let pickingCookies = $state(false);
  let testingCookies = $state(false);
  let cookieTestResult = $state<CookieTestResult | null>(null);

  let outputDirEl = $state<HTMLDivElement | null>(null);
  let outputPickBtnEl = $state<HTMLButtonElement | null>(null);
  let cookiesSectionEl = $state<HTMLDivElement | null>(null);
  let cookiesSelectEl = $state<HTMLSelectElement | null>(null);

  let wasOpen = false;

  function hydrateFromConfig(): void {
    const cfg = appState.config;
    if (!cfg) {
      return;
    }
    outputDir = cfg.output_dir;
    maxConcurrent = Math.min(4, Math.max(1, Math.round(cfg.max_concurrent || 2)));
    defaultPreset = cfg.default_preset;
    cookiesBrowser = cfg.cookies_browser ?? "";
    cookiesFile = cfg.cookies_file;
    filenameTemplate = cfg.filename_template || DEFAULT_TEMPLATE;
    theme = cfg.theme;
    closeBehavior = cfg.close_behavior;
    notifyOnComplete = cfg.notify_on_complete;
    embedMetadata = cfg.embed_metadata;
    sponsorblockRemove = cfg.sponsorblock_remove;
    rateLimit = cfg.rate_limit ?? "";
    customArgsText = cfg.custom_ytdlp_args.join("\n");
    cookieTestResult = null;
    saveError = null;
  }

  $effect(() => {
    if (isOpen && !wasOpen) {
      hydrateFromConfig();
      if (focusSection === "cookies") {
        void tick().then(() => {
          cookiesSectionEl?.scrollIntoView({ block: "center", behavior: "smooth" });
          cookiesSelectEl?.focus();
        });
      } else if (focusSection === "output_dir") {
        void tick().then(() => {
          outputDirEl?.scrollIntoView({ block: "center", behavior: "smooth" });
          outputPickBtnEl?.focus();
        });
      }
    }
    wasOpen = isOpen;
  });

  function parseCustomArgs(text: string): string[] {
    return text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0);
  }

  async function pickOutputDir(): Promise<void> {
    if (pickingDir) {
      return;
    }
    pickingDir = true;
    saveError = null;
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "เลือกโฟลเดอร์ปลายทางสำหรับดาวน์โหลด",
        defaultPath: outputDir.trim() || undefined,
      });
      if (typeof selected === "string" && selected.trim().length > 0) {
        outputDir = selected;
      }
    } catch (err) {
      saveError = `เลือกโฟลเดอร์ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`;
    } finally {
      pickingDir = false;
    }
  }

  async function pickCookiesFile(): Promise<void> {
    if (pickingCookies) {
      return;
    }
    pickingCookies = true;
    saveError = null;
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: "เลือกไฟล์ cookies.txt",
        filters: [{ name: "Cookies", extensions: ["txt"] }],
      });
      if (typeof selected === "string" && selected.trim().length > 0) {
        cookiesFile = selected;
        cookiesBrowser = "";
        cookieTestResult = null;
      }
    } catch (err) {
      saveError = `เลือกไฟล์ cookies.txt ไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`;
    } finally {
      pickingCookies = false;
    }
  }

  function clearCookiesFile(): void {
    cookiesFile = null;
    cookieTestResult = null;
  }

  async function handleTestCookies(): Promise<void> {
    if (testingCookies) {
      return;
    }
    testingCookies = true;
    cookieTestResult = null;
    try {
      const browser = cookiesBrowser === "" ? null : cookiesBrowser;
      cookieTestResult = await ipc.testCookies(browser, cookiesFile);
    } catch (err) {
      cookieTestResult = {
        ok: false,
        kind: null,
        message: "ทดสอบ Cookies ไม่สำเร็จ",
        detail: err instanceof Error ? err.message : String(err),
      };
    } finally {
      testingCookies = false;
    }
  }

  async function handleSave(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!appState.config || saving) {
      return;
    }

    const cleanDir = outputDir.trim();
    if (!cleanDir) {
      saveError = "กรุณาระบุโฟลเดอร์ปลายทางสำหรับบันทึกไฟล์";
      return;
    }

    saving = true;
    saveError = null;
    try {
      await appState.saveConfig({
        ...appState.config,
        output_dir: cleanDir,
        max_concurrent: maxConcurrent,
        default_preset: defaultPreset,
        cookies_browser: cookiesBrowser === "" ? null : cookiesBrowser,
        cookies_file: cookiesFile,
        filename_template: filenameTemplate.trim() || DEFAULT_TEMPLATE,
        theme,
        close_behavior: closeBehavior,
        notify_on_complete: notifyOnComplete,
        embed_metadata: embedMetadata,
        sponsorblock_remove: sponsorblockRemove,
        rate_limit: rateLimit.trim() || null,
        custom_ytdlp_args: parseCustomArgs(customArgsText),
      });
      appState.setNotice({
        kind: "ok",
        message: "บันทึกการตั้งค่าเรียบร้อยแล้ว",
      });
      onClose();
    } catch (err) {
      const message = `บันทึกการตั้งค่าไม่สำเร็จ: ${err instanceof Error ? err.message : String(err)}`;
      saveError = message;
      appState.setNotice({ kind: "error", message });
    } finally {
      saving = false;
    }
  }
</script>

{#if isOpen}
  <button
    type="button"
    class="drawer-backdrop"
    aria-label="ปิดหน้าการตั้งค่า"
    onclick={onClose}
  ></button>
{/if}

<div
  class="drawer settings-drawer"
  data-open={isOpen ? "true" : "false"}
  role="dialog"
  aria-modal="true"
  aria-labelledby="ufd-settings-drawer-title"
  aria-hidden={!isOpen}
  inert={!isOpen}
>
  <header class="drawer-header">
    <div>
      <h2 id="ufd-settings-drawer-title">การตั้งค่า</h2>
      <p class="drawer-subtitle">ค่าเริ่มต้นสำหรับการดาวน์โหลด คิว และ Cookies</p>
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

  <form class="settings-form" onsubmit={handleSave} novalidate>
    <div class="drawer-body">
      {#if saveError}
        <div class="inline-error" role="alert">
          <span class="status-dot" data-state="error" aria-hidden="true"></span>
          <span>{saveError}</span>
        </div>
      {/if}

      <!-- Output Directory -->
      <div class="field-group" bind:this={outputDirEl}>
        <label class="field-label" for="ufd-set-output-dir">โฟลเดอร์ปลายทาง</label>
        <div class="picker-row">
          <input
            id="ufd-set-output-dir"
            type="text"
            class="input-field mono-num"
            bind:value={outputDir}
            placeholder="เลือกโฟลเดอร์สำหรับบันทึกไฟล์"
            spellcheck="false"
          />
          <button
            bind:this={outputPickBtnEl}
            type="button"
            class="btn"
            disabled={pickingDir}
            onclick={pickOutputDir}
          >
            เลือกโฟลเดอร์
          </button>
        </div>
      </div>

      <!-- Concurrency -->
      <div class="field-group">
        <span class="field-label">จำนวนดาวน์โหลดพร้อมกัน</span>
        <div class="seg-toggle" role="group" aria-label="จำนวนดาวน์โหลดพร้อมกัน">
          {#each CONCURRENCY_OPTIONS as count (count)}
            <button
              type="button"
              class="mono-num"
              aria-pressed={maxConcurrent === count}
              onclick={() => (maxConcurrent = count)}
            >
              {count}
            </button>
          {/each}
        </div>
        <span class="field-hint">แนะนำ 2 งานพร้อมกัน เพื่อไม่ให้ถูกจำกัดความถี่ (Rate Limit)</span>
      </div>

      <!-- Default Preset -->
      <div class="field-group">
        <label class="field-label" for="ufd-set-preset">รูปแบบเริ่มต้น (Default Preset)</label>
        <select
          id="ufd-set-preset"
          class="input-field"
          bind:value={defaultPreset}
        >
          {#each PRESET_OPTIONS as preset (preset.id)}
            <option value={preset.id}>{preset.label} — {preset.detail}</option>
          {/each}
        </select>
      </div>

      <!-- Theme Mode -->
      <div class="field-group">
        <span class="field-label">ธีมหน้าจอ</span>
        <div class="seg-toggle" role="group" aria-label="ธีมหน้าจอ">
          {#each THEME_OPTIONS as opt (opt.value)}
            <button
              type="button"
              aria-pressed={theme === opt.value}
              onclick={() => (theme = opt.value)}
            >
              {opt.label}
            </button>
          {/each}
        </div>
      </div>

      <!-- Close Behavior & Notification -->
      <div class="field-group">
        <span class="field-label">เมื่อปิดหน้าต่างขณะกำลังดาวน์โหลด</span>
        <div class="seg-toggle" role="group" aria-label="พฤติกรรมเมื่อปิดหน้าต่าง">
          {#each CLOSE_BEHAVIOR_OPTIONS as opt (opt.value)}
            <button
              type="button"
              aria-pressed={closeBehavior === opt.value}
              onclick={() => (closeBehavior = opt.value)}
            >
              {opt.label}
            </button>
          {/each}
        </div>
        <label class="checkbox-row">
          <input type="checkbox" bind:checked={notifyOnComplete} />
          <span>แจ้งเตือนบนเดสก์ท็อปเมื่อดาวน์โหลดเสร็จ</span>
        </label>
      </div>

      <!-- Media Processing Defaults & Rate Limit -->
      <div class="field-section">
        <h3 class="section-label">การประมวลผลไฟล์และเครือข่าย</h3>
        <label class="checkbox-row">
          <input type="checkbox" bind:checked={embedMetadata} />
          <span>ฝังปก + Metadata + Chapters อัตโนมัติ</span>
        </label>
        <label class="checkbox-row">
          <input type="checkbox" bind:checked={sponsorblockRemove} />
          <span>ข้ามช่วงโฆษณาด้วย SponsorBlock</span>
        </label>
        <div class="field-group">
          <label class="field-label" for="ufd-set-rate-limit">
            จำกัดความเร็วดาวน์โหลด (-r)
          </label>
          <input
            id="ufd-set-rate-limit"
            type="text"
            class="input-field mono-num"
            bind:value={rateLimit}
            placeholder="เช่น 5M, 10M, 500K (เว้นว่างเพื่อไม่จำกัด)"
            spellcheck="false"
          />
        </div>
      </div>

      <!-- Cookies Section -->
      <div class="field-section" bind:this={cookiesSectionEl}>
        <h3 class="section-label">การยืนยันตัวตน (Cookies)</h3>

        <div class="field-group">
          <label class="field-label" for="ufd-set-cookies-browser">
            ดึง Cookies จากเบราว์เซอร์
          </label>
          <select
            bind:this={cookiesSelectEl}
            id="ufd-set-cookies-browser"
            class="input-field"
            bind:value={cookiesBrowser}
            onchange={() => {
              cookieTestResult = null;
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
            <div class="inline-warn" role="note">
              <span class="status-dot" data-state="warn" aria-hidden="true"></span>
              <span>
                บน Windows เบราว์เซอร์ Chrome, Edge และ Brave จะล็อกไฟล์ Cookies ขณะเปิดอยู่
                และรุ่นใหม่อาจติด App-Bound Encryption — แนะนำให้ใช้ไฟล์ cookies.txt
                (Export ด้วยส่วนขยาย Get cookies.txt LOCALLY) หรือใช้ Firefox แทน
              </span>
            </div>
          {/if}
        </div>

        <div class="field-group">
          <span class="field-label">หรือใช้ไฟล์ cookies.txt</span>
          <div class="picker-row">
            <input
              type="text"
              class="input-field mono-num"
              value={cookiesFile ?? ""}
              placeholder="ยังไม่เลือกไฟล์"
              readonly
              aria-label="เส้นทางไฟล์ cookies.txt"
            />
            <button
              type="button"
              class="btn"
              disabled={pickingCookies}
              onclick={pickCookiesFile}
            >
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
          <span class="field-hint">
            การเลือกไฟล์ cookies.txt จะยกเลิกการใช้ Cookies จากเบราว์เซอร์โดยอัตโนมัติ
          </span>
        </div>

        <div class="field-group">
          <button
            type="button"
            class="btn"
            disabled={testingCookies || (cookiesBrowser === "" && !cookiesFile)}
            data-state={testingCookies ? "loading" : undefined}
            onclick={handleTestCookies}
          >
            {testingCookies ? "กำลังทดสอบ..." : "ทดสอบ Cookies"}
          </button>
          {#if cookieTestResult}
            <div
              class={cookieTestResult.ok ? "inline-ok" : "inline-error"}
              role={cookieTestResult.ok ? "status" : "alert"}
            >
              <span
                class="status-dot"
                data-state={cookieTestResult.ok ? "ok" : "error"}
                aria-hidden="true"
              ></span>
              <div class="cookie-test-body">
                <span>{cookieTestResult.message}</span>
                {#if !cookieTestResult.ok && cookieTestResult.kind === "cookie_access_error"}
                  <span class="field-hint">{cookieAccessHint(cookieTestResult.detail)}</span>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      </div>

      <!-- Filename Template -->
      <div class="field-group">
        <label class="field-label" for="ufd-set-template">
          รูปแบบชื่อไฟล์ (Filename Template)
        </label>
        <input
          id="ufd-set-template"
          type="text"
          class="input-field mono-num"
          bind:value={filenameTemplate}
          placeholder={DEFAULT_TEMPLATE}
          spellcheck="false"
        />
      </div>

      <!-- Custom yt-dlp Args -->
      <div class="field-group">
        <label class="field-label" for="ufd-set-args">
          Custom yt-dlp args (รองรับหลายตัวเลือกต่อบรรทัดและ quote)
        </label>
        <textarea
          id="ufd-set-args"
          class="input-field mono-num"
          rows="3"
          bind:value={customArgsText}
          placeholder={`--proxy "http://127.0.0.1:8080"\n--no-mtime`}
          spellcheck="false"
        ></textarea>
      </div>
    </div>

    <footer class="drawer-footer">
      <button type="button" class="btn btn-ghost" onclick={onClose}>
        ยกเลิก
      </button>
      <button
        type="submit"
        class="btn btn-primary"
        disabled={saving || !appState.config}
        data-state={saving ? "loading" : undefined}
      >
        {saving ? "กำลังบันทึก..." : "บันทึกการตั้งค่า"}
      </button>
    </footer>
  </form>
</div>

<style>
  .drawer-backdrop {
    border: none;
    padding: 0;
    cursor: default;
  }

  .settings-drawer {
    transform: translateX(100%);
    pointer-events: none;
  }

  .settings-drawer[data-open="true"] {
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

  .settings-form {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .drawer-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .inline-error,
  .inline-ok {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border-left: 2px solid var(--color-err);
    background: var(--color-paper-2);
    color: var(--color-ink);
    font-size: 12px;
  }

  .inline-ok {
    border-left-color: var(--color-ok);
  }

  .inline-error .status-dot,
  .inline-ok .status-dot {
    margin-top: 4px;
    flex-shrink: 0;
  }

  .cookie-test-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .checkbox-row {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 12px;
    color: var(--color-ink);
    cursor: pointer;
    margin-top: var(--space-1);
  }

  .checkbox-row input[type="checkbox"] {
    accent-color: var(--color-accent);
  }

  .inline-warn {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border-left: 2px solid var(--color-warn);
    background: var(--color-paper-2);
    color: var(--color-ink);
    font-size: 11px;
    line-height: 1.45;
  }

  .inline-warn .status-dot {
    margin-top: 4px;
    flex-shrink: 0;
  }

  .field-section {
    padding: var(--space-3) 0;
    border-top: 1px solid var(--color-rule);
    border-bottom: 1px solid var(--color-rule);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .section-label {
    font-size: 13px;
    font-weight: var(--weight-semibold);
    color: var(--color-ink);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    align-items: flex-start;
  }

  .field-group > .input-field,
  .field-group > .picker-row {
    width: 100%;
  }

  .field-label {
    font-size: 12px;
    font-weight: var(--weight-medium);
    color: var(--color-ink);
  }

  .field-hint {
    font-size: 11px;
    color: var(--color-muted);
  }

  .picker-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .picker-row .input-field {
    flex: 1;
    min-width: 0;
  }

  .drawer-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--color-rule);
    background: var(--color-paper-2);
    flex-shrink: 0;
  }
</style>