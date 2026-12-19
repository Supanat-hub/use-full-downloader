# `use-full-downloader` v3 (Tauri v2 Rewrite) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rewrite `use-full-downloader` as a fast, low-memory Tauri v2 desktop app at the repository root (replacing legacy Python v2, archived at git tag `v2-python-archive`) with decoupled, atomically updatable sidecar tools (`yt-dlp`, `ffmpeg`/`ffprobe`, `deno`/`node`), signed app self-updates (`tauri-plugin-updater`), in-memory concurrent queue with System Tray background mode, and a Hallmark Utilitarian anti-AI-slop UI.

**Architecture:** All heavy work (tool resolution/updating, SHA-256 verification, `yt-dlp` subprocess management, defensive JSON adaptation, Windows Job Object cleanup, LRU thumbnail cache, and `tokio` download queue) lives in a modular Rust core under `src-tauri/src/`. The frontend is a lean Svelte 5 + TypeScript + Pure CSS workbench speaking to Rust solely through typed Tauri IPC commands and throttled events (~12 Hz). Legacy Python v2 files are removed in Task 0 after archiving at `v2-python-archive`.

**Tech Stack:** Tauri v2 (`tray-icon`, `tauri-plugin-updater`, `tauri-plugin-dialog`, `tauri-plugin-process`, `tauri-plugin-opener`), Rust (`tokio`, `reqwest`, `serde`, `serde_json`, `toml`, `sha2`, `hex`, `zip`, `directories`, `windows-sys`, `tempfile`), Svelte 5 (runes) + Vite + TypeScript + Pure CSS (OKLCH), local `.woff2` fonts (`Space Grotesk`, `IBM Plex Sans Thai`, `JetBrains Mono`).

**Spec:** `docs/superpowers/specs/2026-12-19-tauri-v2-rewrite-design.md`

## Global Constraints

- Primary OS: Windows 10/11 x64 (Edge WebView2); write Rust paths portably via `directories` and `std::path`.
- Project root for v3: repository root (`package.json`, `src/`, `src-tauri/`, `.github/workflows/release.yml`). Legacy Python v2 is archived at git tag `v2-python-archive` and removed in Task 0 per user override.
- Decoupled sidecars: store managed binaries in `%LOCALAPPDATA%\use-full-downloader\bin\` with `tools-manifest.json`; never bundle `ffmpeg.exe` (157 MB) or freeze `yt-dlp` into the core installer.
- Config path: `%APPDATA%\use-full-downloader\config.toml`, written atomically (write `.tmp`, then rename).
- Thumbnail cache path: `%LOCALAPPDATA%\use-full-downloader\cache\thumbs\`, bounded LRU disk cache at `50 MB`.
- App self-update: `tauri-plugin-updater` with signed GitHub Releases (`latest.json` + minisign public key in `tauri.conf.json`; private signing key in CI secrets only).
- Queue & history scope: in-memory per session only (no SQLite/disk history DB).
- Window-close lifecycle: if `has_active_jobs()` is true, hide main window to System Tray and continue downloading; if idle, exit cleanly; Tray menu "ออกจากโปรแกรม" cancels active jobs, drops Windows Job Objects, and exits.
- Fonts: bundle `.woff2` locally via `@fontsource/space-grotesk`, `@fontsource/ibm-plex-sans-thai`, and `@fontsource/jetbrains-mono` (no runtime CDN); 2+1 rule (`Space Grotesk`, `IBM Plex Sans Thai`, `JetBrains Mono` strictly for wordmark + `tabular-nums` telemetry).
- Hallmark Utilitarian palette: Warm Stone anchor (`hue 75–85`) + single Signal Vermilion accent (`hue 42`, ≤ 3% viewport); zero Tailwind Slate/Blue-600, zero pure `#000`/`#fff` backgrounds, zero gradients/glassmorphism, zero nested rounded cards, zero italic headings; dark mode body weight `350`; radii `4px–6px`.
- Localization: Thai-first UI, while Rust emits structured `ErrorKind` enums (not hardcoded Thai strings).
- Minimum window size: `880 × 600` with `overflow-x: clip` and `prefers-reduced-motion` support.

## Review Focus

1. **Windows file-lock during `yt-dlp.exe` atomic update:** Swapping while `yt-dlp.exe` is locked by an active download or AV scanner must fail cleanly without deleting/corrupting the existing binary or `tools-manifest.json`. *(Pinned in Task 3)*
2. **`yt-dlp` JSON schema drift:** `duration` as float, `filesize` as `null`, `"NA"` numeric strings, unknown extra fields, and empty `formats` must never panic or fail deserialization. *(Pinned in Task 4)*
3. **Hostile URLs & Thai Unicode filenames:** Leading-dash URLs (`-abc`), shell metacharacters (`&`, `%`, `|`), and Thai Unicode output paths must be passed directly as argv after `--` (never via `cmd.exe /C`) and parsed safely from `UFD_FILE|`. *(Pinned in Task 4)*
4. **Older `yt-dlp` rejecting `--js-runtimes`:** If `yt-dlp` exits with an unrecognized-option error for `--js-runtimes`, the classifier flags it so the runner can retry without `--js-runtimes` and prompt the user to update `yt-dlp`. *(Pinned in Task 4)*
5. **Close-to-tray vs idle exit vs explicit Tray Quit:** `should_hide_on_close(has_active)` must return `true` only when active jobs exist, and explicit Quit must cancel jobs and drop `ProcessGuard` (Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) so zero child `yt-dlp.exe`/`ffmpeg.exe` processes survive. *(Pinned in Task 5 & Task 6)*

---

## File Structure Map

```text
.github/workflows/release.yml            # Signed NSIS release + latest.json template
package.json
vite.config.ts
tsconfig.json
svelte.config.js
index.html
src/
├── main.ts
├── App.svelte
├── styles/
│   ├── tokens.css                       # Hallmark OKLCH tokens + stamp
│   ├── base.css                         # Reset, typography, dark weight 350, overflow-x: clip
│   └── controls.css                     # 8-state utilitarian controls, hairline rows, 3px rail
├── lib/
│   ├── types.ts                         # TS mirrors of Rust IPC DTOs/enums
│   ├── ipc.ts                           # Typed invoke/listen wrappers
│   ├── format.ts                        # Pure formatters (bytes, speed, duration, Thai error messages)
│   ├── format.test.ts                   # Vitest unit tests for formatters & store helpers
│   └── stores.svelte.ts                 # Svelte 5 runes stores (config, tools, intake, queue, appUpdate)
└── components/
    ├── SetupChecklist.svelte            # First-run sidecar bootstrapper view
    ├── CommandStrip.svelte              # Zone 1: URL bar + Paste/Clear + Simple|Advanced toggle
    ├── IntakeInspector.svelte           # Zone 2 left: preview + presets + mixed-URL pill + Advanced host
    ├── StreamMatrix.svelte              # Advanced sortable stream matrix
    ├── PlaylistPicker.svelte            # Advanced playlist search/checklist
    ├── TransferQueue.svelte             # Zone 2 right: hairline queue rows + recovery banners
    ├── StatusBar.svelte                 # Zone 3: 28px live tool/app telemetry + quick controls
    ├── ToolManagerDrawer.svelte         # Slide-over: App self-update + sidecars + Stable/Nightly + Rollback
    └── SettingsDrawer.svelte            # Slide-over: output dir, concurrency, cookies, template, theme
src-tauri/
├── Cargo.toml
├── build.rs
├── tauri.conf.json
├── icons/                               # Valid RGBA PNG/ICO icons for app & tray
├── capabilities/default.json
├── tests/fixtures/                      # Golden yt-dlp JSON fixtures
└── src/
    ├── main.rs
    ├── lib.rs
    ├── commands.rs
    ├── config.rs
    ├── tray.rs
    ├── app_updater.rs
    ├── thumbnail.rs
    ├── tools/{mod,manifest,resolver,updater}.rs
    ├── ytdlp/{mod,protocol,dto,adapter,errors}.rs
    └── queue/{mod,job,win_job,scheduler}.rs
```

---

### Task 0: Remove Legacy Python v2 & Scaffold Tauri v2 + Svelte 5 at Repo Root

**Files:**
- Delete (after verifying `v2-python-archive` git tag): `main.py`, `build.py`, `build.spec`, `requirements.txt`, `core/`, `ui/`, `tests/`, `installer/`, `assets/` (and untracked `vendor/`, `dist/`, `build/`, `.pytest_cache/`)
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `svelte.config.js`, `index.html`, `src/main.ts`, `src/App.svelte`, `src/vite-env.d.ts`
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/icons/{32x32.png,128x128.png,128x128@2x.png,icon.png,icon.ico}`, `src-tauri/capabilities/default.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`
- Modify: `.gitignore` (replace Python rules with Node/Rust/Tauri rules: `node_modules/`, `dist/`, `src-tauri/target/`, `*.tmp`, keep `.superpowers/` and OS rules)

**Interfaces:**
- Produces: Buildable Tauri v2 + Svelte 5 skeleton at repo root with dependencies in `Cargo.toml` (`tauri` with `tray-icon`, `image-png`, `tauri-plugin-updater`, `tauri-plugin-dialog`, `tauri-plugin-process`, `tauri-plugin-opener`, `tokio` full, `reqwest` json/stream/rustls-tls, `serde`, `serde_json`, `toml`, `sha2`, `hex`, `zip`, `directories`, `thiserror`, `chrono`, `uuid` v4, `base64`, `windows-sys` under `[target.'cfg(windows)'.dependencies]`; dev-deps: `tempfile`) and `package.json` (`svelte`, `@sveltejs/vite-plugin-svelte`, `vite`, `typescript`, `svelte-check`, `vitest`, `@tauri-apps/api`, `@tauri-apps/cli`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-opener`, `@tauri-apps/plugin-process`, `@tauri-apps/plugin-updater`, `@fontsource/space-grotesk`, `@fontsource/ibm-plex-sans-thai`, `@fontsource/jetbrains-mono`).

- [ ] **Step 1: Verify `v2-python-archive` tag and generate valid `src-tauri/icons/*`**
  Verify `git rev-parse --verify v2-python-archive` succeeds. Generate crisp minimal utilitarian RGBA icon assets (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, and multi-size `icon.ico` with Warm Stone dark square + Signal Vermilion download arrow) into `src-tauri/icons/` via a tiny throwaway Node script (delete the throwaway script right after).
- [ ] **Step 2: Remove legacy Python v2 files and untracked artifacts**
  Remove tracked legacy files (`git rm -r main.py build.py build.spec requirements.txt core ui tests installer assets`) and remove untracked build/vendor dirs (`vendor`, `dist`, `build`, `.pytest_cache`). Keep `.gitattributes`, `.gitignore`, `README.md`, `docs/`.
- [ ] **Step 3: Scaffold frontend & `src-tauri/` skeleton**
  Create Vite + Svelte 5 + TypeScript config files (`package.json` with scripts `dev`, `build`, `check`, `test`, `tauri`), `Cargo.toml`, `tauri.conf.json` (`identifier: "com.usefull.downloader"`, `minWidth: 880`, `minHeight: 600`, `width: 1120`, `height: 740`, `productName: "use-full-downloader"`, `version: "3.0.0"`, `bundle.targets: ["nsis"]`, `bundle.createUpdaterArtifacts: false` for unsigned local builds, `plugins.updater.endpoints: ["https://github.com/Supanat-hub/use-full-downloader/releases/latest/download/latest.json"]`), and `capabilities/default.json` granting required window/dialog/opener/process/updater permissions. Note: omit invalid placeholder `pubkey` or keep CI override via `tauri.ci.conf.json` so local `tauri build` works cleanly. Update `.gitignore`.
- [ ] **Step 4: Install npm dependencies**
  Run: `npm install`
  Expected: exits 0, creates `package-lock.json`.
- [ ] **Step 5: Verify Rust & frontend baseline checks**
  Run: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"; npm run check; cargo check --manifest-path src-tauri/Cargo.toml`
  Expected: both exit 0 with no errors.
- [ ] **Step 6: Commit**
  Commit all changes cleanly: `git add -A; git commit -m "chore: replace Python v2 with Tauri v2 + Svelte 5 scaffold"`

---

### Task 1: Persistent Config (`config.rs`)

**Files:**
- Create: `src-tauri/src/config.rs`
- Modify: `src-tauri/src/lib.rs` (declare `pub mod config;`)

**Interfaces:**
- Produces:
  - Enums (all `Serialize, Deserialize, Clone, Debug, PartialEq, Eq`):
    - `UiMode { Simple, Advanced }` (default `Simple`)
    - `ThemeMode { Auto, Light, Dark }` (default `Auto`)
    - `DefaultPreset { BestMp4, BestMkv, P1080, P720, AudioM4a, AudioMp3 }` (default `BestMp4`)
    - `YtDlpChannel { Stable, Nightly }` (default `Stable`)
    - `CookiesBrowser { Chrome, Edge, Firefox, Brave }`
  - Struct `CustomToolPaths { ytdlp: Option<PathBuf>, ffmpeg: Option<PathBuf>, deno: Option<PathBuf>, node: Option<PathBuf> }`
  - Struct `AppConfig`: `output_dir: PathBuf`, `ui_mode: UiMode`, `theme: ThemeMode`, `max_concurrent: u8` (clamped `1..=4`, default `2`), `default_preset: DefaultPreset`, `ytdlp_channel: YtDlpChannel`, `cookies_browser: Option<CookiesBrowser>`, `cookies_file: Option<PathBuf>`, `custom_paths: CustomToolPaths`, `filename_template: String` (default `"%(title)s [%(id)s].%(ext)s"`), `custom_ytdlp_args: Vec<String>`
  - `pub fn default_config_path() -> PathBuf` (`%APPDATA%\use-full-downloader\config.toml` via `directories::ProjectDirs`)
  - `pub fn load_config(path: &Path) -> AppConfig`
  - `pub fn save_config_atomic(path: &Path, cfg: &AppConfig) -> Result<(), ConfigError>`

- [ ] **Step 1: Write failing unit tests in `config.rs`**
  - `roundtrip_toml_preserves_all_fields`: saves populated `AppConfig` to `TempDir`, reloads, asserts equality.
  - `missing_file_returns_defaults`: asserts `ui_mode == Simple`, `theme == Auto`, `max_concurrent == 2`, `ytdlp_channel == Stable`, `filename_template == "%(title)s [%(id)s].%(ext)s"`.
  - `corrupt_toml_falls_back_to_defaults`: writes invalid TOML, asserts `load_config` returns defaults without panicking.
  - `max_concurrent_clamped_to_1_4`: loads `max_concurrent = 0` → `1` and `max_concurrent = 99` → `4`.
  - `atomic_save_leaves_no_tmp_file`: asserts target exists and no `.tmp` sibling remains after `save_config_atomic`.
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml config::tests`
  Expected: FAIL (module/types not implemented).
- [ ] **Step 3: Implement `config.rs` with atomic write (`.tmp` + flush + rename)**
  Create parent dirs if needed, clamp `max_concurrent` on load and save, default `output_dir` via `directories::UserDirs::download_dir()`.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml config::tests`
  Expected: PASS (5/5).
- [ ] **Step 5: Commit**
  `git add src-tauri/src/config.rs src-tauri/src/lib.rs; git commit -m "feat: add persistent atomic TOML config"`

---

### Task 2: Sidecar Tool Manifest & Resolver

**Files:**
- Create: `src-tauri/src/tools/mod.rs`
- Create: `src-tauri/src/tools/manifest.rs`
- Create: `src-tauri/src/tools/resolver.rs`
- Modify: `src-tauri/src/lib.rs` (declare `pub mod tools;`)

**Interfaces:**
- Consumes: `config::CustomToolPaths`
- Produces:
  - `ToolId { YtDlp, Ffmpeg, Ffprobe, Deno }`
  - `ToolSource { Custom, Managed, SystemPath }`
  - `JsRuntimeKind { Deno, Node }`
  - `ToolRecord { version: String, channel: Option<String>, sha256: Option<String>, source_url: String, etag: Option<String>, last_checked_at: Option<String>, installed_at: Option<String> }`
  - `ToolsManifest { schema_version: u32, tools: BTreeMap<String, ToolRecord> }`
  - `ResolvedTool { id: ToolId, path: PathBuf, source: ToolSource, has_rollback: bool }`
  - `ResolvedJsRuntime { kind: JsRuntimeKind, path: PathBuf, source: ToolSource }`
  - `pub fn managed_bin_dir() -> PathBuf` (`%LOCALAPPDATA%\use-full-downloader\bin`)
  - `pub fn load_manifest(bin_dir: &Path) -> ToolsManifest`
  - `pub fn save_manifest_atomic(bin_dir: &Path, manifest: &ToolsManifest) -> Result<(), ToolError>`
  - `pub fn resolve_tool(id: ToolId, custom: &CustomToolPaths, bin_dir: &Path, path_lookup: impl Fn(&str) -> Option<PathBuf>) -> Option<ResolvedTool>`
  - `pub fn resolve_js_runtime(custom: &CustomToolPaths, bin_dir: &Path, path_lookup: impl Fn(&str) -> Option<PathBuf>) -> Option<ResolvedJsRuntime>`

- [ ] **Step 1: Write failing unit tests in `manifest.rs` and `resolver.rs`**
  - `manifest_roundtrip_and_corrupt_fallback`: verifies atomic save/load and `schema_version == 1`.
  - `ytdlp_prefers_custom_then_managed_then_system_path`: creates fake files in `TempDir`, asserts precedence and `has_rollback` when `yt-dlp.prev.exe` exists.
  - `js_runtime_prefers_custom_deno_then_managed_deno_then_path_deno_then_path_node`: verifies `Node` fallback only triggers when no `deno` is present.
  - `missing_custom_path_falls_through_to_managed`: nonexistent custom path does not block managed resolution.
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml tools::`
  Expected: FAIL.
- [ ] **Step 3: Implement `tools/{mod,manifest,resolver}.rs`**
  Provide a default `system_path_lookup(name: &str) -> Option<PathBuf>` searching `PATH` with `.exe` on Windows; inject `path_lookup` for deterministic unit tests.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml tools::`
  Expected: PASS (4/4).
- [ ] **Step 5: Commit**
  `git add src-tauri/src/tools src-tauri/src/lib.rs; git commit -m "feat: add sidecar manifest and tool resolver"`

---

### Task 3: Atomic Sidecar Updater, SHA-256 Verification & Rollback

**Files:**
- Create: `src-tauri/src/tools/updater.rs`
- Modify: `src-tauri/src/tools/mod.rs` (export `updater`)

**Interfaces:**
- Consumes: `tools::manifest::{ToolRecord, ToolsManifest, save_manifest_atomic}`, `tools::resolver::ToolId`, `config::YtDlpChannel`
- Produces:
  - `UpdateCandidate { tool_id: ToolId, version: String, channel: Option<String>, asset_name: String, asset_url: String, checksum_url: Option<String>, api_digest_sha256: Option<String>, etag: Option<String> }`
  - `CheckResult { NotModified, UpToDate { version: String }, UpdateAvailable(UpdateCandidate) }`
  - `UpdateProgress { tool_id: ToolId, stage: String, downloaded: u64, total: Option<u64> }`
  - `pub fn release_endpoint(tool_id: ToolId, channel: YtDlpChannel) -> &'static str`
  - `pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String>`
  - `pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), ToolError>`
  - `pub async fn check_github_release(client: &reqwest::Client, endpoint: &str, tool_id: ToolId, channel: YtDlpChannel, current_version: Option<&str>, prev_etag: Option<&str>) -> Result<CheckResult, ToolError>`
  - `pub fn atomic_swap_binary(bin_dir: &Path, exe_name: &str, staging_file: &Path, smoke_check: impl Fn(&Path) -> Result<String, ToolError>) -> Result<String, ToolError>`
  - `pub fn rollback_binary(bin_dir: &Path, exe_name: &str) -> Result<PathBuf, ToolError>`
  - `pub fn extract_ffmpeg_pair(zip_path: &Path, staging_dir: &Path) -> Result<(PathBuf, PathBuf), ToolError>`
  - `pub fn should_check_now(last_checked_at: Option<&str>, now_rfc3339: &str) -> bool` (24-hour throttle)

- [ ] **Step 1: Write failing unit tests in `updater.rs`**
  - `parse_sha256sums_matches_exact_asset_name`: parses multi-line `SHA2-256SUMS` including leading `*` binary marker.
  - `verify_sha256_accepts_valid_and_rejects_mismatch`: verifies lowercase/uppercase hex matching and `ToolError::ChecksumMismatch` on tampered byte.
  - `atomic_swap_moves_current_to_prev_and_installs_new`: asserts old content is in `yt-dlp.prev.exe`, new content in `yt-dlp.exe`, staging file removed.
  - `atomic_swap_aborts_on_failed_smoke_test_without_touching_current`: asserts original `yt-dlp.exe` remains intact.
  - `atomic_swap_locked_target_leaves_current_intact` *(Review Focus #1)*: simulates rename failure (e.g. target is read-only / locked dir or un-renamable mock) and verifies original binary is preserved and no half-written file exists.
  - `rollback_restores_prev_binary`: asserts `yt-dlp.prev.exe` restores over `yt-dlp.exe`.
  - `extract_ffmpeg_pair_extracts_both_ffmpeg_and_ffprobe`: creates synthetic zip in `TempDir` with nested `ffmpeg-x/bin/ffmpeg.exe` and `ffmpeg-x/bin/ffprobe.exe`, asserts both extracted.
  - `should_check_now_respects_24h_throttle`: tests 2h ago (`false`), 25h ago (`true`), `None` (`true`).
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml tools::updater::tests`
  Expected: FAIL.
- [ ] **Step 3: Implement `tools/updater.rs`**
  Send `If-None-Match` when `prev_etag` is present; return `CheckResult::NotModified` on HTTP 304. For `yt-dlp` use `yt-dlp/yt-dlp` (`stable`) and `yt-dlp/yt-dlp-nightly-builds` (`nightly`). For `ffmpeg`/`ffprobe` use `BtbN/FFmpeg-Builds` `win64-gpl` zip; verify GitHub asset `digest` (`sha256:...`) when present, else size + `-version` smoke test and record `sha256: None` honestly. Always stage in `bin/.staging/` and delete staging files on mismatch or error.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml tools::updater::tests`
  Expected: PASS (8/8).
- [ ] **Step 5: Commit**
  `git add src-tauri/src/tools; git commit -m "feat: add atomic sidecar updater with SHA-256 and rollback"`

---

### Task 4: Contract-Resilient `yt-dlp` Protocol, Defensive DTOs, Adapter & Error Classifier

**Files:**
- Create: `src-tauri/src/ytdlp/mod.rs`
- Create: `src-tauri/src/ytdlp/protocol.rs`
- Create: `src-tauri/src/ytdlp/dto.rs`
- Create: `src-tauri/src/ytdlp/adapter.rs`
- Create: `src-tauri/src/ytdlp/errors.rs`
- Create: `src-tauri/tests/fixtures/single_video.json`
- Create: `src-tauri/tests/fixtures/flat_playlist.json`
- Create: `src-tauri/tests/fixtures/drifted_schema.json`
- Modify: `src-tauri/src/lib.rs` (declare `pub mod ytdlp;`)

**Interfaces:**
- Consumes: `config::{DefaultPreset, CookiesBrowser}`, `tools::resolver::{JsRuntimeKind, ResolvedJsRuntime}`
- Produces:
  - Domain structs (`Serialize, Deserialize, Clone, Debug`):
    - `FormatOption { format_id, ext, label, height: Option<u32>, fps: Option<f64>, filesize: Option<u64>, vcodec: Option<String>, acodec: Option<String>, tbr: Option<f64>, abr: Option<f64>, is_audio_only: bool, is_video_only: bool }`
    - `PlaylistEntry { id: String, title: String, url: String, uploader: Option<String>, duration: Option<u64>, thumbnail_url: Option<String> }`
    - `MediaInfo { id: String, title: String, uploader: String, duration: Option<u64>, thumbnail_url: Option<String>, extractor: String, webpage_url: String, is_playlist: bool, playlist_count: Option<u32>, has_mixed_playlist: bool, formats: Vec<FormatOption>, entries: Vec<PlaylistEntry> }`
  - `DownloadRequest { url: String, preset: Option<DefaultPreset>, format_expr: Option<String>, container_override: Option<String>, output_dir: PathBuf, filename_template: String, is_playlist_item: bool, playlist_title: Option<String>, write_subs: bool, sub_langs: Option<String>, cookies_browser: Option<CookiesBrowser>, cookies_file: Option<PathBuf>, custom_args: Vec<String>, ffmpeg_dir: Option<PathBuf>, js_runtime: Option<ResolvedJsRuntime>, disable_js_runtime_flag: bool }`
  - `TelemetryEvent { Progress { status: String, downloaded: u64, total: Option<u64>, speed: Option<f64>, eta: Option<u64> }, PostProcess { status: String, name: String }, OutputFile(PathBuf) }`
  - `ErrorKind { ExtractorBroken, AuthRequired, CookieAccessError, RateLimited, NetworkError, DiskFull, UnsupportedJsRuntimeFlag, Cancelled, Unknown }`
  - `pub fn build_fetch_args(url: &str, include_playlist: bool, ffmpeg_dir: Option<&Path>, js_runtime: Option<&ResolvedJsRuntime>, disable_js_runtime_flag: bool, cookies_browser: Option<CookiesBrowser>, cookies_file: Option<&Path>) -> Vec<String>`
  - `pub fn build_download_args(req: &DownloadRequest) -> Vec<String>`
  - `pub fn split_custom_args(raw: &str) -> Result<Vec<String>, String>` (safe quote-aware tokenizer; rejects shell injection via direct argv execution)
  - `pub fn is_mixed_playlist_url(url: &str) -> bool` (detects URLs containing both video id and `list=`)
  - `pub fn parse_telemetry_line(line: &str) -> Option<TelemetryEvent>`
  - `pub fn adapt_media_info(raw_json: &str, requested_url: &str) -> Result<MediaInfo, serde_json::Error>`
  - `pub fn classify_stderr(stderr: &str) -> ErrorKind`

- [ ] **Step 1: Create golden JSON fixtures and write failing unit tests**
  - `single_video.json`: YouTube-like response with muxed, video-only, audio-only formats.
  - `flat_playlist.json`: `_type: "playlist"` with flat entries.
  - `drifted_schema.json` *(Review Focus #2)*: `duration: 123.45`, `filesize: null`, `tbr: "NA"`, extra unknown fields (`"experimental_future_field": { "a": 1 }`), empty `formats: []`.
  - Tests in `protocol.rs`:
    - `fetch_args_put_double_dash_before_leading_dash_url` *(Review Focus #3)*: URL `"-abc&x=1|y"` appears strictly after `"--"`.
    - `fetch_args_default_no_playlist_for_mixed_url`: verifies `--no-playlist` when `include_playlist == false`, omitted when `true`.
    - `download_args_best_mp4_uses_h264_sort`: verifies `-S vcodec:h264,ext:mp4:m4a` and `--merge-output-format mp4`.
    - `download_args_playlist_uses_subfolder_template`: verifies `%(playlist_title)s/` prefix.
    - `download_args_omits_js_runtimes_when_disabled`.
    - `parse_telemetry_handles_na_floats_and_thai_filepath` *(Review Focus #3)*: tests `UFD_PROG|downloading|1024|NA|4096.0|512.5|6`, `UFD_PP|started|Merger`, and `UFD_FILE|C:\Users\ทดสอบ\วิดีโอ & เสียง.mp4`.
    - `split_custom_args_handles_quotes_and_preserves_metachars`: tests `--proxy "http://127.0.0.1:8080" --add-header "X-A: 1&2"`.
  - Tests in `adapter.rs`:
    - `adapts_single_video_sorts_and_deduplicates_formats`.
    - `adapts_flat_playlist_entries`.
    - `adapts_drifted_schema_without_error` *(Review Focus #2)*.
  - Tests in `errors.rs`:
    - Tests all 8 spec `ErrorKind` variants (`ExtractorBroken`, `AuthRequired`, `CookieAccessError`, `RateLimited`, `NetworkError`, `DiskFull`, `Cancelled`, `Unknown`) plus `UnsupportedJsRuntimeFlag` *(Review Focus #4)* matching `"no such option: --js-runtimes"`.
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml ytdlp::`
  Expected: FAIL.
- [ ] **Step 3: Implement `ytdlp/{mod,protocol,dto,adapter,errors}.rs`**
  Use `#[serde(default)]` (never `deny_unknown_fields`) and custom tolerant numeric deserializers (`opt_f64_tolerant`, `opt_u64_tolerant`, `opt_u32_tolerant`). Map `BestMp4`, `P1080`, `P720` with `-S vcodec:h264,ext:mp4:m4a --merge-output-format mp4`, `BestMkv` with `-f bv*+ba/b --merge-output-format mkv`, `AudioM4a`/`AudioMp3` with `-x --audio-format ...`. Never spawn a shell.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml ytdlp::`
  Expected: PASS.
- [ ] **Step 5: Commit**
  `git add src-tauri/src/ytdlp src-tauri/tests src-tauri/src/lib.rs; git commit -m "feat: add contract-resilient yt-dlp protocol, DTO adapter, and error classifier"`

---

### Task 5: In-Memory Async Queue Scheduler, Windows Job Object & Thumbnail Cache

**Files:**
- Create: `src-tauri/src/queue/mod.rs`
- Create: `src-tauri/src/queue/job.rs`
- Create: `src-tauri/src/queue/win_job.rs`
- Create: `src-tauri/src/queue/scheduler.rs`
- Create: `src-tauri/src/thumbnail.rs`
- Modify: `src-tauri/src/lib.rs` (declare `pub mod queue; pub mod thumbnail;`)

**Interfaces:**
- Consumes: `ytdlp::{protocol::{DownloadRequest, parse_telemetry_line, build_download_args}, errors::{ErrorKind, classify_stderr}}`
- Produces:
  - `JobStatus { Queued, Fetching, Downloading, PostProcessing, Done, Cancelled, Failed { kind: ErrorKind, message: String, raw_stderr: String } }`
  - `DownloadJob { id: String, url: String, title: String, format_label: String, status: JobStatus, progress: f64, downloaded: u64, total: Option<u64>, speed: Option<f64>, eta: Option<u64>, output_path: Option<PathBuf>, request: DownloadRequest }`
  - `ProcessGuard` (`win_job.rs`): Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; `pub fn assign_process(&self, child: &tokio::process::Child) -> io::Result<()>`; no-op stub on non-Windows so code stays portable.
  - `QueueScheduler`:
    - `pub fn new(max_concurrent: u8, emit_fn: Arc<dyn Fn(DownloadJob) + Send + Sync>) -> Self`
    - `pub fn set_max_concurrent(&self, n: u8)` (clamped `1..=4`)
    - `pub fn has_active_jobs(&self) -> bool`
    - `pub fn list_jobs(&self) -> Vec<DownloadJob>`
    - `pub fn enqueue(&self, title: String, format_label: String, req: DownloadRequest) -> DownloadJob`
    - `pub fn cancel_job(&self, job_id: &str) -> bool`
    - `pub async fn cancel_all_and_wait(&self)`
    - `pub fn clear_finished(&self)`
    - `pub fn should_hide_on_close(has_active: bool) -> bool`
  - `ThumbnailCache`:
    - `pub fn new(cache_dir: PathBuf, max_bytes: u64) -> Self` (`50 * 1024 * 1024`)
    - `pub async fn fetch_or_get(&self, client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String>` (hash URL → disk file, touch mtime, evict oldest entries when total > `max_bytes`)

- [ ] **Step 1: Write failing unit tests**
  - `scheduler_enforces_active_job_state_and_clear_finished`: verifies `has_active_jobs()` transitions `false → true → false`, `clear_finished()` keeps active jobs and drops terminal jobs.
  - `should_hide_on_close_matches_active_state` *(Review Focus #5)*: asserts `true` when active, `false` when idle.
  - `cancel_job_marks_cancelled_and_drops_guard`: verifies cancelled job never transitions back to `Failed` or `Done`.
  - `win_job_guard_terminates_spawned_child_on_drop` *(Review Focus #5, `#[cfg(windows)]`)*: spawns `cmd /C ping -n 20 127.0.0.1`, assigns to `ProcessGuard`, drops guard, verifies child exits promptly (`try_wait` returns `Some`).
  - `thumbnail_cache_evicts_oldest_over_limit`: inserts 3 entries exceeding `max_bytes = 100`, asserts oldest entry evicted while newest stays.
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml queue:: thumbnail::`
  Expected: FAIL.
- [ ] **Step 3: Implement `queue/{mod,job,win_job,scheduler}.rs` and `thumbnail.rs`**
  In `scheduler.rs`, throttle progress emits to ~12 Hz (`80 ms` minimum interval, always emitting immediately on status changes). When `yt-dlp` exits with `ErrorKind::UnsupportedJsRuntimeFlag`, retry once with `disable_js_runtime_flag = true`. Always capture stderr into a bounded ring buffer (last 16 KB) for error classification and raw-log inspection. Use `creation_flags(0x0800_0000)` (`CREATE_NO_WINDOW`) on Windows subprocesses so no black console window flashes.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml queue:: thumbnail::`
  Expected: PASS.
- [ ] **Step 5: Commit**
  `git add src-tauri/src/queue src-tauri/src/thumbnail.rs src-tauri/src/lib.rs; git commit -m "feat: add in-memory async queue, Windows Job Object guard, and LRU thumbnail cache"`

---

### Task 6: Tauri v2 IPC Commands, System Tray Lifecycle & App Self-Updater

**Files:**
- Create: `src-tauri/src/commands.rs`
- Create: `src-tauri/src/tray.rs`
- Create: `src-tauri/src/app_updater.rs`
- Create: `.github/workflows/release.yml`
- Modify: `src-tauri/src/lib.rs` (wire state, plugins, tray, `on_window_event`, `invoke_handler`)

**Interfaces:**
- Consumes: `config`, `tools`, `ytdlp`, `queue`, `thumbnail`
- Produces IPC Commands (`#[tauri::command]`):
  - `get_config() -> AppConfig`
  - `save_config(cfg: AppConfig) -> Result<AppConfig, String>`
  - `scan_tools() -> ToolSnapshot` (resolved status + manifest + `node` fallback + `needs_setup: bool`)
  - `check_tool_updates(force: bool) -> Result<Vec<CheckResult>, String>`
  - `install_or_update_tool(tool_id: ToolId, channel: Option<YtDlpChannel>) -> Result<ToolSnapshot, String>` (emits `tool-update-progress` events; respects active-job gate if `yt-dlp` is running)
  - `rollback_tool(tool_id: ToolId) -> Result<ToolSnapshot, String>`
  - `fetch_media(url: String, include_playlist: bool) -> Result<MediaInfo, FetchErrorPayload>` (structured `{ kind: ErrorKind, detail: String }`)
  - `get_thumbnail(url: String) -> Result<String, String>` (returns base64 `data:` URL from `ThumbnailCache`)
  - `enqueue_download(items: Vec<EnqueueItem>) -> Result<Vec<DownloadJob>, String>`
  - `list_jobs() -> Vec<DownloadJob>`
  - `cancel_job(job_id: String) -> bool`
  - `clear_finished() -> ()`
  - `retry_with_ytdlp_update(job_id: String) -> Result<(), String>`
  - `open_output_file(path: String) -> Result<(), String>`
  - `reveal_in_explorer(path: String) -> Result<(), String>`
  - `check_app_update() -> Result<Option<AppUpdateInfo>, String>`
  - `install_app_update() -> Result<(), String>` (downloads signed update via `tauri-plugin-updater` and restarts)
- Produces Events emitted to frontend:
  - `queue-job-updated` (`DownloadJob`)
  - `tool-update-progress` (`UpdateProgress`)
  - `tool-rollback-notice` (`{ tool_id, reason }`)
  - `app-update-available` (`AppUpdateInfo`)

- [ ] **Step 1: Write unit test for `tray::handle_close_decision` & `app_updater::AppUpdateInfo`**
  Add focused unit tests covering close-to-tray vs clean exit decision *(Review Focus #5)* and update-check gating when `has_active_jobs()` is true.
- [ ] **Step 2: Run tests to verify failure**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml tray:: app_updater::`
  Expected: FAIL.
- [ ] **Step 3: Implement `tray.rs`, `app_updater.rs`, `commands.rs`, wire `lib.rs`, and add `.github/workflows/release.yml`**
  - `tray.rs`: create tray icon with Thai menu (`"แสดงหน้าต่าง"`, `"ออกจากโปรแกรม"`), left-click restores & focuses window, `"ออกจากโปรแกรม"` awaits `scheduler.cancel_all_and_wait()` then calls `app.exit(0)`. Hook `on_window_event(CloseRequested)`: if `QueueScheduler::should_hide_on_close(scheduler.has_active_jobs())`, call `api.prevent_close()` and `window.hide()`.
  - `app_updater.rs`: wrap `tauri_plugin_updater::UpdaterExt` so checking/installing works cleanly; return `Ok(None)` when no update exists or offline.
  - `.github/workflows/release.yml`: tag-triggered (`v3.*`) Windows runner workflow using `tauri-apps/tauri-action` with `TAURI_SIGNING_PRIVATE_KEY` & `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets to produce signed NSIS installer + `latest.json`.
- [ ] **Step 4: Verify compilation & tests**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml`
  Expected: all Rust unit tests PASS and `lib.rs` compiles cleanly.
- [ ] **Step 5: Commit**
  `git add src-tauri/src .github/workflows/release.yml; git commit -m "feat: wire Tauri IPC commands, System Tray lifecycle, and app updater"`

---

### Task 7: Hallmark Utilitarian Design System & Bundled Offline Fonts

**Files:**
- Create: `src/assets/fonts/` (`SpaceGrotesk`, `IBMPlexSansThai`, `JetBrainsMono` `.woff2` files for required weights: `350`/`400`/`500`/`700` body, `500`/`700` display, `400`/`500` mono)
- Create: `src/styles/tokens.css`
- Create: `src/styles/base.css`
- Create: `src/styles/controls.css`
- Modify: `src/main.ts` (import styles in order: `tokens.css`, `base.css`, `controls.css`)

**Interfaces:**
- Produces: Locked CSS custom properties (`--color-paper`, `--color-paper-2`, `--color-paper-3`, `--color-rule`, `--color-neutral`, `--color-muted`, `--color-ink`, `--color-accent`, `--color-accent-hover`, `--color-focus`, `--color-ok`, `--color-warn`, `--color-err`, `--font-display`, `--font-body`, `--font-mono`, `--radius-ctrl: 5px`, `--radius-frame: 4px`, `--space-*`) and 8-state control classes (`.btn`, `.btn-primary`, `.btn-ghost`, `.seg-toggle`, `.input-field`, `.hairline-row`, `.progress-rail`, `.drawer`).

- [ ] **Step 1: Import bundled `.woff2` fonts via `@fontsource/space-grotesk`, `@fontsource/ibm-plex-sans-thai`, and `@fontsource/jetbrains-mono` in `src/main.ts`**
  Import only needed weights (400/500/700 for Space Grotesk & IBM Plex Sans Thai, 400/500 for JetBrains Mono; note variable or 300/400 weights for dark mode optical compensation) so Vite bundles local `.woff2` files with zero external CDN URLs.
- [ ] **Step 2: Author `tokens.css` with Hallmark stamp & exact OKLCH palettes**
  Start file with:
  `/* Hallmark · genre: modern-minimal · macrostructure: Workbench (3-zone desktop) · theme: custom (Workshop Paper / Studio Rack) · enrichment: none · nav: command-strip · footer: status-bar */`
  Copy exact Light (`:root`) and Dark (`[data-theme="dark"]`) OKLCH values from spec Section 7.1, plus `@media (prefers-color-scheme: dark)` support when `data-theme="auto"`.
- [ ] **Step 3: Author `base.css` & `controls.css`**
  - `base.css`: `html, body { overflow-x: clip; background: var(--color-paper); color: var(--color-ink); font-family: var(--font-body); }`; dark mode `font-weight: 350`; headings `font-family: var(--font-display); font-style: normal; letter-spacing: -0.02em;`; `.mono-num { font-family: var(--font-mono); font-variant-numeric: tabular-nums; }`; `@media (prefers-reduced-motion: reduce)` disables transitions.
  - `controls.css`: define all 8 states (`default`, `:hover`, `:focus-visible`, `:active`, `:disabled`, `[data-state="loading"]`, `[data-state="error"]`, `[data-state="success"]`) with `2px solid var(--color-focus)` focus rings, `4px–6px` radii, flat `1px solid var(--color-rule)` dividers (zero drop-shadow card stacks), and `3px` progress rail.
- [ ] **Step 4: Verify no forbidden tokens & build passes**
  Run: `Select-String -Path src/styles/*.css -Pattern "#000000|#ffffff|#2563EB|#0F172A|gradient|backdrop-filter" ; npm run build`
  Expected: zero forbidden matches and `vite build` succeeds.
- [ ] **Step 5: Commit**
  `git add src/styles src/main.ts; git commit -m "feat: add Hallmark utilitarian OKLCH design system and local fonts"`

---

### Task 8: Typed IPC Client, Stores, First-Run Setup, Command Strip & Intake Inspector

**Files:**
- Create: `src/lib/types.ts`
- Create: `src/lib/ipc.ts`
- Create: `src/lib/format.ts`
- Create: `src/lib/format.test.ts`
- Create: `src/lib/stores.svelte.ts`
- Create: `src/components/SetupChecklist.svelte`
- Create: `src/components/CommandStrip.svelte`
- Create: `src/components/IntakeInspector.svelte`
- Create: `src/components/StreamMatrix.svelte`
- Create: `src/components/PlaylistPicker.svelte`

**Interfaces:**
- Consumes: Tauri IPC commands & events from Task 6; CSS tokens/classes from Task 7.
- Produces:
  - `formatBytes(bytes?: number | null): string`, `formatSpeed(bps?: number | null): string`, `formatDuration(secs?: number | null): string`, `formatEta(secs?: number | null): string`, `errorKindLabel(kind: ErrorKind): string`, `errorRecoveryAction(kind: ErrorKind): "update_ytdlp" | "open_cookies" | "change_dir" | "retry" | "none"`.
  - Reactive Svelte 5 store module `appState` holding `config`, `tools`, `intake`, `queue`, `appUpdate`, active drawer state, and action methods.
  - Components: `SetupChecklist`, `CommandStrip`, `IntakeInspector`, `StreamMatrix`, `PlaylistPicker`.

- [ ] **Step 1: Write failing Vitest tests in `src/lib/format.test.ts`**
  Test `formatBytes`, `formatSpeed`, `formatDuration` (including `hh:mm:ss` and `null → "—"`), `formatEta`, `errorKindLabel` for all 8+ `ErrorKind` values, and `errorRecoveryAction` mapping (`ExtractorBroken → "update_ytdlp"`, `AuthRequired/CookieAccessError → "open_cookies"`, `DiskFull → "change_dir"`).
- [ ] **Step 2: Run Vitest to verify failure**
  Run: `npx vitest run`
  Expected: FAIL.
- [ ] **Step 3: Implement `types.ts`, `ipc.ts`, `format.ts`, and `stores.svelte.ts`**
  Ensure `ipc.ts` binds every command/event signature identically to Task 6.
- [ ] **Step 4: Run Vitest to verify pass**
  Run: `npx vitest run`
  Expected: PASS.
- [ ] **Step 5: Implement `SetupChecklist`, `CommandStrip`, `IntakeInspector`, `StreamMatrix`, and `PlaylistPicker`**
  - `SetupChecklist`: shown when `tools.needs_setup` is true; displays `yt-dlp` (required), `ffmpeg + ffprobe` (recommended), `deno` (auto-satisfied if `node` detected on PATH); supports "ติดตั้งส่วนที่ขาดทั้งหมด" and custom file pickers.
  - `CommandStrip`: 52px top strip with `[ ufd ]` mono wordmark, URL input, Paste/Clear, `[Simple | Advanced]` segmented toggle.
  - `IntakeInspector`: calm keyboard-hint empty state (`Ctrl+V` เพื่อวางและดึงข้อมูลทันที); when loaded: 16:9 thumbnail + mono duration tag + uploader + title; mixed-URL pill (*"ลิงก์นี้มี Playlist ด้วย — โหลดทั้งชุด?"*); Simple Mode (presets: `Best MP4`, `Best MKV`, `1080p`, `720p`, `Audio M4A`, `Audio MP3` + 1 primary CTA); Advanced Mode embeds `StreamMatrix`, `PlaylistPicker`, subtitles, browser cookies / `cookies.txt` picker, filename template, custom args.
  - All icons are monochrome 1.5px stroke inline SVGs (zero emojis).
- [ ] **Step 6: Type-check & build**
  Run: `npm run check; npm run build`
  Expected: zero errors.
- [ ] **Step 7: Commit**
  `git add src/lib src/components/SetupChecklist.svelte src/components/CommandStrip.svelte src/components/IntakeInspector.svelte src/components/StreamMatrix.svelte src/components/PlaylistPicker.svelte; git commit -m "feat: add typed IPC layer, stores, setup view, command strip, and intake inspector"`

---

### Task 9: Transfer Queue, Status Bar, Drawers & `App.svelte`

**Files:**
- Create: `src/components/TransferQueue.svelte`
- Create: `src/components/StatusBar.svelte`
- Create: `src/components/ToolManagerDrawer.svelte`
- Create: `src/components/SettingsDrawer.svelte`
- Modify: `src/App.svelte`

**Interfaces:**
- Consumes: `appState`, `ipc`, `format` from Task 8; CSS design system from Task 7.
- Produces: Complete 3-zone desktop workbench wired with global shortcuts (`Ctrl+V`, `Enter`, `Esc`, `Ctrl+,`), slide-over drawers, Tray/background continuity, and self-healing recovery UX.

- [ ] **Step 1: Implement `TransferQueue.svelte`**
  Hairline-divided rows (no nested cards), `3px` progress rail, `tabular-nums` speed/size/ETA, status icon + Thai label, Cancel / Retry / Open Folder / Open File / Dismiss actions, expandable raw stderr on `Unknown` errors, inline recovery banner on `ExtractorBroken` (**"อัปเดต yt-dlp แล้วลองใหม่"**, plus hint to switch to `Nightly` if already on latest `Stable`), and direct settings link on `AuthRequired` / `CookieAccessError`.
- [ ] **Step 2: Implement `StatusBar.svelte`**
  Fixed `28px` bottom instrument strip showing mono telemetry: `yt-dlp <ver> [<channel>]` (amber dot when update available), `ffmpeg ok/missing`, `deno/node ok/missing`, optional app-update badge, click opens `ToolManagerDrawer`; right side shows clickable destination folder, theme cycle (`Auto / Light / Dark`), and Settings trigger.
- [ ] **Step 3: Implement `ToolManagerDrawer.svelte` & `SettingsDrawer.svelte`**
  - `ToolManagerDrawer`: top section **App Version & Self-Update** (`v3.x` + **"อัปเดตและรีสตาร์ทแอป"** gated on active jobs), followed by `yt-dlp` (channel toggle `Stable | Nightly`, Rollback button when `has_rollback`), `ffmpeg/ffprobe`, `deno` (noting `node` fallback), source badge (`managed` / `system PATH` / `custom`), last-checked timestamp, manual check & update buttons, custom path picker.
  - `SettingsDrawer`: output dir picker, concurrency (`1–4`), default preset, cookies browser + `cookies.txt` file picker, filename template, theme mode, custom `yt-dlp` args.
- [ ] **Step 4: Wire `App.svelte` + global keyboard shortcuts**
  Sync `document.documentElement.dataset.theme` with `config.theme`; run non-blocking startup sequence (`loadConfig` → `scanTools` → background `checkToolUpdates(false)` + `checkAppUpdate()`). Bind `Ctrl+V` (paste & fetch when not typing inside another text input), `Esc` (close drawer), `Ctrl+,` (open SettingsDrawer).
- [ ] **Step 5: Verify checks & build**
  Run: `npx vitest run; npm run check; npm run build`
  Expected: all pass with zero errors.
- [ ] **Step 6: Commit**
  `git add src/components src/App.svelte; git commit -m "feat: complete workbench UI, recovery queue, drawers, and shortcuts"`

---

### Task 10: Full Verification, Release Build & QA Audit

**Files:**
- Modify (only if QA finds real issues): relevant files at repo root

**Interfaces:**
- Consumes: Complete `v3/` application from Tasks 0–9.
- Produces: Verified Windows NSIS build, passing automated suites, and recorded QA evidence.

- [ ] **Step 1: Run full Rust & Frontend automated suites**
  Run:
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `npx vitest run; npm run check; npm run build`
  Expected: all pass with 0 failures and 0 TS/Svelte errors.
- [ ] **Step 2: Build Windows release bundle & measure installer size**
  Run: `npm run tauri build`
  Inspect `src-tauri/target/release/bundle/nsis/*.exe` size (confirm core installer excludes `ffmpeg` 157 MB and targets ~6–10 MB).
- [ ] **Step 3: Execute Manual Desktop QA Checklist**
  - Launch app: confirm First-Run `SetupChecklist` detects existing system `node` and guides missing `yt-dlp`/`ffmpeg`.
  - Paste real YouTube URL (single) and mixed URL (`watch?v=...&list=...`): confirm single-video default + mixed-URL switch pill works.
  - Switch `Simple` ↔ `Advanced` and `Light` ↔ `Dark`: verify Thai tone marks/vowels render crisply, contrast meets AA, zero horizontal scroll at `880 × 600`.
  - Close & reopen app: confirm `config.toml` persists settings while queue/history starts empty (in-memory).
  - Press window `✕` while download is active: confirm window hides to System Tray and download finishes in background.
  - Use Tray **"ออกจากโปรแกรม"** while downloading: confirm Task Manager shows zero leftover `yt-dlp.exe` / `ffmpeg.exe`.
- [ ] **Step 4: Record final verification commit (if any polish fixes were made)**
  Check `git status` and ensure no untracked scratch files remain.
