"""
ui/components/media_preview.py — Thumbnail + title + info + platform badge
"""
from __future__ import annotations

import io
import threading
from pathlib import Path
from typing import TYPE_CHECKING

import customtkinter as ctk
import requests
from PIL import Image

from ui import theme
from core.utils import fmt_duration

if TYPE_CHECKING:
    from core.fetcher import MediaInfo

# path ของ default thumbnail
_ASSET_DIR = Path(__file__).parent.parent.parent / "assets"
_DEFAULT_THUMB_PATH = _ASSET_DIR / "default_thumb.png"


class MediaPreview(ctk.CTkFrame):
    """
    แสดง:
    - Thumbnail (โหลดจาก URL แบบ lazy ใน thread)
    - Platform badge
    - Title
    - Uploader + Duration
    - Playlist info (ถ้ามี)
    """

    def __init__(self, master, **kwargs):
        super().__init__(
            master,
            corner_radius=theme.CORNER,
            fg_color=theme.CARD_BG,
            border_width=1,
            border_color=theme.BORDER_COL,
            **kwargs,
        )
        self._thumb_photo = None
        self._default_photo = None
        self._fetch_thread: threading.Thread | None = None
        self._build()
        self._load_default_thumb()

    # ------------------------------------------------------------------

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Thumbnail with container
        self._thumb_label = ctk.CTkLabel(self, text="", anchor="center")
        self._thumb_label.grid(row=0, column=0, pady=(14, 10), padx=14)

        # Meta & badge container
        meta_row = ctk.CTkFrame(self, fg_color="transparent")
        meta_row.grid(row=1, column=0, padx=14, pady=(0, 6), sticky="ew")
        meta_row.columnconfigure(1, weight=1)

        # Platform badge
        self._badge_label = ctk.CTkLabel(
            meta_row,
            text="",
            font=theme.FONT_TINY,
            corner_radius=6,
            fg_color="transparent",
            height=22,
        )
        self._badge_label.grid(row=0, column=0, sticky="w")

        # Title
        self._title_label = ctk.CTkLabel(
            self,
            text="รอการใส่ลิงก์เพื่อดึงข้อมูล",
            font=theme.FONT_TITLE,
            wraplength=theme.THUMB_W,
            anchor="w",
            justify="left",
            text_color=theme.TEXT_SECONDARY,
        )
        self._title_label.grid(row=2, column=0, padx=14, pady=(0, 4), sticky="ew")

        # Info (uploader + duration)
        self._info_label = ctk.CTkLabel(
            self,
            text="",
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_MUTED,
            wraplength=theme.THUMB_W,
            anchor="w",
            justify="left",
        )
        self._info_label.grid(row=3, column=0, padx=14, pady=(0, 14), sticky="ew")

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def show_loading(self) -> None:
        self._title_label.configure(text="กำลังดึงข้อมูลสื่อ...", text_color=theme.TEXT_PRIMARY)
        self._info_label.configure(text="กรุณารอสักครู่")
        self._badge_label.configure(text="", fg_color="transparent")
        self._thumb_label.configure(image=self._default_photo)

    def show_error(self, msg: str) -> None:
        self._title_label.configure(text=msg, text_color=theme.ERROR)
        self._info_label.configure(text="ไม่สามารถดึงข้อมูลจากลิงก์ที่ระบุได้")
        self._badge_label.configure(text="", fg_color="transparent")
        self._thumb_label.configure(image=self._default_photo)

    def update_info(self, media: "MediaInfo") -> None:
        """อัพเดท UI ด้วย MediaInfo (ต้องเรียกจาก main thread)"""
        # Title
        self._title_label.configure(
            text=media.title or "(ไม่มีชื่อ)",
            text_color=theme.TEXT_PRIMARY,
        )

        # Info
        duration_str = fmt_duration(media.duration)
        info_parts = []
        if media.uploader and media.uploader != "—":
            info_parts.append(f"ช่อง: {media.uploader}")
        if duration_str != "—":
            info_parts.append(f"ความยาว: {duration_str}")
        if media.is_playlist and media.playlist_count:
            info_parts.append(f"เพลย์ลิสต์: {media.playlist_count} รายการ")
        self._info_label.configure(text="  •  ".join(info_parts) if info_parts else "")

        # Platform badge
        color = theme.platform_color(media.extractor)
        name = media.extractor.replace("_", " ").title()
        self._badge_label.configure(text=f"  {name}  ", fg_color=color, text_color="white")

        # Thumbnail (async)
        if media.thumbnail_url:
            self._load_thumb_async(media.thumbnail_url)
        else:
            self._thumb_label.configure(image=self._default_photo)

    def clear(self) -> None:
        self._title_label.configure(
            text="รอการใส่ลิงก์เพื่อดึงข้อมูล",
            text_color=theme.TEXT_SECONDARY,
        )
        self._info_label.configure(text="")
        self._badge_label.configure(text="", fg_color="transparent")
        self._thumb_label.configure(image=self._default_photo)

    # ------------------------------------------------------------------
    # Thumbnail loading
    # ------------------------------------------------------------------

    def _load_default_thumb(self) -> None:
        try:
            img = Image.open(_DEFAULT_THUMB_PATH)
        except Exception:
            img = Image.new("RGB", (theme.THUMB_W, theme.THUMB_H), color=(30, 30, 46))
        self._default_photo = ctk.CTkImage(light_image=img, size=(theme.THUMB_W, theme.THUMB_H))
        self._thumb_label.configure(image=self._default_photo)

    def _load_thumb_async(self, url: str) -> None:
        def run() -> None:
            try:
                resp = requests.get(url, timeout=10)
                resp.raise_for_status()
                img = Image.open(io.BytesIO(resp.content))
                photo = ctk.CTkImage(light_image=img, size=(theme.THUMB_W, theme.THUMB_H))
                # อัพเดท UI ใน main thread
                self.after(0, lambda: self._set_thumb(photo))
            except Exception:
                pass  # ใช้ default thumb ต่อไป

        self._fetch_thread = threading.Thread(target=run, daemon=True)
        self._fetch_thread.start()

    def _set_thumb(self, photo: ctk.CTkImage) -> None:
        self._thumb_photo = photo
        self._thumb_label.configure(image=photo)
