"""
core/utils.py — ฟังก์ชันอรรถประโยชน์ทั่วไป
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


# ---------------------------------------------------------------------------
# Filename helpers
# ---------------------------------------------------------------------------

def sanitize_filename(name: str, max_length: int = 120) -> str:
    """ลบอักขระต้องห้าม, ตัดช่องว่างหน้า-ท้าย และจำกัดความยาวชื่อไฟล์"""
    if not isinstance(name, str):
        name = str(name)
    # ลบอักขระต้องห้ามบน Windows/Linux
    name = re.sub(r'[\\/*?:"<>|]', "", name)
    # แทน newline / tab ด้วยช่องว่าง
    name = re.sub(r'[\r\n\t]+', " ", name)
    # collapse whitespace
    name = re.sub(r'\s{2,}', " ", name)
    # ตัดช่องว่างและ '.' หน้า-ท้าย (Windows ไม่ชอบ)
    name = name.strip().strip(".")
    # จำกัดความยาว (bytes-safe สำหรับ Unicode)
    encoded = name.encode("utf-8")
    if len(encoded) > max_length:
        # ตัดแบบ utf-8-safe
        name = encoded[:max_length].decode("utf-8", errors="ignore").strip()
    return name or "download"


# ---------------------------------------------------------------------------
# Speed / size formatting
# ---------------------------------------------------------------------------

_UNITS = ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"]


def fmt_speed(speed: float | None) -> str:
    """แปลงตัวเลข speed (bytes/s) เป็น string ที่อ่านได้ เช่น '3.5 MB/s'"""
    if speed is None or speed < 0:
        return "—"
    for unit in _UNITS:
        if speed < 1024.0:
            return f"{speed:.1f} {unit}"
        speed /= 1024.0
    return f"{speed:.1f} PB/s"


def fmt_size(size_bytes: int | None) -> str:
    """แปลง bytes เป็น string ที่อ่านได้ เช่น '145.3 MB'"""
    if size_bytes is None or size_bytes <= 0:
        return "—"
    units = ["B", "KB", "MB", "GB", "TB"]
    size = float(size_bytes)
    for unit in units:
        if size < 1024.0:
            return f"{size:.1f} {unit}"
        size /= 1024.0
    return f"{size:.1f} PB"


def fmt_duration(seconds: int | None) -> str:
    """แปลงวินาทีเป็น mm:ss หรือ hh:mm:ss"""
    if not seconds:
        return "—"
    h = seconds // 3600
    m = (seconds % 3600) // 60
    s = seconds % 60
    if h > 0:
        return f"{h}:{m:02d}:{s:02d}"
    return f"{m}:{s:02d}"


# ---------------------------------------------------------------------------
# ffmpeg detection
# ---------------------------------------------------------------------------

_WINDOWS_COMMON_PATHS = [
    r"C:\ffmpeg\bin\ffmpeg.exe",
    r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
    r"C:\Program Files (x86)\ffmpeg\bin\ffmpeg.exe",
]


def detect_ffmpeg() -> str | None:
    """
    ค้นหา ffmpeg binary ตาม:
    1. PyInstaller bundled path (_MEIPASS หรือ directory เดียวกับ exe)
    2. Project vendor/ffmpeg/ffmpeg.exe (สำหรับโหมด Dev)
    3. PATH (shutil.which)
    4. Windows common install paths
    คืน full path ถ้าพบ, None ถ้าไม่พบ
    """
    # 1. ตรวจสอบกรณีรันผ่าน PyInstaller bundle
    if getattr(sys, "frozen", False):
        bundle_dir = Path(getattr(sys, "_MEIPASS", Path(sys.executable).parent))
        bundled_ffmpeg = bundle_dir / "ffmpeg.exe"
        if bundled_ffmpeg.is_file():
            return str(bundled_ffmpeg)
        exe_dir_ffmpeg = Path(sys.executable).parent / "ffmpeg.exe"
        if exe_dir_ffmpeg.is_file():
            return str(exe_dir_ffmpeg)

    # 2. ค้นหาจาก PATH
    found = shutil.which("ffmpeg")
    if found:
        return found

    # 3. ตรวจสอบโฟลเดอร์ vendor/ffmpeg ในโปรเจค (สำหรับโหมด Development)
    project_root = Path(__file__).resolve().parent.parent
    vendor_ffmpeg = project_root / "vendor" / "ffmpeg" / "ffmpeg.exe"
    if os.path.isfile(str(vendor_ffmpeg)):
        return str(vendor_ffmpeg)

    # 4. Windows common install paths
    if sys.platform.startswith("win"):
        for path in _WINDOWS_COMMON_PATHS:
            if os.path.isfile(path):
                return path

    return None


def get_default_download_dir() -> Path:
    """คืน folder Downloads เริ่มต้น ตาม OS"""
    home = Path.home()
    downloads = home / "Downloads"
    downloads.mkdir(parents=True, exist_ok=True)
    return downloads


# ---------------------------------------------------------------------------
# File & Folder Launchers
# ---------------------------------------------------------------------------

def open_file(path: Path | str) -> bool:
    """เปิดไฟล์ด้วยโปรแกรมเริ่มต้นของระบบ"""
    try:
        p = Path(path).resolve()
        if not p.is_file():
            return False
        if sys.platform.startswith("win"):
            os.startfile(str(p))
        elif sys.platform == "darwin":
            subprocess.run(["open", str(p)], check=False)
        else:
            subprocess.run(["xdg-open", str(p)], check=False)
        return True
    except Exception:
        return False


def open_folder(path: Path | str) -> bool:
    """เปิดโฟลเดอร์ใน File Explorer พร้อมไฮไลต์ไฟล์ (ถ้ามีไฟล์)"""
    try:
        p = Path(path).resolve()
        if sys.platform.startswith("win"):
            if p.is_file():
                # ไฮไลต์ไฟล์ใน Windows Explorer
                subprocess.Popen(f'explorer /select,"{p}"')
            elif p.is_dir():
                os.startfile(str(p))
            else:
                return False
        elif sys.platform == "darwin":
            if p.is_file():
                subprocess.run(["open", "-R", str(p)], check=False)
            elif p.is_dir():
                subprocess.run(["open", str(p)], check=False)
        else:
            folder = p.parent if p.is_file() else p
            subprocess.run(["xdg-open", str(folder)], check=False)
        return True
    except Exception:
        return False


