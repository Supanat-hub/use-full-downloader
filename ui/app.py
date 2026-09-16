"""
ui/app.py — Root application window and main layout
"""
from __future__ import annotations

import sys
from pathlib import Path
from typing import TYPE_CHECKING

import customtkinter as ctk

from ui import theme
from ui.components.url_bar import URLBar
from ui.components.media_preview import MediaPreview
from ui.components.format_selector import FormatSelector
from ui.components.download_queue import DownloadQueuePanel
from ui.components.settings_panel import SettingsPanel
from core.fetcher import Fetcher, MediaInfo
from core.downloader import DownloadQueue, DownloadJob, JobStatus
from core.utils import detect_ffmpeg, get_default_download_dir


class App(ctk.CTk):
    """
    Main application window

    Layout:
    ┌─────────────────────────────────────────────┐
    │  [URL bar: Input + Paste + Clear]   [⚙]     │
    ├───────────────────┬─────────────────────────┤
    │  MediaPreview     │  FormatSelector         │
    │  (thumbnail +     │  (Video/Audio tabs      │
    │   title + meta)   │   + dynamic download)   │
    ├───────────────────┴─────────────────────────┤
    │  DownloadQueuePanel (with clear finished)   │
    └─────────────────────────────────────────────┘
    """

    MIN_W = 980
    MIN_H = 680

    def __init__(self, initial_url: str | None = None):
        super().__init__()

        ctk.set_default_color_theme("blue")
        ctk.set_appearance_mode("System")

        self.title("use-full-downloader")
        self.geometry(f"{self.MIN_W}x{self.MIN_H}")
        self.minsize(self.MIN_W, self.MIN_H)

        # State
        self._output_dir: Path = get_default_download_dir()
        self._current_media: MediaInfo | None = None
        self._fetcher = Fetcher()
        self._queue = DownloadQueue()
        self._setup_queue_callbacks()

        self._build_ui()

        if initial_url:
            self._url_bar.set_url(initial_url)
            self.after(200, lambda: self._on_url_changed(initial_url))

    # ------------------------------------------------------------------
    # UI Build
    # ------------------------------------------------------------------

    def _build_ui(self) -> None:
        self.configure(fg_color=theme.BG_MAIN)
        self.columnconfigure(0, weight=1)
        self.rowconfigure(1, weight=0)
        self.rowconfigure(2, weight=1)
        self.rowconfigure(3, weight=1)

        # ── Row 0: Top bar (URL bar + Settings) ─────────────────────
        top_bar = ctk.CTkFrame(self, fg_color="transparent")
        top_bar.grid(row=0, column=0, sticky="ew", padx=theme.PAD, pady=(theme.PAD, 4))
        top_bar.columnconfigure(0, weight=1)

        self._url_bar = URLBar(top_bar, on_url_changed=self._on_url_changed)
        self._url_bar.grid(row=0, column=0, sticky="ew", padx=(0, 8))

        settings_btn = ctk.CTkButton(
            top_bar,
            text="⚙",
            width=44,
            height=42,
            font=(theme.FONT_FAMILY, 17),
            fg_color=("gray85", "gray25"),
            hover_color=("gray75", "gray35"),
            text_color=theme.TEXT_PRIMARY,
            corner_radius=theme.CORNER,
            command=self._open_settings,
        )
        settings_btn.grid(row=0, column=1)

        # ── Row 1: Status indicator under URL bar ───────────────────
        self._status_lbl = ctk.CTkLabel(
            self,
            text="",
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_SECONDARY,
            anchor="w",
        )
        self._status_lbl.grid(row=1, column=0, sticky="w", padx=theme.PAD + 4, pady=(0, 4))

        # ── Row 2: Middle (Media preview + Format selector) ─────────
        mid = ctk.CTkFrame(self, fg_color="transparent")
        mid.grid(row=2, column=0, sticky="nsew", padx=theme.PAD, pady=4)
        mid.columnconfigure(0, weight=0)
        mid.columnconfigure(1, weight=1)
        mid.rowconfigure(0, weight=1)

        self._preview = MediaPreview(mid)
        self._preview.grid(row=0, column=0, sticky="nsew", padx=(0, 10))

        self._format_sel = FormatSelector(mid, on_download=self._on_download_requested)
        self._format_sel.grid(row=0, column=1, sticky="nsew")

        # ── Row 3: Bottom (Download queue with clear button) ─────────
        self._dl_queue_panel = DownloadQueuePanel(
            self,
            on_cancel_job=self._queue.cancel_job,
            on_clear_finished=self._queue.clear_finished,
        )
        self._dl_queue_panel.grid(
            row=3, column=0, sticky="nsew", padx=theme.PAD, pady=(6, theme.PAD)
        )

        # ffmpeg warning if not detected
        if not self._queue.ffmpeg_available:
            self._set_status(
                "[!] ไม่พบ ffmpeg — สามารถระบุตำแหน่งไฟล์ ffmpeg ได้ในเมนูตั้งค่า",
                color=theme.WARNING,
            )

    # ------------------------------------------------------------------
    # URL fetch flow
    # ------------------------------------------------------------------

    def _on_url_changed(self, url: str) -> None:
        if not url:
            self._preview.clear()
            self._format_sel.clear()
            self._set_status("")
            return

        self._preview.show_loading()
        self._format_sel.clear()
        self._url_bar.set_state(False)
        self._set_status("กำลังดึงข้อมูลสื่อ...")

        self._fetcher.fetch(
            url,
            on_success=self._on_fetch_success,
            on_error=self._on_fetch_error,
        )

    def _on_fetch_success(self, media: MediaInfo) -> None:
        self._current_media = media
        self.after(0, lambda: self._apply_media(media))

    def _on_fetch_error(self, msg: str) -> None:
        self.after(0, lambda: self._show_fetch_error(msg))

    def _apply_media(self, media: MediaInfo) -> None:
        self._url_bar.set_state(True)
        self._preview.update_info(media)

        if media.is_playlist:
            self._set_status(
                f"Playlist: {media.playlist_count or '?'} รายการ — กดดาวน์โหลดเพื่อเริ่มโหลดทั้งชุด"
            )
            from core.fetcher import FormatOption
            dummy = FormatOption(
                format_id="bestvideo+bestaudio/best",
                label="Best quality (playlist)",
                ext="mp4",
                is_audio_only=False,
                height=None,
                filesize=None,
                vcodec=None,
                acodec=None,
                tbr=None,
                abr=None,
            )
            self._format_sel.update_formats([dummy])
        else:
            self._format_sel.update_formats(media.formats)
            count = len(media.formats)
            self._set_status(f"พร้อมดาวน์โหลด ({count} รูปแบบ)", color=theme.SUCCESS)

    def _show_fetch_error(self, msg: str) -> None:
        self._url_bar.set_state(True)
        self._preview.show_error(msg)
        self._set_status(msg, color=theme.ERROR)

    # ------------------------------------------------------------------
    # Download flow
    # ------------------------------------------------------------------

    def _on_download_requested(self, fmt) -> None:
        if not self._current_media:
            return

        urls: list[str] = []
        if self._current_media.is_playlist:
            urls = [e.webpage_url for e in self._current_media.entries if e.webpage_url]
            if not urls:
                urls = [self._current_media.webpage_url]
        else:
            urls = [self._current_media.webpage_url]

        for url in urls:
            title = self._current_media.title
            if self._current_media.is_playlist:
                for entry in self._current_media.entries:
                    if entry.webpage_url == url:
                        title = entry.title
                        break

            job = DownloadJob(
                url=url,
                format_opt=fmt,
                output_dir=self._output_dir,
                title=title,
            )
            self._queue.add_job(job)
            self._dl_queue_panel.add_job(job)

        self._set_status(f"เพิ่ม {len(urls)} รายการเข้าคิวเรียบร้อย", color=theme.SUCCESS)

    # ------------------------------------------------------------------
    # Queue callbacks (called from worker thread → use .after())
    # ------------------------------------------------------------------

    def _setup_queue_callbacks(self) -> None:
        self._queue.on_job_progress = self._on_job_progress
        self._queue.on_job_done = self._on_job_done
        self._queue.on_job_error = self._on_job_error

    def _on_job_progress(self, job: DownloadJob) -> None:
        self._dl_queue_panel.refresh_job(job)

    def _on_job_done(self, job: DownloadJob) -> None:
        self._dl_queue_panel.refresh_job(job)

    def _on_job_error(self, job: DownloadJob) -> None:
        self._dl_queue_panel.refresh_job(job)

    # ------------------------------------------------------------------
    # Settings
    # ------------------------------------------------------------------

    def _open_settings(self) -> None:
        SettingsPanel(
            self,
            output_dir=self._output_dir,
            ffmpeg_path=self._queue._ffmpeg_path,
            on_save=self._on_settings_saved,
        )

    def _on_settings_saved(self, folder: Path, ffmpeg: str | None) -> None:
        self._output_dir = folder
        self._queue.set_ffmpeg_path(ffmpeg)

    # ------------------------------------------------------------------
    # Helpers
    # ------------------------------------------------------------------

    def _set_status(self, text: str, color: str = "") -> None:
        kw = {"text": text}
        if color:
            kw["text_color"] = color
        else:
            kw["text_color"] = theme.TEXT_SECONDARY
        self._status_lbl.configure(**kw)
