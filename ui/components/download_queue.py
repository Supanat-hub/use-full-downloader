"""
ui/components/download_queue.py — Scrollable download history panel
"""
from __future__ import annotations

from typing import Callable, TYPE_CHECKING

import customtkinter as ctk

from ui import theme
from core.utils import fmt_speed, fmt_size

if TYPE_CHECKING:
    from core.downloader import DownloadJob, JobStatus

from core.downloader import JobStatus


class JobCard(ctk.CTkFrame):
    """Widget แสดงหนึ่ง DownloadJob"""

    def __init__(self, master, job: "DownloadJob", on_cancel: Callable[[str], None], **kwargs):
        super().__init__(master, corner_radius=8, fg_color=("gray92", "gray18"), **kwargs)
        self._job = job
        self._on_cancel = on_cancel
        self._build()

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Header row: title + status badge
        header = ctk.CTkFrame(self, fg_color="transparent")
        header.pack(fill="x", padx=10, pady=(8, 4))
        header.columnconfigure(0, weight=1)

        self._title_lbl = ctk.CTkLabel(
            header,
            text=self._job.title[:60] + ("…" if len(self._job.title) > 60 else ""),
            font=theme.FONT_BODY,
            anchor="w",
        )
        self._title_lbl.grid(row=0, column=0, sticky="w")

        self._status_lbl = ctk.CTkLabel(
            header,
            text=self._status_text(),
            font=theme.FONT_TINY,
            text_color=self._status_color(),
            width=80,
        )
        self._status_lbl.grid(row=0, column=1, sticky="e")

        # Format info
        self._fmt_lbl = ctk.CTkLabel(
            self,
            text=self._job.format_opt.label,
            font=theme.FONT_TINY,
            text_color=theme.TEXT_SECONDARY,
            anchor="w",
        )
        self._fmt_lbl.pack(fill="x", padx=10)

        # Progress bar
        self._pbar = ctk.CTkProgressBar(self, height=6, corner_radius=3)
        self._pbar.set(self._job.progress)
        self._pbar.pack(fill="x", padx=10, pady=(6, 2))

        # Speed / size row + cancel button
        footer = ctk.CTkFrame(self, fg_color="transparent")
        footer.pack(fill="x", padx=10, pady=(2, 8))
        footer.columnconfigure(0, weight=1)

        self._speed_lbl = ctk.CTkLabel(
            footer,
            text=self._speed_text(),
            font=theme.FONT_TINY,
            text_color=theme.TEXT_MUTED,
            anchor="w",
        )
        self._speed_lbl.grid(row=0, column=0, sticky="w")

        self._cancel_btn = ctk.CTkButton(
            footer,
            text="ยกเลิก",
            width=60,
            height=22,
            font=theme.FONT_TINY,
            fg_color=("gray80", "gray35"),
            hover_color=("gray70", "gray45"),
            text_color=("gray20", "gray90"),
            corner_radius=6,
            command=lambda: self._on_cancel(self._job.job_id),
        )
        self._cancel_btn.grid(row=0, column=1, sticky="e")

    # ------------------------------------------------------------------

    def refresh(self) -> None:
        """อัพเดท widget ด้วยข้อมูล job ปัจจุบัน"""
        self._pbar.set(self._job.progress)
        self._status_lbl.configure(text=self._status_text(), text_color=self._status_color())
        self._speed_lbl.configure(text=self._speed_text())

        done = self._job.status in (JobStatus.DONE, JobStatus.CANCELLED, JobStatus.ERROR)
        self._cancel_btn.configure(state="disabled" if done else "normal")

        if self._job.status == JobStatus.DONE:
            self._pbar.configure(progress_color=theme.SUCCESS)
        elif self._job.status == JobStatus.ERROR:
            self._pbar.configure(progress_color=theme.ERROR)
        elif self._job.status == JobStatus.MERGING:
            self._pbar.configure(progress_color=theme.MERGING)
        else:
            self._pbar.configure(progress_color=theme.PROGRESS)

    def _status_text(self) -> str:
        status_map = {
            JobStatus.PENDING:   "รอคิว",
            JobStatus.RUNNING:   "กำลังดาวน์โหลด",
            JobStatus.MERGING:   "กำลังรวมไฟล์…",
            JobStatus.DONE:      "เสร็จสิ้น",
            JobStatus.CANCELLED: "ยกเลิกแล้ว",
            JobStatus.ERROR:     "ล้มเหลว",
        }
        return status_map.get(self._job.status, "—")

    def _status_color(self) -> str:
        color_map = {
            JobStatus.DONE:      theme.SUCCESS,
            JobStatus.ERROR:     theme.ERROR,
            JobStatus.CANCELLED: theme.TEXT_MUTED,
            JobStatus.MERGING:   theme.MERGING,
        }
        return color_map.get(self._job.status, theme.TEXT_SECONDARY)

    def _speed_text(self) -> str:
        if self._job.status == JobStatus.RUNNING:
            downloaded = fmt_size(self._job.downloaded)
            total = fmt_size(self._job.total) if self._job.total else "?"
            speed = fmt_speed(self._job.speed)
            pct = f"{self._job.progress * 100:.0f}%"
            return f"{downloaded} / {total}  ·  {speed}  ·  {pct}"
        if self._job.status == JobStatus.MERGING:
            return "กำลังรวมไฟล์ด้วย ffmpeg…"
        if self._job.status == JobStatus.DONE and self._job.output_path:
            return str(self._job.output_path)
        if self._job.status == JobStatus.ERROR:
            return self._job.error_msg[:80]
        return ""


# ---------------------------------------------------------------------------

class DownloadQueuePanel(ctk.CTkFrame):
    """
    Panel แสดง download history ทั้งหมด
    อัพเดทผ่าน refresh_job(job)
    """

    def __init__(self, master, on_cancel_job: Callable[[str], None] | None = None, **kwargs):
        super().__init__(master, corner_radius=theme.CORNER, **kwargs)
        self._on_cancel_job = on_cancel_job or (lambda _: None)
        self._cards: dict[str, JobCard] = {}  # job_id → JobCard
        self._build()

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)
        self.rowconfigure(1, weight=1)

        header = ctk.CTkLabel(
            self,
            text="รายการดาวน์โหลด",
            font=theme.FONT_TITLE,
            anchor="w",
        )
        header.grid(row=0, column=0, padx=12, pady=(10, 4), sticky="w")

        self._scroll = ctk.CTkScrollableFrame(
            self,
            fg_color="transparent",
        )
        self._scroll.grid(row=1, column=0, sticky="nsew", padx=4, pady=(0, 4))

        self._empty_lbl = ctk.CTkLabel(
            self._scroll,
            text="ยังไม่มีรายการดาวน์โหลด",
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_MUTED,
        )
        self._empty_lbl.pack(pady=30)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def add_job(self, job: "DownloadJob") -> None:
        """เพิ่ม card ใหม่ขึ้นด้านบน"""
        self._empty_lbl.pack_forget()
        card = JobCard(self._scroll, job, on_cancel=self._on_cancel_job)
        card.pack(fill="x", padx=4, pady=3)
        self._cards[job.job_id] = card

    def refresh_job(self, job: "DownloadJob") -> None:
        """อัพเดท card ที่ตรงกับ job_id"""
        card = self._cards.get(job.job_id)
        if card:
            # ต้องอัพเดทใน main thread
            self.after(0, card.refresh)

    def clear_done(self) -> None:
        """ลบ card ที่เสร็จ/ยกเลิก/error"""
        to_remove = [
            jid for jid, card in self._cards.items()
            if card._job.status in (JobStatus.DONE, JobStatus.CANCELLED, JobStatus.ERROR)
        ]
        for jid in to_remove:
            self._cards[jid].destroy()
            del self._cards[jid]
        if not self._cards:
            self._empty_lbl.pack(pady=30)

