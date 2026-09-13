"""
core/utils.py — ฟังก์ชันอรรถประโยชน์ทั่วไป
"""
from __future__ import annotations

import os
import re
import shutil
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
    1. PATH (shutil.which)
    2. Windows common install paths
    คืน full path ถ้าพบ, None ถ้าไม่พบ
    """
    # ค้นหาจาก PATH ก่อน
    found = shutil.which("ffmpeg")
    if found:
        return found

    # Windows specific paths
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

