# build.spec — PyInstaller spec file for use-full-downloader
# รัน: python build.py   หรือ   pyinstaller build.spec
# ---------------------------------------------------------------------------

import sys
from pathlib import Path

ROOT = Path(SPEC).parent  # SPEC คือ built-in var ของ PyInstaller
FFMPEG_EXE = ROOT / "vendor" / "ffmpeg" / "ffmpeg.exe"

# ---------------------------------------------------------------------------
# Analysis — ค้นหา imports และ hidden imports
# ---------------------------------------------------------------------------

a = Analysis(
    [str(ROOT / "main.py")],
    pathex=[str(ROOT)],
    binaries=(
        [(str(FFMPEG_EXE), ".")] if FFMPEG_EXE.exists() else []
    ),
    datas=[
        # รวม assets ทั้งหมด
        (str(ROOT / "assets"), "assets"),
        # ต้องรวม customtkinter themes ด้วย (ค้นหา path อัตโนมัติ)
        (__import__("customtkinter").__path__[0], "customtkinter"),
    ],
    hiddenimports=[
        # yt-dlp extractors (import แบบ dynamic)
        "yt_dlp.extractor",
        "yt_dlp.extractor.youtube",
        "yt_dlp.extractor.tiktok",
        "yt_dlp.extractor.twitter",
        "yt_dlp.extractor.instagram",
        "yt_dlp.extractor.facebook",
        "yt_dlp.extractor.vimeo",
        "yt_dlp.extractor.soundcloud",
        "yt_dlp.extractor.twitch",
        "yt_dlp.extractor.reddit",
        "yt_dlp.extractor.dailymotion",
        # PIL plugins
        "PIL._tkinter_finder",
        "PIL.ImageDraw",
        "PIL.ImageFont",
        # tkinter
        "tkinter",
        "tkinter.filedialog",
        "_tkinter",
    ],
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=["matplotlib", "numpy", "scipy", "pandas"],  # ลด size
    noarchive=False,
    optimize=1,
)

# ลบ binaries ที่เป็น None (กรณี ffmpeg ไม่มี)
a.binaries = [b for b in a.binaries if b is not None]

# ---------------------------------------------------------------------------
# PYZ — compiled python modules
# ---------------------------------------------------------------------------

pyz = PYZ(a.pure)

# ---------------------------------------------------------------------------
# EXE — one-dir build (เร็วกว่า one-file, UX ดีกว่า)
# ---------------------------------------------------------------------------

exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="use-full-downloader",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=True,          # บีบอัด binary (ต้องมี UPX)
    console=False,     # ไม่แสดง console window
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
    icon=str(ROOT / "assets" / "icon.ico") if (ROOT / "assets" / "icon.ico").exists() else None,
    version_file=str(ROOT / "installer" / "version_info.txt") if (ROOT / "installer" / "version_info.txt").exists() else None,
)

# ---------------------------------------------------------------------------
# COLLECT — รวม files ลง dist/use-full-downloader/
# ---------------------------------------------------------------------------

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=True,
    upx_exclude=[],
    name="use-full-downloader",
)
