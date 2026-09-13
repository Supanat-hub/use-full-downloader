"""
build.py — Build automation script for use-full-downloader
สร้าง Windows .exe installer ด้วย PyInstaller + Inno Setup

วิธีใช้:
    python build.py              # build ทุกขั้นตอน
    python build.py --no-inno   # แค่ PyInstaller (ไม่ต้องมี Inno Setup)
    python build.py --download-ffmpeg  # ดาวน์โหลด ffmpeg ก่อน build
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path
import urllib.request

# Windows terminal อาจเป็น cp874 — บังคับ utf-8
if sys.platform == "win32":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")

# ---------------------------------------------------------------------------
# Config
# ---------------------------------------------------------------------------

ROOT = Path(__file__).parent
DIST_DIR = ROOT / "dist"
BUILD_DIR = ROOT / "build"
FFMPEG_DIR = ROOT / "vendor" / "ffmpeg"
FFMPEG_EXE = FFMPEG_DIR / "ffmpeg.exe"
APP_NAME = "use-full-downloader"
APP_VERSION = "2.0.0"

# ffmpeg Windows build จาก BtbN (essentials build, smaller size ~30MB)
FFMPEG_URL = (
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/"
    "ffmpeg-master-latest-win64-gpl.zip"
)

# Inno Setup compiler (default install path)
INNO_PATHS = [
    r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    r"C:\Program Files\Inno Setup 6\ISCC.exe",
    r"C:\Program Files (x86)\Inno Setup 5\ISCC.exe",
]


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def run(cmd: list[str], **kwargs) -> int:
    print(f"\n▶  {' '.join(str(c) for c in cmd)}")
    result = subprocess.run(cmd, **kwargs)
    if result.returncode != 0:
        print(f"❌  Command failed with code {result.returncode}")
        sys.exit(result.returncode)
    return result.returncode


def find_inno() -> Path | None:
    for p in INNO_PATHS:
        if Path(p).exists():
            return Path(p)
    found = shutil.which("ISCC")
    return Path(found) if found else None


# ---------------------------------------------------------------------------
# Steps
# ---------------------------------------------------------------------------

def step_download_ffmpeg() -> None:
    """ดาวน์โหลด ffmpeg Windows binary ถ้ายังไม่มี"""
    if FFMPEG_EXE.exists():
        print(f"✅  ffmpeg พบแล้วที่ {FFMPEG_EXE}")
        return

    FFMPEG_DIR.mkdir(parents=True, exist_ok=True)
    zip_path = FFMPEG_DIR / "ffmpeg.zip"

    print(f"⬇️   กำลังดาวน์โหลด ffmpeg จาก BtbN…\n    {FFMPEG_URL}")

    def _progress(block_num, block_size, total_size):
        downloaded = block_num * block_size
        if total_size > 0:
            pct = min(downloaded / total_size * 100, 100)
            bar = "█" * int(pct / 5) + "░" * (20 - int(pct / 5))
            print(f"\r    [{bar}] {pct:.1f}%", end="", flush=True)

    urllib.request.urlretrieve(FFMPEG_URL, zip_path, _progress)
    print("\n✅  ดาวน์โหลดเสร็จ กำลังแตกไฟล์…")

    with zipfile.ZipFile(zip_path, "r") as zf:
        # ค้นหา ffmpeg.exe ภายใน zip
        for member in zf.namelist():
            if member.endswith("bin/ffmpeg.exe"):
                # แตกเฉพาะ ffmpeg.exe
                with zf.open(member) as src, open(FFMPEG_EXE, "wb") as dst:
                    dst.write(src.read())
                print(f"✅  แตก ffmpeg.exe → {FFMPEG_EXE}")
                break

    zip_path.unlink()  # ลบ zip ทิ้ง

    if not FFMPEG_EXE.exists():
        print("❌  ไม่พบ ffmpeg.exe ในไฟล์ zip")
        sys.exit(1)


def step_pyinstaller() -> None:
    """รัน PyInstaller ด้วย build.spec"""
    spec = ROOT / "build.spec"
    if not spec.exists():
        print(f"❌  ไม่พบ {spec}")
        sys.exit(1)

    # ล้าง dist เก่า
    app_dist = DIST_DIR / APP_NAME
    if app_dist.exists():
        shutil.rmtree(app_dist)

    print(f"\n▶  python -m PyInstaller build.spec --noconfirm")
    result = subprocess.run(
        [sys.executable, "-m", "PyInstaller", str(spec), "--noconfirm"]
    )
    # PyInstaller อาจคืน exit code != 0 จาก post-build warnings (ไม่ใช่ error จริง)
    # ตรวจสอบ exe จริงแทน
    exe = app_dist / f"{APP_NAME}.exe"
    if not exe.exists():
        print(f"❌  Build failed — ไม่พบ {exe} (PyInstaller exit code: {result.returncode})")
        sys.exit(1)
    print(f"\n✅  PyInstaller เสร็จ → {app_dist}  ({exe.stat().st_size / 1024 / 1024:.1f} MB)")



def step_inno(inno_exe: Path) -> None:
    """รัน Inno Setup compiler"""
    iss = ROOT / "installer" / "setup.iss"
    if not iss.exists():
        print(f"❌  ไม่พบ {iss}")
        sys.exit(1)

    run([str(inno_exe), str(iss)])
    output = ROOT / "installer" / "Output"
    installers = list(output.glob("*.exe"))
    if installers:
        print(f"\n✅  Installer พร้อมแล้ว: {installers[0]}")
    else:
        print("⚠️   ไม่พบ installer output")


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-inno", action="store_true", help="ข้าม Inno Setup step")
    parser.add_argument("--download-ffmpeg", action="store_true", help="บังคับดาวน์โหลด ffmpeg ใหม่")
    args = parser.parse_args()

    print(f"\n{'='*55}")
    print(f"  use-full-downloader v{APP_VERSION} — Build Script")
    print(f"{'='*55}\n")

    # Step 1: ffmpeg
    if args.download_ffmpeg and FFMPEG_EXE.exists():
        FFMPEG_EXE.unlink()
    step_download_ffmpeg()

    # Step 2: PyInstaller
    try:
        import PyInstaller  # noqa: F401
    except ImportError:
        print("⚙️   ติดตั้ง PyInstaller…")
        run([sys.executable, "-m", "pip", "install", "pyinstaller"])

    step_pyinstaller()

    # Step 3: Inno Setup (optional)
    if not args.no_inno:
        inno = find_inno()
        if inno:
            step_inno(inno)
        else:
            print(
                "\n⚠️   ไม่พบ Inno Setup 6 — ข้าม installer step\n"
                "   ดาวน์โหลดได้ที่: https://jrsoftware.org/isdl.php\n"
                f"   แล้วรัน: python build.py"
            )
    else:
        print("\nℹ️   ข้าม Inno Setup ตาม --no-inno flag")

    print(f"\n{'='*55}")
    print("  Build เสร็จสมบูรณ์!")
    print(f"{'='*55}\n")


if __name__ == "__main__":
    main()
