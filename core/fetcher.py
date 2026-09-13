"""
core/fetcher.py — ดึงข้อมูล metadata และ formats จาก URL ผ่าน yt-dlp
"""
from __future__ import annotations

import threading
from dataclasses import dataclass, field
from typing import Any, Callable


# ---------------------------------------------------------------------------
# Data classes
# ---------------------------------------------------------------------------

@dataclass
class FormatOption:
    """ตัวเลือก format หนึ่งรายการที่ดึงมาจาก yt-dlp"""
    format_id: str
    label: str           # ชื่อที่แสดงใน UI เช่น "mp4 – 1080p" หรือ "m4a – audio"
    ext: str
    is_audio_only: bool
    height: int | None   # None สำหรับ audio-only
    filesize: int | None # bytes, None ถ้าไม่ทราบ
    vcodec: str | None
    acodec: str | None
    tbr: float | None    # total bitrate (kbps)
    abr: float | None    # audio bitrate (kbps)

    @property
    def resolution_label(self) -> str:
        if self.height:
            return f"{self.height}p"
        if self.abr:
            return f"{self.abr:.0f}kbps"
        return "—"

    @property
    def sort_key(self) -> tuple:
        """ใช้เรียง — สูงกว่า = ดีกว่า"""
        res = self.height or 0
        br = self.tbr or self.abr or 0
        return (res, br)


@dataclass
class MediaInfo:
    """ข้อมูล metadata ของสื่อที่ดึงมา"""
    title: str
    uploader: str
    duration: int | None       # วินาที
    thumbnail_url: str | None
    extractor: str             # เช่น 'youtube', 'tiktok'
    webpage_url: str
    is_playlist: bool
    playlist_count: int | None
    formats: list[FormatOption] = field(default_factory=list)
    entries: list["MediaInfo"] = field(default_factory=list)  # สำหรับ playlist


# ---------------------------------------------------------------------------
# Format parsing
# ---------------------------------------------------------------------------

def _parse_format_id_num(fid: str) -> int:
    """ดึงตัวเลขแรกจาก format_id เช่น '137+140' → 137"""
    import re
    match = re.match(r"(\d+)", fid)
    return int(match.group(1)) if match else -1


def parse_formats(info: dict[str, Any]) -> list[FormatOption]:
    """
    แปลง raw formats จาก yt-dlp extract_info เป็น list ของ FormatOption
    กรอง: เฉพาะ video-only, audio-only และ muxed (video+audio)
    จัดเรียง: resolution สูงสุดก่อน
    """
    raw_formats = info.get("formats", [])
    best_video: dict[tuple, FormatOption] = {}   # (height, ext) → best
    best_audio: dict[str, FormatOption] = {}     # ext → best
    best_muxed: dict[tuple, FormatOption] = {}   # (height, ext) → best

    for f in raw_formats:
        fid = f.get("format_id", "")
        ext = f.get("ext", "")
        vcodec = f.get("vcodec")
        acodec = f.get("acodec")
        height = f.get("height")
        filesize = f.get("filesize") or f.get("filesize_approx")
        tbr = f.get("tbr")
        abr = f.get("abr")

        if not fid or not ext:
            continue

        has_video = vcodec and vcodec != "none"
        has_audio = acodec and acodec != "none"

        def _make_opt(label: str, is_audio: bool) -> FormatOption:
            return FormatOption(
                format_id=fid, label=label, ext=ext,
                is_audio_only=is_audio, height=height,
                filesize=filesize, vcodec=vcodec, acodec=acodec,
                tbr=tbr, abr=abr,
            )

        if has_video and not has_audio and height:
            # video stream (จะถูกรวมกับ best audio โดย ffmpeg)
            key = (height, ext)
            opt = _make_opt(f"{ext.upper()} – {height}p", False)
            existing = best_video.get(key)
            if not existing or opt.sort_key > existing.sort_key:
                best_video[key] = opt

        elif has_audio and not has_video:
            # audio-only stream
            opt = _make_opt(f"{ext.upper()} – Audio", True)
            existing = best_audio.get(ext)
            if not existing or opt.sort_key > existing.sort_key:
                best_audio[ext] = opt

        elif has_video and has_audio and height:
            # muxed stream (video+audio combined)
            key = (height, ext)
            opt = _make_opt(f"{ext.upper()} – {height}p", False)
            existing = best_muxed.get(key)
            if not existing or opt.sort_key > existing.sort_key:
                best_muxed[key] = opt

    # รวมและเรียงลำดับ
    all_opts: list[FormatOption] = (
        list(best_muxed.values()) +
        list(best_video.values()) +
        list(best_audio.values())
    )
    all_opts.sort(key=lambda o: o.sort_key, reverse=True)
    return all_opts


# ---------------------------------------------------------------------------
# Fetcher
# ---------------------------------------------------------------------------

class Fetcher:
    """
    ดึง metadata จาก URL ใน background thread
    เรียก on_success(MediaInfo) หรือ on_error(str) เมื่อเสร็จ
    """

    def fetch(
        self,
        url: str,
        on_success: Callable[[MediaInfo], None],
        on_error: Callable[[str], None],
    ) -> threading.Thread:
        """เริ่ม background thread เพื่อดึงข้อมูล คืน thread object"""
        t = threading.Thread(target=self._run, args=(url, on_success, on_error), daemon=True)
        t.start()
        return t

    def _run(
        self,
        url: str,
        on_success: Callable[[MediaInfo], None],
        on_error: Callable[[str], None],
    ) -> None:
        try:
            from yt_dlp import YoutubeDL
        except ImportError:
            on_error("ไม่พบ yt-dlp กรุณาติดตั้งด้วย: pip install yt-dlp")
            return

        ydl_opts = {
            "quiet": True,
            "no_warnings": True,
            "skip_download": True,
            "extract_flat": False,  # ดึง format ครบ แม้เป็น playlist
        }

        try:
            with YoutubeDL(ydl_opts) as ydl:
                info = ydl.extract_info(url, download=False)
        except Exception as e:
            msg = str(e)
            if "Unsupported URL" in msg:
                on_error("URL นี้ไม่รองรับ หรือเว็บไซต์นี้ยังไม่รองรับ")
            elif "Sign in" in msg or "login" in msg.lower():
                on_error("เนื้อหานี้ต้องเข้าสู่ระบบ (Sign in)")
            elif "429" in msg:
                on_error("ถูกจำกัดคำขอ (Rate-limit) กรุณารอสักครู่แล้วลองใหม่")
            else:
                on_error(f"เกิดข้อผิดพลาด: {msg[:120]}")
            return

        if not info:
            on_error("ไม่สามารถดึงข้อมูลได้")
            return

        # Playlist
        is_playlist = info.get("_type") in ("playlist", "multi_video")
        entries_raw = info.get("entries", []) or []

        media = MediaInfo(
            title=info.get("title", "(ไม่มีชื่อ)"),
            uploader=info.get("uploader") or info.get("channel") or "—",
            duration=info.get("duration"),
            thumbnail_url=info.get("thumbnail"),
            extractor=info.get("extractor_key", info.get("extractor", "unknown")).lower(),
            webpage_url=info.get("webpage_url", url),
            is_playlist=is_playlist,
            playlist_count=info.get("playlist_count") or len(entries_raw) or None,
            formats=parse_formats(info) if not is_playlist else [],
            entries=[],
        )

        # สำหรับ playlist: ดึง entry แต่ละตัวแบบ lazy (แค่ title + url)
        if is_playlist:
            for entry in entries_raw:
                if not entry:
                    continue
                sub = MediaInfo(
                    title=entry.get("title", "(ไม่มีชื่อ)"),
                    uploader=entry.get("uploader") or "—",
                    duration=entry.get("duration"),
                    thumbnail_url=entry.get("thumbnail"),
                    extractor=entry.get("extractor_key", "").lower(),
                    webpage_url=entry.get("webpage_url") or entry.get("url", ""),
                    is_playlist=False,
                    playlist_count=None,
                    formats=[],
                )
                media.entries.append(sub)

        on_success(media)

