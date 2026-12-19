# use-full-downloader (v3.0.0)

โปรแกรมดาวน์โหลดวิดีโอและเสียงบน Windows พัฒนาใหม่ด้วย **Tauri v2 + Rust + Svelte 5**  
รองรับแพลตฟอร์มที่ [yt-dlp](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md) รองรับ (YouTube, TikTok, X/Twitter, Instagram, SoundCloud และอื่น ๆ)

> โค้ดเบสเวอร์ชันเดิม (Python v2) ถูกเก็บแยกไว้ที่ git tag **`v2-python-archive`**

---

## 📦 ดาวน์โหลดสำหรับผู้ใช้ทั่วไป

ดาวน์โหลดตัวติดตั้ง **`use-full-downloader_3.0.0_x64-setup.exe`** (NSIS, ขนาดประมาณ **4.45 MiB** จาก local release build บน x64 Windows) จากหน้า [Releases](https://github.com/Supanat-hub/use-full-downloader/releases)

ตัวติดตั้งหลักไม่รวมไฟล์ `ffmpeg` ขนาดใหญ่ไว้ในตัว — เมื่อเปิดใช้งานครั้งแรก หน้า **Setup Checklist** จะตรวจหาเครื่องมือที่มีอยู่แล้วในเครื่อง (`node`/`deno`, `yt-dlp`, `ffmpeg`) และช่วยดาวน์โหลดส่วนที่ยังขาดจากต้นทางโดยอัตโนมัติ

---

## ✨ สถาปัตยกรรมและจุดเด่น (v3.0.0)

- **Decoupled Sidecar Tools**: แยกเครื่องมือภายนอก (`yt-dlp`, `ffmpeg`/`ffprobe`, `deno` พร้อม fallback ไปยัง `node` ในระบบ) เก็บไว้ที่ `%LOCALAPPDATA%\use-full-downloader\bin\` (ติดตามสถานะด้วย `tools-manifest.json`)
  - ตรวจสอบความถูกต้องด้วย **SHA-256** ก่อนติดตั้ง
  - ติดตั้งแบบ **atomic swap** (`.prev.exe`) พร้อมทดสอบ smoke check และสามารถ **rollback** กลับเวอร์ชันก่อนหน้าได้
  - รองรับการสลับแชนเนล **`Stable` / `Nightly`** ของ `yt-dlp`
- **Defensive `yt-dlp` Adapter & Telemetry**: แปลงข้อมูล JSON อย่างยืดหยุ่นเพื่อรับมือ schema ที่เปลี่ยนได้ และอ่านสถานะดาวน์โหลดผ่าน structured `--progress-template`
- **In-Memory Concurrent Queue + Windows Job Object**: คิวงานดาวน์โหลดแบบขนาน (ปรับ `1–4` งานพร้อมกัน, ค่าเริ่มต้น `2`) เก็บคิวและประวัติในหน่วยความจำเท่านั้น ขณะที่การตั้งค่าบันทึกถาวรแบบ atomic ที่ `%APPDATA%\use-full-downloader\config.toml` และผูกโปรเซสลูกเข้ากับ Windows Job Object เพื่อปิด `yt-dlp.exe`/`ffmpeg.exe` อัตโนมัติเมื่อออกจากโปรแกรม
- **System Tray Background Downloads**: กดปิดหน้าต่าง (`×`) ขณะยังมีงานดาวน์โหลดจะซ่อนลง System Tray ให้ทำงานต่อเบื้องหลัง และเมนู Tray ออกโปรแกรมจะยุติโปรเซสลูกทั้งหมดอย่างสะอาด
- **Signed Auto-Updater (CI)**: รองรับ `tauri-plugin-updater` สำหรับ release ที่ลงนามผ่าน GitHub Actions (ปิดอัตโนมัติใน local dev build หากไม่ได้กำหนดปลั๊กอิน `updater` ใน config)
- **Hallmark Utilitarian UI (Offline Fonts)**: หน้าจอสองโหมด **`Simple` / `Advanced`** รองรับธีม `Auto` / `Light` / `Dark` และฝังฟอนต์แบบออฟไลน์ (`IBM Plex Sans Thai`, `Space Grotesk`, `JetBrains Mono`) เพื่อการแสดงผลภาษาไทยและตัวเลขที่คมชัดโดยไม่ต้องพึ่ง CDN

---

## 🛠️ สำหรับ Developer — รันและพัฒนาจาก Source

### Prerequisites
- **Node.js** 22+ และ npm
- **Rust** toolchain (`stable`, target `x86_64-pc-windows-msvc`)
- **WebView2 Runtime** (มีมาพร้อม Windows 10/11 รุ่นใหม่)

### คำสั่งหลัก

```powershell
# ติดตั้ง frontend dependencies
npm install

# รันโหมดพัฒนา (Tauri v2 + Vite HMR)
npm run tauri dev

# ทดสอบ frontend (Vitest)
npm run test

# ตรวจสอบ TypeScript / Svelte
npm run check

# ทดสอบ Rust backend
cargo test --manifest-path src-tauri/Cargo.toml

# ตรวจสอบ Rust lint (clippy)
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Build ตัวติดตั้ง Windows (NSIS)
npm run tauri build
```

> บน Windows PowerShell หาก `cargo` หรือ `rustc` ไม่อยู่ใน PATH ให้เติม `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` ก่อนรันคำสั่ง

ผลลัพธ์จาก `npm run tauri build`:

| ไฟล์ | คำอธิบาย |
|---|---|
| `src-tauri/target/release/use-full-downloader.exe` | Executable หลักของแอป |
| `src-tauri/target/release/bundle/nsis/*.exe` | ตัวติดตั้ง Windows (NSIS) |

---

## 🚀 CI Signed Releases

เวิร์กโฟลว์ [`.github/workflows/release.yml`](.github/workflows/release.yml) จะทำงานอัตโนมัติเมื่อ push tag รูปแบบ `v3.*` เพื่อสร้าง Draft Release บน GitHub พร้อม artifact ที่ลงนามสำหรับ `tauri-plugin-updater` โดยผสานค่าจาก `src-tauri/tauri.ci.conf.json`

GitHub Repository Secrets ที่ต้องตั้งค่า:
- `TAURI_UPDATER_PUBLIC_KEY` — Public key สำหรับฝังใน `plugins.updater.pubkey`
- `TAURI_SIGNING_PRIVATE_KEY` — Private key สำหรับลงนาม updater artifact
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — รหัสผ่านของ private key

---

## 📁 โครงสร้างโปรเจกต์

```text
use-full-downloader/
├── .github/workflows/
│   └── release.yml            # CI build & signed Windows release
├── src/                       # Frontend (Svelte 5 + TypeScript + Vite)
│   ├── App.svelte
│   ├── components/            # CommandStrip, IntakeInspector, PlaylistPicker,
│   │                          # StreamMatrix, TransferQueue, SetupChecklist,
│   │                          # SettingsDrawer, ToolManagerDrawer, StatusBar
│   ├── lib/                   # ipc.ts, stores.svelte.ts, format.ts, types.ts
│   └── styles/                # tokens.css, base.css, controls.css
├── src-tauri/                 # Backend (Rust + Tauri v2)
│   ├── tauri.conf.json        # Config หลัก (NSIS bundle, CSP, window)
│   ├── tauri.ci.conf.json     # Overlay สำหรับ CI signed updater release
│   └── src/
│       ├── lib.rs / main.rs   # Entry point & app setup
│       ├── commands.rs        # Tauri IPC commands
│       ├── config.rs          # AppConfig & atomic TOML persistence
│       ├── app_updater.rs     # tauri-plugin-updater gating & checks
│       ├── thumbnail.rs       # LRU thumbnail cache
│       ├── tray.rs            # System Tray & close-to-tray logic
│       ├── queue/             # job, scheduler, Windows Job Object (win_job)
│       ├── tools/             # manifest, resolver, SHA-256 updater/rollback
│       └── ytdlp/             # protocol, defensive adapter, dto, errors
├── package.json
└── README.md
```

---

## 📋 แพลตฟอร์มที่รองรับ (ตัวอย่าง)

| กลุ่ม | แพลตฟอร์ม |
|---|---|
| Video | YouTube, Vimeo, Dailymotion, Twitch VOD |
| Social | TikTok, Twitter/X, Instagram, Facebook, Reddit |
| Music | SoundCloud, Bandcamp |
| News | BBC iPlayer, CNN, NHK |

ดูรายการทั้งหมดได้ที่ [yt-dlp supported sites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md)

---

## 📄 License

MIT
