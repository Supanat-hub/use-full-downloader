# use-full-downloader

โปรแกรมดาวน์โหลดวิดีโอและเสียงจากกว่า **1,000+ แพลตฟอร์ม** — YouTube, TikTok, Twitter, Instagram และอื่น ๆ  
UI ทันสมัย, มี ffmpeg ในตัว, รองรับ playlist

---

## 📦 ดาวน์โหลดสำหรับผู้ใช้ทั่วไป

ดาวน์โหลด **`use-full-downloader-vX.X.X-setup.exe`** จาก [Releases](https://github.com/Supanat-hub/use-full-downloader/releases)

> ไม่ต้องติดตั้ง Python, ไม่ต้องติดตั้ง ffmpeg — พร้อมใช้ทันที

---

## 🛠️ สำหรับ Developer — รันจาก Source

### Prerequisites
- Python 3.11+
- (แนะนำ) ffmpeg อยู่ใน PATH หรือตั้งค่าใน ⚙️ Settings

```bash
# clone
git clone https://github.com/Supanat-hub/use-full-downloader
cd use-full-downloader

# ติดตั้ง dependencies
pip install -r requirements.txt

# รัน
python main.py

# รัน tests
python -m pytest tests/ -v
```

---

## 🏗️ Build Installer (สำหรับ Developer)

### ขั้นตอน

1. **ติดตั้ง Inno Setup 6** (สำหรับ Windows installer)  
   ดาวน์โหลดจาก: https://jrsoftware.org/isdl.php

2. **รัน build script**

```bash
# Build ครบทุกขั้นตอน (ดาวน์โหลด ffmpeg + PyInstaller + Inno Setup)
python build.py --download-ffmpeg

# แค่ PyInstaller (ไม่ต้องมี Inno Setup)
python build.py --no-inno

# ดาวน์โหลด ffmpeg ใหม่ + build ทั้งหมด
python build.py --download-ffmpeg
```

3. **ผลลัพธ์**

| ไฟล์ | คำอธิบาย |
|---|---|
| `dist/use-full-downloader/` | App folder จาก PyInstaller |
| `dist/use-full-downloader/use-full-downloader.exe` | Main executable |
| `installer/Output/use-full-downloader-vX.X.X-setup.exe` | Windows Installer |

### สิ่งที่รวมใน installer
- ✅ Python runtime (bundled โดย PyInstaller)  
- ✅ yt-dlp + dependencies ทั้งหมด  
- ✅ ffmpeg.exe (ดาวน์โหลดจาก BtbN/FFmpeg-Builds)  
- ✅ customtkinter + Pillow  
- ✅ Start Menu shortcut  
- ✅ Uninstaller  

---

## 📋 แพลตฟอร์มที่รองรับ (ตัวอย่าง)

| กลุ่ม | แพลตฟอร์ม |
|---|---|
| Video | YouTube, Vimeo, Dailymotion, Twitch VOD |
| Social | TikTok, Twitter/X, Instagram, Facebook, Reddit |
| Music | SoundCloud, Bandcamp |
| News | BBC iPlayer, CNN, NHK |

> yt-dlp รองรับ **1,000+ sites** — ดูรายการทั้งหมดที่ [yt-dlp supported sites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md)

---

## 📁 โครงสร้างโปรเจค

```
use-full-downloader/
├── main.py              # Entry point
├── build.py             # Build automation
├── build.spec           # PyInstaller config
├── requirements.txt
├── assets/              # Icons, default thumbnail
├── core/
│   ├── utils.py         # Utilities
│   ├── fetcher.py       # yt-dlp metadata fetcher
│   └── downloader.py    # Download queue & jobs
├── ui/
│   ├── theme.py
│   ├── app.py           # Main window
│   └── components/      # URLBar, MediaPreview, FormatSelector, ...
├── installer/
│   └── setup.iss        # Inno Setup script
└── tests/               # 52 unit tests
```

---

## 📄 License

MIT

