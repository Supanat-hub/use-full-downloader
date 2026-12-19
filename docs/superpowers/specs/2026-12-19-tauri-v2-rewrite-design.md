# Design Document: `use-full-downloader` v3 (Tauri v2 Rewrite + Decoupled Sidecar Tool Manager)

**วันที่:** 2026-12-19  
**สถานะ:** Approved (v1.0) — พร้อมวางแผน implement  
**สถาปัตยกรรมที่เลือก:** Tauri v2 (Rust backend + Svelte 5 / TypeScript / Pure CSS frontend)

---

## 1. Intent & Context — ทำไมต้องเขียนใหม่

โปรเจคปัจจุบัน (`v2.0.0`, Python + CustomTkinter) มีข้อจำกัดเชิงโครงสร้างที่ทำให้พังง่ายเมื่อแพลตฟอร์มและเครื่องมือภายนอกอัปเดต:

| ปัญหาที่พบในโค้ดปัจจุบัน | ตำแหน่งไฟล์ | ผลกระทบ |
| --- | --- | --- |
| Import `yt_dlp` ตรงๆ แล้วแพ็คแข็งลง PyInstaller พร้อม hardcode `hiddenimports` | `core/fetcher.py`, `core/downloader.py`, `build.spec` | ผู้ใช้อัปเดต `yt-dlp` เองไม่ได้เลย พอ YouTube/TikTok เปลี่ยน signature ต้องรอ build installer ใหม่ทั้งก้อน |
| ไม่มีระบบจัดการ JS runtime (`deno` / `node`) | — | `yt-dlp` ยุคใหม่ต้องใช้ JS runtime เพื่อแก้ EJS/n-challenge ของ YouTube |
| มัด `ffmpeg.exe` ขนาด 156.6 MB ลง installer และไม่ได้แตก `ffprobe.exe` มาด้วย | `build.py`, `vendor/ffmpeg/ffmpeg.exe` | ตัวติดตั้งบวมเกินจำเป็น และไม่สามารถอัปเดต ffmpeg แยกจากแอปได้ |
| ค่า Settings ไม่ถูกบันทึกลงดิสก์ | `ui/app.py`, `ui/components/settings_panel.py` | `output_dir`, `ffmpeg_path`, และธีมถูกรีเซ็ตทุกครั้งที่ปิดเปิดแอปใหม่ |
| `extract_flat: False` ตอนดึง metadata | `core/fetcher.py:176` | วางลิงก์ Playlist แล้วดึงข้อมูลเต็มทีละคลิปจนค้างนาน |
| Hardcode `merge_output_format: "mp4"` และหาไฟล์ผลลัพธ์ด้วยการ glob | `core/downloader.py:196, 267-277` | บาง format รวมเป็น mp4 ไม่สมบูรณ์ และการเดาชื่อไฟล์ผิดพลาดได้เมื่อมีอักขระพิเศษ |
| UI ใช้ Tailwind Slate + Blue-600 และการ์ดขอบมน `12px` ซ้อนกรอบหลายชั้น | `ui/theme.py`, `ui/components/*` | หน้าตาเหมือน template ทั่วไป (AI slop) และติดบั๊ก/ข้อจำกัดของ CustomTkinter (เช่น workaround tab ใน `format_selector.py:64-68`) |

การ Rewrite ด้วย **Tauri v2** แยก **ตัวแอป (Rust Core + UI)** ออกจาก **เครื่องมือภายนอก (`yt-dlp`, `ffmpeg`/`ffprobe`, `deno`)** อย่างเด็ดขาด แก้ทั้งเรื่องความทนทานต่อการอัปเดต ความเร็ว/RAM และเปิดอิสระเต็มที่ในการออกแบบ UI ใหม่

---

## 2. Audience, Goals, Non-Goals, Anti-Goals

### Audience
* **ผู้ใช้หลัก:** เจ้าของโปรเจค (ต้องการคุมละเอียด อัปเดตไว และใช้งานได้เร็วด้วยคีย์บอร์ด)
* **ผู้ใช้รอง:** คนทั่วไปที่ไม่รู้จัก `yt-dlp`, codec, หรือ bitrate (ต้องวางลิงก์แล้วกดโหลดได้ทันทีโดยไม่สับสน)

### Use Case & Tone
* **Use Case:** Dual-Mode Progressive Disclosure — เปิดมาเจอ **Simple Mode** ที่สะอาดและโหลดได้ในคลิกเดียว พร้อมสวิตช์สลับเป็น **Advanced Mode** เพื่อเปิดเครื่องมือควบคุมละเอียดทั้งหมด
* **Tone:** **Utilitarian** — บุคลิกแบบเครื่องมือช่าง/สตูดิโอเสียงที่คม ชัด สัญญาณสูง ไร้การตกแต่งเกินจำเป็น

### Goals
1. **Update-Resilient Sidecars:** แยก `yt-dlp`, `ffmpeg`/`ffprobe`, `deno` ออกจากตัวแอป ตรวจจับอัปเดตอัตโนมัติ กดอัปเดตในแอปได้ ตรวจ SHA-256 และ rollback อัตโนมัติหากตัวใหม่เปิดไม่ขึ้น
2. **Contract-Resilient Integration:** สื่อสารกับ `yt-dlp` ผ่าน JSON และ `--progress-template` แบบกำหนดเองผ่าน Adapter layer ชั้นเดียว ไม่ parse ข้อความ stdout ทั่วไป
3. **Self-Healing UX:** เมื่องานล้มเหลวเพราะ extractor/signature เปลี่ยน แอปแยกแยะสาเหตุและแสดงปุ่ม **"อัปเดต yt-dlp แล้วลองใหม่"** บนแถวงานนั้นทันที
4. **Performance & Footprint:** ใช้ Rust `tokio` จัดการคิว async โหลดพร้อมกันได้หลายงาน, กิน RAM ต่ำ (~50–80 MB idle ใน WebView2 — ตัวเลขเป้าหมายสำหรับสถาปัตยกรรมนี้ ต้องวัดจริงหลัง build), ตัวติดตั้ง core เล็ก (~6–10 MB ไม่รวม sidecar)
5. **Persistent Config & Complete UX:** บันทึกการตั้งค่าถาวร, รองรับ Playlist แบบ flat + เลือกโหลดบางคลิปได้, รองรับ `--cookies-from-browser`, และตัด process ลูกสะอาดเมื่อกดยกเลิกหรือปิดแอป
6. **Anti-AI-Slop Utilitarian UI:** ออกแบบใหม่ทั้งระบบด้วย OKLCH tokens, offline `.woff2` fonts ที่รองรับภาษาไทยคมกริบ, zero nested cards, zero gradients

### Non-Goals
* ไม่เขียน site extractor แทน `yt-dlp` ใน Rust
* ไม่ทำโปรแกรมตัดต่อ/แปลงไฟล์วิดีโอในตัว (video editor / batch transcoder)
* ไม่ทำเวอร์ชัน mobile หรือ web app
* ไม่ทำระบบบัญชีหรือ cloud sync

### Anti-Goals (ถือว่าล้มเหลวแม้โค้ดจะทำงานได้)
* ห้ามแพ็ค/ฝัง `yt-dlp` หรือ `ffmpeg` ขนาด 157 MB ไว้ใน core installer
* ห้าม parse stdout ที่เป็น human-readable text หรือใช้ regex กับสี ANSI ของ `yt-dlp`
* ห้ามใช้พาเล็ตต์ Tailwind Slate + Blue-600 หรือการ์ดขอบมนซ้อนการ์ด
* ห้ามยัดศัพท์เทคนิคอย่าง `av01`, `opus`, `format_id` ลงมาเกะกะใน **Simple Mode**

---

## 3. Constraints

* **Platform หลัก:** Windows 10/11 x64 (ใช้ Edge WebView2 ที่มีมากับระบบ) แต่โค้ด Rust ใช้ `directories` และ `std::path` แบบ portable เพื่อรองรับ macOS/Linux ได้ในอนาคต
* **Offline-ready Typography:** ฝังไฟล์ฟอนต์ `.woff2` ไว้ใน assets ของ frontend โดยตรง (ไม่ดึง CDN ตอนเปิดแอป)
* **การเก็บรักษาโค้ดเดิมและตำแหน่งโปรเจค v3:** *(User override)* รื้อระบบ Python v2 เดิมที่ repo root และ scaffold โปรเจค Tauri v2 (`package.json`, `src/`, `src-tauri/`, `.github/workflows/release.yml`) ที่ repo root โดยตรง — เก็บประวัติโค้ด Python v2 เดิมไว้ถาวรด้วย git tag `v2-python-archive`
* **ภาษา UI (Localization):** *(Planner call)* เริ่มจาก UI **ภาษาไทยเป็นหลัก** แต่ Rust Core ส่งสถานะ/ข้อผิดพลาดเป็น structured enum (`ErrorKind` + params) แทนข้อความไทยที่ hardcode เพื่อให้เพิ่มการสลับภาษา TH/EN ได้ง่ายในอนาคต
* **สถานะเครื่องพัฒนาปัจจุบัน:** มี `node`, `npm`, `python` แล้ว แต่ยังไม่มี `rustc`/`cargo` (`rustup`) และต้องตรวจสอบ MSVC Build Tools — จัดเป็น Step 0 ของการเตรียม environment ในแผน implement

---

## 4. Approaches Considered & Selected

| แนวทาง | Idle RAM (ประมาณการ) | ขนาดตัวติดตั้ง Core | ความอิสระในการออกแบบ / ภาษาไทย | สถานะ |
| --- | :---: | :---: | :--- | :--- |
| **A. Tauri v2 (Rust Backend + WebView2 UI)** | ~50–80 MB | ~6–10 MB | เต็ม 100% — CSS สมัยใหม่ (OKLCH, Grid), DirectWrite เรนเดอร์สระ/วรรณยุกต์ไทยคมกริบ | **เลือกแนวทางนี้** |
| **B. Pure Rust + `iced`** | ~20–35 MB | ~6–12 MB | จำกัดระดับกลาง — ต้องสร้าง custom widget และ animation เองเยอะมากเพื่อหนีหน้าตาสำเร็จรูป | ไม่เลือก |
| **C. Pure Rust + `Slint`** | ~20–35 MB | ~6–12 MB | ดีขึ้นกว่า `iced` แต่ ecosystem เล็กกว่าเว็บ ต้องเช็คความนิ่งภาษาไทยและเงื่อนไข license | ไม่เลือก |

*(ตัด `egui` ออกเพราะไม่เหมาะกับ UI สไตล์ utilitarian ที่ต้องการ typography ละเอียด และตัด `GPUI` ออกเพราะ API ยังเปลี่ยนไวและการรองรับ Windows ยังไม่นิ่ง)*

**เหตุผลที่เลือก Tauri v2:** คอขวดของแอปนี้คือการจัดการคิว, JSON parsing, SHA-256 verification, และการคุม subprocess ซึ่งรันบน Rust (`tokio`) ทั้งหมด การเลือก Tauri v2 ได้ความเร็วและเสถียรภาพระดับ Rust เต็มตัว ขณะที่ยังได้ตัวติดตั้งเล็กและอิสระในการออกแบบ UI ให้พ้น AI slop สูงสุด

---

## 5. Decoupled Sidecar Tool Manager (Update-Resilience Blueprint)

### 5.1 โฟลเดอร์จัดเก็บและ Manifest
แยกเก็บ binary ภายนอกในโฟลเดอร์ที่ user เขียนได้ (ไม่ต้องขอสิทธิ์ Admin):

```text
%LOCALAPPDATA%\use-full-downloader\
├── bin\
│   ├── yt-dlp.exe
│   ├── yt-dlp.prev.exe          # สำรองไว้ rollback อัตโนมัติ
│   ├── ffmpeg.exe
│   ├── ffprobe.exe
│   ├── deno.exe
│   ├── tools-manifest.json
│   └── .staging\                # พื้นที่โหลด + ตรวจ hash ก่อน swap
└── cache\
    └── thumbs\                  # cache ภาพ thumbnail
```

Schema ของ `tools-manifest.json`:

```json
{
  "schema_version": 1,
  "tools": {
    "yt-dlp": {
      "version": "2026.12.01",
      "channel": "stable",
      "sha256": "<hex>",
      "source_url": "https://github.com/yt-dlp/yt-dlp/releases/download/...",
      "etag": "\"...\"",
      "last_checked_at": "2026-12-19T05:00:00Z",
      "installed_at": "2026-12-19T05:00:10Z"
    }
  }
}
```

*(หมายเหตุ: ค่าในตัวอย่าง JSON เป็นเพียงตัวอย่างโครงสร้าง schema)*

### 5.2 ลำดับการค้นหาเครื่องมือ (Resolution Order)
* **`yt-dlp`:**
  1. Custom path ที่ผู้ใช้ระบุใน Settings
  2. Managed `%LOCALAPPDATA%\use-full-downloader\bin\yt-dlp.exe` *(แนะนำเป็นหลัก เพื่อให้กดอัปเดตแบบ atomic ในแอปได้โดยไม่ชนกับสิทธิ์ Admin หรือ package manager ภายนอก)*
  3. System `PATH` *(โหมดอ่านอย่างเดียว — แสดง badge ว่าเป็น external binary และแนะนำให้สลับเป็น managed copy หากต้องการอัปเดตในแอป)*
* **`ffmpeg` / `ffprobe`:**
  1. Custom path ที่ผู้ใช้ระบุใน Settings
  2. Managed `bin/`
  3. System `PATH`
* **JS Runtime (`deno` / `node`):** *(Planner call)*
  1. Custom path ที่ผู้ใช้ระบุใน Settings
  2. Managed `bin/deno.exe` (ส่ง `--js-runtimes deno:<path>`)
  3. System `PATH`: ตรวจ `deno` ก่อน แล้ว fallback เป็น `node` (`--js-runtimes node:<path>`) ถ้ามีติดตั้งอยู่ในเครื่องแล้ว เพื่อไม่ต้องบังคับโหลด `deno` ซ้ำโดยไม่จำเป็น

### 5.3 การตรวจจับอัปเดต (Non-blocking Update Check)
* ตรวจเบื้องหลังเมื่อเปิดแอป (throttle ไม่เกิน 1 ครั้งต่อ 24 ชั่วโมง) และมีปุ่ม **"ตรวจหาอัปเดต"** แบบ manual ใน Tool Manager drawer
* ใช้ GitHub Releases API:
  * `yt-dlp` (`stable`): `https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest`
  * `yt-dlp` (`nightly`): `https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest`
  * `deno`: `https://api.github.com/repos/denoland/deno/releases/latest`
  * `ffmpeg`/`ffprobe`: `https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest` *(ดึง asset zip ฝั่ง win64-gpl และแตกเฉพาะ `bin/ffmpeg.exe` + `bin/ffprobe.exe`)*
* ส่ง header `If-None-Match` จาก `etag` เดิมเพื่อรองรับ `304 Not Modified` และลดความเสี่ยงติด rate-limit ของ GitHub API
* แจ้งเตือนด้วยจุดสีอำพันเล็กๆ ที่ Status Bar ด้านล่างเท่านั้น (ไม่เด้ง popup ขัดจังหวะการใช้งาน)

### 5.4 Atomic Update, Verification & Auto-Rollback
ทุกการอัปเดตทำตามลำดับนี้เสมอ:
1. ดาวน์โหลด binary และไฟล์ checksum (`SHA2-256SUMS` สำหรับ `yt-dlp`, checksum file ของ release ที่รองรับสำหรับ `deno`/`ffmpeg`) ลง `bin/.staging/`
2. คำนวณและตรวจ **SHA-256** อย่างเข้มงวด — ถ้าไม่ตรงให้ยกเลิกและลบทิ้งใน `.staging/` ทันที
3. **Smoke test:** รัน `<staging>.exe --version` (timeout 10 วินาที) ยืนยันว่าไฟล์รันได้จริงบนเครื่องนี้
4. **Active-job gate:** ถ้ามีงานดาวน์โหลดกำลังรันอยู่ ให้แสดงตัวเลือก *"รอให้งานปัจจุบันเสร็จแล้วอัปเดตอัตโนมัติ"* (ไม่ทับไฟล์ขณะ process ทำงาน)
5. **Atomic Windows swap:**
   * ย้ายไฟล์ปัจจุบัน `yt-dlp.exe` → `yt-dlp.prev.exe`
   * ย้ายไฟล์ใหม่จาก `.staging/yt-dlp.new.exe` → `yt-dlp.exe`
   * อัปเดต `tools-manifest.json` แบบ write-temp-then-rename
6. **Auto-rollback:** หากหลัง swap แล้วการเรียก `yt-dlp` ครั้งถัดไปล้มเหลวระดับ process/startup (spawn fail, exit code ผิดปกติที่ไม่ได้เกิดจาก network หรือ extractor) ให้สลับ `yt-dlp.prev.exe` กลับมาเป็น `yt-dlp.exe` อัตโนมัติ พร้อมแจ้งผู้ใช้ใน Status Bar / Tool Manager

*(Planner call)* รองรับ `ffmpeg` จาก BtbN `win64-gpl` พร้อมแตกทั้ง `ffmpeg.exe` และ `ffprobe.exe` และถ้า BtbN ไม่มี `SHA2-256SUMS` ใน release นั้น ให้ตรวจสอบผ่านฟิลด์ `digest` ของ GitHub Releases API (หรือ fallback เช็คขนาดไฟล์ + smoke test `-version` หากไม่มี digest และแจ้งสถานะ verification อย่างตรงไปตรงมา)

### 5.5 First-Run Bootstrapper
เมื่อเปิดแอปครั้งแรก (หรือเมื่อขาดเครื่องมือที่จำเป็น):
* สแกนเครื่องมือทั้ง 3 กลุ่ม (`yt-dlp`, `ffmpeg`/`ffprobe`, และ JS runtime `deno`/`node`) จาก managed dir และ system `PATH`
* แสดงหน้า **Setup Checklist** ที่เรียบง่าย:
  * **`yt-dlp`** (จำเป็น) — โหลดตรงจาก official release
  * **`ffmpeg` + `ffprobe`** (แนะนำ — จำเป็นสำหรับรวมภาพ+เสียงความละเอียดสูงและแปลงเสียง)
  * **`deno`** (แนะนำ — จำเป็นสำหรับ YouTube JS challenge; *ถ้าตรวจพบ `node` บนเครื่องแล้ว ให้ขึ้นสถานะพร้อมใช้งานผ่าน `node` และไม่บังคับโหลด `deno`*)
* ผู้ใช้เลือกกด **"ติดตั้งส่วนที่ขาดทั้งหมด"**, โหลดทีละตัวพร้อม progress bar, หรือกด **"ระบุไฟล์ที่มีอยู่แล้ว"** (สำหรับผู้ใช้ที่ลงผ่าน winget/scoop/PATH อยู่แล้ว)

### 5.6 App Self-Update (`tauri-plugin-updater`)
นอกเหนือจากการอัปเดต sidecar (`yt-dlp`, `ffmpeg/ffprobe`, `deno`) ตัวแอป Tauri v3 เองรองรับการอัปเดตอัตโนมัติผ่าน **`tauri-plugin-updater`**:
* **Release Channel & Verification:** ชี้ไปยัง GitHub Releases `latest.json` endpoint ของ repo นี้ โดยตรวจลายเซ็นดิจิทัลด้วย **minisign public key** ที่ฝังไว้ใน `tauri.conf.json` (private signing key เก็บเฉพาะใน GitHub Actions CI secrets เท่านั้น ห้าม commit ลง repo)
* **UX ไม่ขัดจังหวะ:** ตรวจสอบอัปเดตเบื้องหลังตอนเปิดแอปพร้อมกับ sidecar (throttle ไม่เกิน 1 ครั้งต่อ 24 ชม.) เมื่อพบเวอร์ชันใหม่จะแสดงจุด/badge เล็กๆ ใน Status Bar และเปิดปุ่ม **"อัปเดตและรีสตาร์ทแอป"** (`App v3.x → v3.y`) ด้านบนสุดของ Tool Manager Drawer
* **Active-Job Gate:** หากยังมีงานดาวน์โหลดกำลังทำงานอยู่ (`has_active_jobs()`) ให้แจ้งเตือนและรอให้งานเสร็จ หรือให้ผู้ใช้ยืนยันก่อนรีสตาร์ทเพื่อติดตั้งอัปเดต

---

## 6. Rust Core Architecture (`src-tauri/src/`)

โครงสร้างโมดูลที่แนะนำ:

```text
src-tauri/src/
├── main.rs
├── lib.rs                 # Tauri setup, state, command registration
├── commands.rs            # Thin IPC handlers เรียกเข้า core services
├── config.rs              # Load/save %APPDATA%\use-full-downloader\config.toml
├── tray.rs                # System Tray icon, menu, และ CloseRequested lifecycle
├── app_updater.rs         # tauri-plugin-updater wrapper สำหรับอัปเดตตัวแอปแบบมีลายเซ็น
├── thumbnail.rs           # HTTP fetch + LRU disk cache สำหรับ thumbnail
├── tools/
│   ├── mod.rs
│   ├── manifest.rs        # tools-manifest.json (atomic read/write)
│   ├── resolver.rs        # custom -> managed -> PATH resolution
│   └── updater.rs         # ETag check, download, SHA-256, smoke test, swap, rollback
├── ytdlp/
│   ├── mod.rs
│   ├── protocol.rs        # CLI argument builders & structured line parser
│   ├── dto.rs             # Defensive serde DTOs สำหรับ raw JSON
│   ├── adapter.rs         # แปลง DTO -> domain structs (MediaInfo, FormatOption)
│   └── errors.rs          # ErrorKind classifier จาก stderr
└── queue/
    ├── mod.rs
    ├── job.rs             # Job state machine & domain types
    ├── win_job.rs         # Windows Job Object สำหรับ kill process tree
    └── scheduler.rs       # tokio Semaphore scheduler + throttled event emitter
```

### 6.1 Contract-Resilient `yt-dlp` Protocol (`ytdlp/protocol.rs`)

**Metadata Fetch:**
```text
yt-dlp --dump-single-json --flat-playlist --no-warnings --no-playlist-reverse \
  [--no-playlist] \
  [--ffmpeg-location <dir>] \
  [--js-runtimes <deno|node>:<path>] \
  [--cookies-from-browser <browser> | --cookies <path>] \
  -- <url>
```
* วิดีโอเดี่ยวจะได้ `formats` ครบในคำสั่งเดียว
* Playlist จะได้รายการ `entries` แบบ flat ทันทีโดยไม่ค้าง (ผู้ใช้ค่อยกดเลือกโหลดทั้งหมดหรือเลือกเฉพาะรายการ)
* **Mixed URL (`watch?v=...&list=...`):** *(Planner call)* เริ่มต้นดึงเฉพาะ **วิดีโอเดี่ยว** (`--no-playlist`) เพื่อไม่ให้ผู้ใช้เผลอดึง Playlist 100 คลิปโดยไม่ตั้งใจ และแสดงปุ่มสลับเล็กๆ ใน Intake Inspector: *"ลิงก์นี้มี Playlist ด้วย — โหลดทั้งชุด?"*
* **Playlist Output Folder:** *(Planner call)* บันทึกลงโฟลเดอร์ย่อย `%(playlist_title)s/` ใต้ `output_dir` โดยอัตโนมัติ และใช้ format/preset ที่เลือกกับทุกคลิปที่ติ๊กในชุดนั้น (per-item override อยู่นอก scope v3)
* ใส่ `--` ก่อน `<url>` เสมอเพื่อกัน URL ที่มี `-` นำหน้าถูกตีความเป็น flag

**Download Execution & Structured Telemetry:**
```text
yt-dlp --newline --no-colors --no-playlist \
  --progress-template "download:UFD_PROG|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s" \
  --progress-template "postprocess:UFD_PP|%(progress.status)s|%(progress.postprocessor)s" \
  --print "after_move:UFD_FILE|%(filepath)s" \
  [--ffmpeg-location <dir>] \
  [--js-runtimes <deno|node>:<path>] \
  [--cookies-from-browser <browser> | --cookies <path>] \
  -f <format_expr> \
  [sort / container / subtitle / output template args] \
  -- <url>
```
* อ่านค่าบรรทัดที่ขึ้นต้นด้วย `UFD_PROG|`, `UFD_PP|`, และ `UFD_FILE|` เท่านั้น (ค่าที่ไม่ใช่ตัวเลข เช่น `"NA"` หรือว่าง ให้แปลงเป็น `None`)
* ไม่ใช้ filename globbing เพื่อเดาไฟล์ผลลัพธ์ — รับ path จริงจาก `UFD_FILE|` (มี fallback ใช้ `%(filename)s` กรณีไม่มี post-move)

*(Planner call)* ใช้ `--js-runtimes <deno|node>:<path>` ตามมาตรฐาน `yt-dlp` ปัจจุบัน และถ้าผู้ใช้มี `yt-dlp` เก่าที่ยังไม่รู้จัก flag นี้ (เช็คจาก `ErrorKind` หรือ `--version`) ให้ fallback ตัด flag ออกและแจ้งแนะนำให้อัปเดต `yt-dlp`

### 6.2 Defensive Deserialization (`ytdlp/dto.rs` + `ytdlp/adapter.rs`)
* ทุก struct ที่ deserialize จาก `yt-dlp` JSON ใช้ `#[serde(default)]` และ**ไม่ใส่** `#[serde(deny_unknown_fields)]` เพื่อให้รับมือ field ใหม่ได้โดยไม่พัง
* เขียน custom tolerant deserializer สำหรับตัวเลข (`height`, `duration`, `filesize`, `tbr`, `abr`) ให้รองรับทั้ง `int`, `float`, `string`, และ `null`
* ส่วนที่เหลือของแอป (scheduler, IPC, UI) รู้จักเฉพาะ domain struct ของเราเอง (`MediaInfo`, `PlaylistEntry`, `FormatOption`) — เมื่อ `yt-dlp` เปลี่ยนโครงสร้าง JSON ในอนาคต แก้เฉพาะที่ `dto.rs` + `adapter.rs`

### 6.3 Smart Container & Format Selection
* **Simple Mode:**
  * `Best Video (MP4)`: *(Planner call)* ใช้ `-f bv*+ba/b -S vcodec:h264,ext:mp4:m4a --merge-output-format mp4` เพื่อให้ได้ไฟล์ MP4 ที่เปิดได้ทุกเครื่อง/ทุกแอป (Windows Media Player, LINE, Discord, มือถือ) โดยไม่ต้อง transcode ช้าๆ — และมีตัวเลือก `Best Quality (MKV)` ให้กรณีต้องการ VP9/AV1 ความชัดสูงสุด
  * `1080p / 720p`: `-f bv*[height<=1080]+ba/b[height<=1080]/best -S vcodec:h264,ext:mp4:m4a --merge-output-format mp4` (หรือ `720`)
  * `Audio Only`: `-x --audio-format m4a` (หรือ `mp3` ตามที่เลือก)
* **Advanced Mode:**
  * ส่ง `format_id` ที่เลือกตรงๆ (หรือ `video_id+audio_id` ถ้าผู้ใช้จับคู่แยก)
  * รองรับการเลือก container override (`Auto`, `MP4`, `MKV`, `WEBM`), การฝัง/แยกซับไตเติล (`--write-subs`, `--write-auto-subs`, `--sub-langs`), filename template (`-o`), **Cookies** (รองรับทั้ง `--cookies-from-browser` และไฟล์ Netscape `cookies.txt` ผ่าน `--cookies <path>` *(Planner call)* เพื่อแก้ปัญหา Chrome/Edge App-Bound Encryption และ DB lock บน Windows), และ custom extra args (แยก token ด้วย parser ที่ปลอดภัย ไม่ผ่าน `cmd.exe /C`)

### 6.4 Error Classifier & Self-Healing Recovery (`ytdlp/errors.rs`)
จำแนก `stderr` เป็น enum `ErrorKind`:

| `ErrorKind` | ตัวอย่างสัญญาณใน `stderr` | การตอบสนองใน UI |
| --- | --- | --- |
| `ExtractorBroken` | `HTTP Error 403`, `nsig extraction failed`, `Signature extraction`, `JS challenge`, `Unable to extract` | แสดงปุ่ม **"อัปเดต yt-dlp แล้วลองใหม่"** บนแถวงานทันที (ถ้าใช้ `stable` ล่าสุดอยู่แล้ว แนะนำตัวเลือกสลับเป็น `nightly`) |
| `AuthRequired` | `Sign in to confirm`, `login required`, `Use --cookies-from-browser`, `members-only` | แสดงลิงก์เปิดช่องตั้งค่า Cookies (เลือก browser หรือไฟล์ `cookies.txt`) ทันที |
| `CookieAccessError` | `Could not copy Chrome cookie database`, `DPAPI`, `App-Bound`, `failed to decrypt cookie` | แนะนำให้ปิดเบราว์เซอร์ก่อนลองใหม่ หรือสลับไปใช้ไฟล์ `cookies.txt` (พร้อมลิงก์เปิด Settings) |
| `RateLimited` | `HTTP Error 429`, `Too Many Requests` | แจ้งให้รอสักครู่และลดจำนวนงานโหลดพร้อมกัน |
| `NetworkError` | `timed out`, `Name or service not known`, `Connection reset`, `TLS` | แสดงปุ่ม Retry |
| `DiskFull` | `No space left on device`, `There is not enough space on the disk` | แจ้งพื้นที่เต็มพร้อมปุ่มเปลี่ยนโฟลเดอร์ |
| `Cancelled` | ผู้ใช้ยกเลิก | ปิดแถวงานเป็นสถานะยกเลิก (ไม่โชว์เป็น error) |
| `Unknown` | อื่นๆ | แสดงข้อความสรุป + ปุ่มขยายดู raw stderr เพื่อนำไปตรวจสอบต่อ |

### 6.5 In-Memory Async Queue Scheduler, System Tray & Process Cleanup (`queue/`, `tray.rs`)
* **In-Memory Session Scope:** คิวและประวัติการดาวน์โหลดเก็บใน **memory เฉพาะรอบที่เปิดแอป** (ไม่มี SQLite/history DB ลงดิสก์; ล้างอัตโนมัติเมื่อออกจากโปรแกรมจริง)
* ใช้ `tokio::sync::Semaphore` คุม `max_concurrent` (1–4, default `2`)
* State machine ของงาน:
  `Queued → Fetching → Downloading → PostProcessing → Done | Cancelled | Failed(ErrorKind)`
* **Window-Close Lifecycle & System Tray (`tray.rs`):**
  * เปิดใช้ feature `tray-icon` ของ Tauri v2
  * เมื่อกดปุ่มปิดหน้าต่าง (`CloseRequested`): ถ้ายังมีงานสถานะ `Queued | Fetching | Downloading | PostProcessing` ให้ยกเลิกการปิดแล้ว **ซ่อนหน้าต่างหลักลง System Tray** เพื่อให้ดาวน์โหลดทำงานต่อเบื้องหลัง (ถ้าไม่มีงานค้าง ให้ปิดแอปตามปกติ)
  * คลิกซ้ายที่ไอคอน Tray หรือเลือกเมนู **"แสดงหน้าต่าง"**: แสดงและ focus หน้าต่างหลักกลับมา
  * เมนู **"ออกจากโปรแกรม"** ใน Tray: ยกเลิกงานทั้งหมด, drop Windows Job Object (ปิด `yt-dlp.exe`/`ffmpeg.exe` ลูกทันที), และปิดแอปจริง
* **Windows Job Object (`win_job.rs`):** ผูกทุก subprocess `yt-dlp.exe` เข้า Windows Job Object ที่มี flag `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` เพื่อให้การกด Cancel หรือการออกจริงผ่าน Tray ปิดทั้ง `yt-dlp.exe` และ `ffmpeg.exe` ลูกทันที ไม่มี process ผีค้างกิน RAM
* **Throttled Events:** Push ความคืบหน้าผ่าน Tauri v2 typed `Channel`/event โดย throttle ไว้ที่ ~12 Hz (ราว 80ms) เพื่อไม่ให้ UI กระตุกตอนความเร็วโหลดสูง

### 6.6 Persistent Config (`config.rs`)
เก็บที่ `%APPDATA%\use-full-downloader\config.toml` (เขียนแบบ atomic write-temp-then-rename):
* `output_dir`: โฟลเดอร์ปลายทาง (default: OS `Downloads`)
* `ui_mode`: `"simple" | "advanced"` (default: `"simple"`)
* `theme`: `"auto" | "light" | "dark"` (default: `"auto"`)
* `max_concurrent`: `1..=4` (default: `2`)
* `default_preset`: `"best_mp4" | "best_mkv" | "1080p" | "720p" | "audio_m4a" | "audio_mp3"`
* `ytdlp_channel`: `"stable" | "nightly"` (default: `"stable"`)
* `cookies_browser`: `null | "chrome" | "edge" | "firefox" | "brave"`
* `cookies_file`: `null | string` (path ไปยังไฟล์ Netscape `cookies.txt` — ใช้เมื่อ browser extraction ติด App-Bound Encryption บน Windows)
* `custom_paths`: `{ ytdlp?, ffmpeg?, deno?, node? }`
* `filename_template`: default `"%(title)s [%(id)s].%(ext)s"`
* `custom_ytdlp_args`: `string[]` (ใช้ใน Advanced Mode)

### 6.7 Thumbnail Proxy & Cache (`thumbnail.rs`)
* Backend Rust เป็นผู้ดึงภาพ thumbnail ด้วย `reqwest` (พร้อม User-Agent และ timeout 10s) แล้ว cache ลง `%LOCALAPPDATA%\use-full-downloader\cache\thumbs\` (จำกัดขนาด cache แบบ LRU เช่น 50 MB *(Planner call)*)
* ส่งกลับไปให้ frontend ผ่าน custom protocol หรือ data URL เพื่อแก้ปัญหา CORS/hotlink block จาก Instagram และ TikTok

---

## 7. Hallmark Utilitarian UI / UX Specification

* **Genre:** `modern-minimal` (Utilitarian Workbench / Studio Instrument register)
* **Macrostructure:** 3-Zone Desktop Workbench (ไม่มี hero, ไม่มี marketing fluff, **ไม่ใช้การ์ดขอบมนซ้อนกรอบ** — แยกพื้นที่ด้วยเส้น hairline `1px solid var(--color-rule)` และพื้นผิวต่างระดับที่สะอาด)
* **Anti-AI-Slop Guardrails:**
  * Zero Tailwind Slate (`#0F172A`/`#1E293B`) + Blue-600 (`#2563EB`)
  * Zero pure `#000000` หรือ `#FFFFFF` เป็นสีพื้น
  * Zero gradient / glassmorphism / neon glow
  * Zero italic headings (`font-style: normal` เสมอ)
  * Control border-radius แน่นคม (`4px–6px`) ไม่ใช่ `12px–16px` พองๆ

### 7.1 Locked OKLCH Colour Tokens

Anchor hue: **Warm Stone (`75–85`)** + Accent เดียว: **Signal Vermilion (`42`)** จำกัดพื้นที่ใช้งาน ≤ 3% ของหน้าจอ (focus ring, active progress rail, primary CTA accent, active indicator)

**Light Mode — "Workshop Paper" (`:root`):**

| Token | Value | บทบาท |
| --- | --- | --- |
| `--color-paper` | `oklch(96.5% 0.008 82)` | พื้นหลังหลัก |
| `--color-paper-2` | `oklch(93.5% 0.010 80)` | พื้นหลังแถบคำสั่ง / status bar / hover row |
| `--color-paper-3` | `oklch(90.5% 0.011 80)` | พื้นหลัง control ที่ถูกกดหรือ active |
| `--color-rule` | `oklch(82% 0.010 80)` | เส้นแบ่ง `1px` ทุกจุด |
| `--color-neutral` | `oklch(55% 0.008 78)` | ไอคอนรอง / placeholder |
| `--color-muted` | `oklch(42% 0.009 75)` | label รอง / metadata (contrast >= 4.5:1) |
| `--color-ink` | `oklch(19% 0.010 68)` | ตัวหนังสือหลัก |
| `--color-accent` | `oklch(58% 0.19 42)` | Signal vermilion (primary CTA / active bar) |
| `--color-accent-hover` | `oklch(52% 0.19 42)` | Hover ของ primary CTA |
| `--color-focus` | `oklch(55% 0.19 42)` | Focus ring (`2px solid`) |
| `--color-ok` | `oklch(50% 0.14 148)` | สถานะสำเร็จ (จับคู่ไอคอนเสมอ) |
| `--color-warn` | `oklch(58% 0.15 72)` | แจ้งเตือนอัปเดต / ขาด sidecar (จับคู่ไอคอนเสมอ) |
| `--color-err` | `oklch(52% 0.18 28)` | ข้อผิดพลาด (จับคู่ไอคอนเสมอ) |

**Dark Mode — "Studio Rack" (`[data-theme="dark"]`):**

| Token | Value | บทบาท |
| --- | --- | --- |
| `--color-paper` | `oklch(15% 0.008 72)` | พื้นหลังหลัก (ไม่ใช้ `#000`) |
| `--color-paper-2` | `oklch(18.5% 0.009 72)` | พื้นหลังยกระดับ (+3.5% lightness) |
| `--color-paper-3` | `oklch(22% 0.010 72)` | Active / hover surface |
| `--color-rule` | `oklch(29% 0.009 72)` | เส้นแบ่ง `1px` |
| `--color-neutral` | `oklch(58% 0.008 74)` | ไอคอนรอง |
| `--color-muted` | `oklch(72% 0.007 76)` | label รอง / metadata |
| `--color-ink` | `oklch(93% 0.006 80)` | ตัวหนังสือหลัก (weight ลดจาก `400 → 350`) |
| `--color-accent` | `oklch(67% 0.17 42)` | ลด chroma เล็กน้อย + เพิ่ม lightness |
| `--color-accent-hover` | `oklch(72% 0.17 42)` | Hover |
| `--color-focus` | `oklch(69% 0.17 42)` | Focus ring |
| `--color-ok` | `oklch(68% 0.13 148)` | สถานะสำเร็จ |
| `--color-warn` | `oklch(74% 0.14 76)` | แจ้งเตือน |
| `--color-err` | `oklch(66% 0.17 28)` | ข้อผิดพลาด |

*(หมายเหตุ: Theme `auto` จะอ่าน `prefers-color-scheme` ของระบบแล้วสลับระหว่าง `:root` กับ `[data-theme="dark"]`)*

### 7.2 Typography (2+1 Rule — Local `.woff2` Assets)
* `--font-display`: `"Space Grotesk", "IBM Plex Sans Thai", sans-serif` (roman upright เท่านั้น, letter-spacing `-0.02em`)
* `--font-body`: `"IBM Plex Sans Thai", sans-serif` (weight `400` ใน light, `350` ใน dark, line-height `1.55`)
* `--font-mono`: `"JetBrains Mono", monospace` *(Outlier rule: จำกัดเฉพาะ **2 บทบาท** คือ Wordmark และตัวเลข Telemetry เช่น ความเร็ว, ขนาด, เวลา, เวอร์ชัน พร้อม `font-variant-numeric: tabular-nums`)*

### 7.3 Wireframe & Layout 3 โซน

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ [ ufd ]  [ วางลิงก์วิดีโอหรือเพลย์ลิสต์...          ] [วาง] [×]  [Simple|Adv]│  Zone 1: Command Strip (52px)
├────────────────────────────────────┬───────────────────────────────────────┤
│  INTAKE INSPECTOR                  │  TRANSFER QUEUE  (2 active)  [ล้างจบ] │
│  ┌──────────────────────────────┐  │  ───────────────────────────────────  │
│  │  16:9 Thumbnail     [04:12]  │  │  ▶ ชื่อวิดีโอตัวอย่าง...      62%     │
│  └──────────────────────────────┘  │  ▓▓▓▓▓▓▓▓▓▓▓░░░░░░░                   │
│  YOUTUBE · ชื่อช่อง                 │  MP4 1080p · 45.2 / 72.8 MB · 6.4 MB/s│
│  ชื่อวิดีโอเต็มอ่านง่าย 2 บรรทัด      │                              [ยกเลิก] │
│  ────────────────────────────────  │  ───────────────────────────────────  │
│  Simple: [Best MP4] [720p] [Audio] │  ✕ คลิปที่โหลดไม่ได้ (Extractor)       │
│  [        ดาวน์โหลด MP4         ]  │  [อัปเดต yt-dlp แล้วลองใหม่]   [ลบ]   │
│                                    │  ───────────────────────────────────  │
│  (Advanced: Stream Matrix /        │  ✓ ชื่อคลิปที่เสร็จแล้ว      48.1 MB   │
│   Playlist Picker / Subs / Cookies │              [เปิดโฟลเดอร์] [เปิดไฟล์] │
│   / Output Template / Custom Args) │                                       │  Zone 2: Split Workbench (flex-1)
├────────────────────────────────────┴───────────────────────────────────────┤
│ ● yt-dlp 2026.12 [stable] · ffmpeg ok · deno ok │ → Downloads │ ☀/☾ [⚙]   │  Zone 3: Status Bar (28px)
└────────────────────────────────────────────────────────────────────────────┘
```

* **Zone 1 — Top Command Strip:**
  * ช่องวาง URL เต็มความกว้าง พร้อมกด `Ctrl+V` (หรือคลิกปุ่มวาง) เพื่อดึงข้อมูลทันที
  * สวิตช์ `[Simple | Advanced]` ที่คงค่าล่าสุดไว้ใน `config.toml`
* **Zone 2 — Split Workbench:**
  * **ซ้าย — Intake Inspector:**
    * *Empty state:* ข้อความสั้นๆ บอกคีย์ลัด (`Ctrl+V` เพื่อวางและดึงข้อมูลทันที) ไม่ใส่ภาพประกอบ slop
    * *Simple Mode (ค่าเริ่มต้น):* 3 ปุ่ม preset (`Best MP4`, `1080p/720p`, `Audio M4A/MP3`) + ปุ่ม Download หลัก 1 ปุ่ม (สำหรับ playlist: ปุ่ม `โหลดทั้งหมด (N)` + ลิงก์เปิดเลือกทีละคลิป)
    * *Advanced Mode:* ตาราง Stream Matrix (Resolution, VCodec/ACodec, Bitrate, Est. Size แบบ `tabular-nums`, Container), Playlist checklist พร้อม search/select-all, ตัวเลือก Subtitles, Browser Cookies, Filename template, Custom `yt-dlp` args
  * **ขวา — Transfer Queue & History:**
    * แถวคั่นด้วยเส้น hairline `1px` แทนกล่องการ์ดซ้อน
    * แถบความคืบหน้าบางคม `3px`
    * ปุ่มคำสั่งตามสถานะ (`ยกเลิก` / `ลองใหม่` / `เปิดโฟลเดอร์` / `เปิดไฟล์` / `ลบออก`)
    * แถบฟื้นฟูอัตโนมัติในแถวที่มีปัญหา `ExtractorBroken` หรือ `AuthRequired`
* **Zone 3 — Bottom Instrument Status Bar (28px):**
  * แสดงสถานะจริงของเครื่องมือทั้ง 3 ตัว (`yt-dlp` version + channel, `ffmpeg`, `deno`) พร้อมจุดสีอำพันเมื่อมีอัปเดต — **คลิกเพื่อเปิด Tool Manager Drawer**
  * ปุ่มลัดเปลี่ยนโฟลเดอร์ปลายทาง, สลับธีม (`Auto / Light / Dark`), และเปิด Settings Drawer

### 7.4 Tool Manager Drawer & Settings Drawer
เปิดเป็น **slide-over drawer** ด้านขวา (ไม่เด้ง popup แยกหน้าต่างแบบเดิม):
* **Tool Manager Drawer:** ส่วนบนสุดแสดง **App Version & Self-Update** (`use-full-downloader v3.x` พร้อมปุ่ม "อัปเดตและรีสตาร์ทแอป" เมื่อพบ signed release ใหม่จาก `tauri-plugin-updater`); ถัดลงมาคือรายการ `yt-dlp`, `ffmpeg/ffprobe`, `deno` (และสถานะ `node` หากใช้เป็น fallback) แสดงแหล่งที่มา (`managed` / `system PATH` / `custom`), เวอร์ชัน, เวลาเช็คล่าสุด, ปุ่ม `ตรวจหาอัปเดต`, ปุ่ม `อัปเดต`, สลับ `Stable / Nightly` (สำหรับ `yt-dlp`), ปุ่ม `Rollback` หากมีไฟล์ `.prev.exe`, และปุ่มระบุ path เอง
* **Settings Drawer:** โฟลเดอร์ปลายทาง, จำนวนดาวน์โหลดพร้อมกัน (`1–4`), Default Preset, Browser Cookies / `cookies.txt`, Filename Template, Theme (`Auto / Light / Dark`), Custom `yt-dlp` args (แสดงเฉพาะหรือจัดหมวด Advanced)

### 7.5 Interaction & Accessibility Discipline
* ทุก interactive control ต้องมีครบ **8 สถานะ:** `default`, `hover`, `:focus-visible`, `:active`, `disabled`, `loading`, `error`, `success`
* **Keyboard shortcuts:** `Ctrl+V` (วาง + fetch เมื่อ focus ไม่ได้อยู่ใน input อื่น), `Enter` (fetch หรือกด download ตามบริบท), `Esc` (ปิด drawer / clear focus), `Ctrl+,` (เปิด Settings Drawer)
* **ขนาดหน้าต่างขั้นต่ำ:** `880 × 600` (ปรับสัดส่วนคอลัมน์ gracefully เมื่อแคบลง และใช้ `overflow-x: clip` ป้องกัน scroll แนวนอน)
* **Reduced Motion:** เคารพ `prefers-reduced-motion: reduce` (animation สั้น 120–180ms ไม่มี bounce/overshoot)
* **Contrast:** ผ่าน WCAG 2.1 AA >= 4.5:1 สำหรับข้อความปกติ และ >= 3:1 สำหรับเส้นขอบ UI; ทุกสถานะสีต้องมีไอคอนหรือข้อความกำกับควบคู่เสมอ

---

## 8. Testing & Verification Strategy

### Backend (`cargo test`)
* **Golden JSON Fixtures (`ytdlp/adapter.rs`):** ทดสอบไฟล์ JSON ตัวอย่างจริงหลายเคส — วิดีโอเดี่ยว, flat playlist, มี `null` / field หาย, และมี field แปลกใหม่เพิ่มเข้ามา
* **Progress & Output Parser (`ytdlp/protocol.rs`):** ทดสอบทุกกรณีของ `UFD_PROG|`, `UFD_PP|`, `UFD_FILE|` รวมถึงค่า `"NA"`, float/int, และชื่อไฟล์ภาษาไทย/อักขระพิเศษ
* **Error Classifier (`ytdlp/errors.rs`):** ทดสอบข้อความ error ของทั้ง 8 `ErrorKind`
* **Tool Updater (`tools/updater.rs`):** ทดสอบบน `tempfile::TempDir` — SHA-256 ตรง/ไม่ตรง, atomic swap `.exe` → `.prev.exe`, และ auto-rollback
* **Config Persistence (`config.rs`):** ทดสอบ round-trip TOML, default fallback เมื่อไฟล์หายหรือเสีย, และ atomic save

### Frontend & Integration Checks
* `svelte-check` + TypeScript strict check
* `vite build` และ `tauri build` (ตรวจขนาดตัวติดตั้งและเวลาเปิดแอปจริง)
* **Visual & Thai Rendering QA:** ตรวจ light/dark mode, สระและวรรณยุกต์ภาษาไทยไม่ขาด/ซ้อน, contrast, keyboard navigation, การย่อหน้าต่างที่ `880×600`, และการปิดแอปขณะดาวน์โหลดเพื่อยืนยันว่าไม่มี `yt-dlp.exe`/`ffmpeg.exe` ค้างใน Task Manager

---

## 9. Left to the Builder & Planner Calls

### Left to the Builder (ตัดสินใจตอน implement ได้เลย)
* การแยกย่อย Svelte 5 runes stores (`src/lib/stores/*`)
* เวอร์ชันย่อยของ Rust crates (`tokio`, `reqwest`, `serde`, `toml`, `sha2`, `directories`, `windows-sys`)
* ชุดไอคอน SVG เส้นบาง 1.5px stroke (แนะนำสไตล์โมโนโครมคมกริบ ไม่ใช้อีโมจิ)
* รูปแบบ installer ของ Tauri v2 บน Windows (NSIS เป็นค่าเริ่มต้นที่ไฟล์เล็กและติดตั้งแบบ per-user ไม่ต้อง Admin)

### Planner Calls (ให้ผู้ใช้ตรวจสอบขณะอ่าน)
1. **ตำแหน่งโปรเจค v3:** *(User override)* รื้อ Python v2 (เก็บที่ git tag `v2-python-archive`) แล้ว scaffold Tauri v2 ที่ repo root โดยตรง (`package.json`, `src/`, `src-tauri/`)
2. **Frontend Framework:** ใช้ **Svelte 5 + TypeScript + Pure CSS** (ไม่ใช้ React/Tailwind) เพื่อลดขนาด bundle และ RAM ให้ต่ำที่สุด
3. **On-Demand Sidecar Download:** ไม่มัด `ffmpeg.exe` 157 MB ลงตัวติดตั้ง แต่ให้ First-Run Setup ดาวน์โหลด `yt-dlp`, `ffmpeg/ffprobe`, `deno` ลง `%LOCALAPPDATA%\use-full-downloader\bin\` (หรือใช้ตัวที่มีใน `PATH` อยู่แล้ว)
4. **JS Runtime Dual Support:** รองรับทั้ง `deno` และ `node` ที่มีอยู่บนเครื่อง (`deno` preferred, fallback `node`) — จะโหลด `deno` เฉพาะเมื่อไม่พบทั้งคู่หรือผู้ใช้กดติดตั้งเองใน Tool Manager
5. **FFmpeg Integrity Check:** ดึง `ffmpeg` + `ffprobe` จาก BtbN `win64-gpl`; หาก release มี checksum/digest จาก GitHub API ให้ตรวจเข้มงวด ถ้าไม่มีให้ตรวจขนาดไฟล์ + smoke test `-version` และแสดงสถานะอย่างโปร่งใส
6. **Simple Mode MP4 Policy:** ใช้ `-S vcodec:h264,ext:mp4:m4a --merge-output-format mp4` สำหรับ `Best Video (MP4)` เพื่อให้ไฟล์เปิดเล่นได้ทุกอุปกรณ์/ทุกแอป และเพิ่มตัวเลือก `Best Quality (MKV)` สำหรับ VP9/AV1 ความชัดสูงสุด
7. **Cookies Support:** รองรับทั้ง `--cookies-from-browser` และไฟล์ `cookies.txt` (`--cookies <path>`) พร้อม `CookieAccessError` เพื่อแก้ปัญหา App-Bound Encryption บน Chrome/Edge บน Windows
8. **Playlist Defaults:** ลิงก์ผสม (`watch?v=...&list=...`) ดึงวิดีโอเดี่ยวก่อนพร้อมปุ่มสลับเป็นทั้ง Playlist; โหลด Playlist ลงโฟลเดอร์ย่อย `%(playlist_title)s/` โดยใช้ format เดียวกันทั้งชุด
9. **Localization:** UI เริ่มต้นเป็นภาษาไทยเป็นหลัก แต่แยก structured `ErrorKind` จาก Rust เพื่อให้เพิ่มการสลับภาษา TH/EN ได้ง่ายในอนาคต
10. **Thumbnail Cache:** จำกัด disk cache ภาพ thumbnail ที่ 50 MB (LRU eviction)

### Resolved Decisions (ยืนยันโดยผู้ใช้แล้ว)
1. **Queue/History Persistence:** เก็บคิวและประวัติใน **memory เฉพาะรอบที่เปิดแอป** (ปิดแอปแล้วล้าง ไม่สร้าง DB ประวัติลงดิสก์)
2. **Window-Close Lifecycle:** เมื่อกดปิดหน้าต่างขณะยังมีงานกำลังดาวน์โหลด ให้ **พับลง System Tray** เพื่อให้โหลดต่อเบื้องหลัง (ออกจริงผ่านเมนู Tray "ออกจากโปรแกรม" ซึ่งจะยกเลิกงานและฆ่า process ลูกผ่าน Windows Job Object ทันที)
3. **App Self-Update:** รวมระบบอัปเดตตัวแอป Tauri เองอัตโนมัติใน v3 ผ่าน **`tauri-plugin-updater` + signed GitHub Releases** (`latest.json` + minisign public key)
