"""
ui/components/download_queue.py — Scrollable download history panel
"""
from __future__ import annotations

from typing import Callable, TYPE_CHECKING

import customtkinter as ctk

from ui import theme
from core.utils import fmt_speed, fmt_size, open_file, open_folder

if TYPE_CHECKING:
    from core.downloader import DownloadJob, JobStatus

from core.downloader import JobStatus


class JobCard(ctk.CTkFrame):
    """Widget แสดงหนึ่ง DownloadJob พร้อมปุ่ม action ตามสถานะ"""

    def __init__(
        self,
        master,
        job: "DownloadJob",
        on_cancel: Callable[[str], None],
        on_dismiss: Callable[[str], None] | None = None,
        **kwargs,
    ):
        super().__init__(
            master,
            corner_radius=theme.CORNER,
            fg_color=theme.CARD_ITEM,
            bg_color=theme.CARD_BG,
            border_width=1,
            border_color=theme.BORDER_COL,
            **kwargs,
        )
        self._job = job
        self._on_cancel = on_cancel
        self._on_dismiss = on_dismiss
        self._build()

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Header row: title + status badge
        header = ctk.CTkFrame(self, fg_color="transparent")
        header.pack(fill="x", padx=14, pady=(10, 4))
        header.columnconfigure(0, weight=1)

        self._title_lbl = ctk.CTkLabel(
            header,
            text=self._job.title[:65] + ("…" if len(self._job.title) > 65 else ""),
            font=theme.FONT_BODY_B,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
        )
        self._title_lbl.grid(row=0, column=0, sticky="w")

        self._status_lbl = ctk.CTkLabel(
            header,
            text=self._status_text(),
            font=theme.FONT_TINY,
            text_color=self._status_color(),
            anchor="e",
        )
        self._status_lbl.grid(row=0, column=1, sticky="e", padx=(8, 0))

        # Progress bar (ซ่อนเมื่อดาวน์โหลดเสร็จแล้วเพื่อความสะอาดตา)
        self._pbar = ctk.CTkProgressBar(self, height=7, corner_radius=3)
        self._pbar.set(self._job.progress)
        self._pbar.pack(fill="x", padx=14, pady=(4, 6))

        # Footer: Format & speed/size on left + action buttons on right
        self._footer = ctk.CTkFrame(self, fg_color="transparent")
        self._footer.pack(fill="x", padx=14, pady=(2, 10))
        self._footer.columnconfigure(0, weight=1)

        self._info_lbl = ctk.CTkLabel(
            self._footer,
            text=self._info_text(),
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_SECONDARY,
            anchor="w",
        )
        self._info_lbl.grid(row=0, column=0, sticky="w")

        # Container for right action buttons
        self._btn_box = ctk.CTkFrame(self._footer, fg_color="transparent")
        self._btn_box.grid(row=0, column=1, sticky="e")

        # 1. Cancel button (เมื่อกำลังดาวน์โหลด)
        self._cancel_btn = ctk.CTkButton(
            self._btn_box,
            text="ยกเลิก",
            width=65,
            height=28,
            font=theme.FONT_SMALL,
            fg_color=("gray80", "gray30"),
            hover_color=("gray70", "gray40"),
            text_color=theme.TEXT_PRIMARY,
            corner_radius=6,
            command=lambda: self._on_cancel(self._job.job_id),
        )

        # 2. Open Folder button (เมื่อดาวน์โหลดเสร็จ)
        self._open_folder_btn = ctk.CTkButton(
            self._btn_box,
            text="เปิดโฟลเดอร์",
            width=90,
            height=28,
            font=theme.FONT_SMALL,
            fg_color=("gray80", "gray30"),
            hover_color=("gray70", "gray40"),
            text_color=theme.TEXT_PRIMARY,
            corner_radius=6,
            command=self._on_open_folder,
        )

        # 3. Open File button (เมื่อดาวน์โหลดเสร็จ)
        self._open_file_btn = ctk.CTkButton(
            self._btn_box,
            text="เปิดไฟล์",
            width=75,
            height=28,
            font=theme.FONT_SMALL,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            text_color="white",
            corner_radius=6,
            command=self._on_open_file,
        )

        # 4. Dismiss button (ลบการ์ดนี้)
        self._dismiss_btn = ctk.CTkButton(
            self._btn_box,
            text="✕",
            width=30,
            height=28,
            font=theme.FONT_SMALL,
            fg_color=("gray85", "gray25"),
            hover_color=("gray75", "gray35"),
            text_color=theme.TEXT_MUTED,
            corner_radius=6,
            command=self._on_dismiss_click,
        )

        # แสดงปุ่มตามสถานะเริ่มต้น
        self._update_actions()

    # ------------------------------------------------------------------

    def refresh(self) -> None:
        """อัพเดท widget ด้วยข้อมูล job ปัจจุบัน"""
        self._pbar.set(self._job.progress)
        self._status_lbl.configure(text=self._status_text(), text_color=self._status_color())
        self._info_lbl.configure(text=self._info_text())
        self._update_actions()

    def _update_actions(self) -> None:
        """ปรับปุ่มและการแสดง Progress bar ตามสถานะงาน"""
        # ซ่อนปุ่มทั้งหมดก่อน
        for btn in (self._cancel_btn, self._open_folder_btn, self._open_file_btn, self._dismiss_btn):
            btn.pack_forget()

        if self._job.status == JobStatus.DONE:
            # ซ่อน Progress bar
            self._pbar.pack_forget()
            # แสดงปุ่ม: [เปิดโฟลเดอร์] [เปิดไฟล์] [✕]
            self._open_folder_btn.pack(side="left", padx=(0, 6))
            self._open_file_btn.pack(side="left", padx=(0, 6))
            self._dismiss_btn.pack(side="left")

        elif self._job.status in (JobStatus.CANCELLED, JobStatus.ERROR):
            # ซ่อน Progress bar
            self._pbar.pack_forget()
            # แสดงปุ่มลบการ์ด
            self._dismiss_btn.configure(text="ลบออก", width=60)
            self._dismiss_btn.pack(side="left")

        else:
            # กำลังดาวน์โหลด / รวมไฟล์ / รอคิว
            if not self._pbar.winfo_ismapped():
                # คืน Progress bar กลับมา
                self._pbar.pack(fill="x", padx=14, pady=(4, 6), before=self._footer)

            if self._job.status == JobStatus.MERGING:
                self._pbar.configure(progress_color=theme.MERGING)
            else:
                self._pbar.configure(progress_color=theme.PROGRESS)

            self._cancel_btn.pack(side="left")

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
            JobStatus.RUNNING:   theme.PROGRESS,
        }
        return color_map.get(self._job.status, theme.TEXT_SECONDARY)

    def _info_text(self) -> str:
        fmt_label = self._job.format_opt.label
        if self._job.status == JobStatus.RUNNING:
            downloaded = fmt_size(self._job.downloaded)
            total = fmt_size(self._job.total) if self._job.total else "?"
            speed = fmt_speed(self._job.speed)
            pct = f"{self._job.progress * 100:.0f}%"
            return f"{fmt_label}  •  {downloaded} / {total}  •  {speed} ({pct})"

        if self._job.status == JobStatus.MERGING:
            return f"{fmt_label}  •  กำลังรวมภาพและเสียงเข้าด้วยกัน"

        if self._job.status == JobStatus.DONE:
            size_str = ""
            if self._job.output_path and self._job.output_path.is_file():
                try:
                    size_str = f"  •  {fmt_size(self._job.output_path.stat().st_size)}"
                except Exception:
                    pass
            return f"{fmt_label}{size_str}  •  ดาวน์โหลดสำเร็จ"

        if self._job.status == JobStatus.ERROR:
            return f"{fmt_label}  •  {self._job.error_msg[:80]}"

        return fmt_label

    def _on_open_file(self) -> None:
        if self._job.output_path:
            open_file(self._job.output_path)

    def _on_open_folder(self) -> None:
        if self._job.output_path:
            open_folder(self._job.output_path)

    def _on_dismiss_click(self) -> None:
        if self._on_dismiss:
            self._on_dismiss(self._job.job_id)


# ---------------------------------------------------------------------------

class DownloadQueuePanel(ctk.CTkFrame):
    """
    Panel แสดงรายการดาวน์โหลดทั้งหมด
    มีปุ่มล้างรายการที่เสร็จแล้ว และจัดการการ์ดแต่ละรายการ
    """

    def __init__(
        self,
        master,
        on_cancel_job: Callable[[str], None] | None = None,
        on_clear_finished: Callable[[], None] | None = None,
        **kwargs,
    ):
        super().__init__(
            master,
            corner_radius=theme.CORNER,
            fg_color=theme.CARD_BG,
            border_width=1,
            border_color=theme.BORDER_COL,
            **kwargs,
        )
        self._on_cancel_job = on_cancel_job or (lambda _: None)
        self._on_clear_finished = on_clear_finished
        self._cards: dict[str, JobCard] = {}  # job_id → JobCard
        self._build()

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)
        self.rowconfigure(1, weight=1)

        # Header bar
        header_bar = ctk.CTkFrame(self, fg_color="transparent")
        header_bar.grid(row=0, column=0, sticky="ew", padx=14, pady=(12, 6))
        header_bar.columnconfigure(0, weight=1)

        header = ctk.CTkLabel(
            header_bar,
            text="รายการดาวน์โหลด",
            font=theme.FONT_TITLE,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
        )
        header.grid(row=0, column=0, sticky="w")

        # Clear finished button
        self._clear_btn = ctk.CTkButton(
            header_bar,
            text="ล้างรายการที่เสร็จแล้ว",
            width=135,
            height=28,
            font=theme.FONT_SMALL,
            fg_color=("gray85", "gray25"),
            hover_color=("gray75", "gray35"),
            text_color=theme.TEXT_PRIMARY,
            corner_radius=6,
            command=self._handle_clear,
        )
        self._clear_btn.grid(row=0, column=1, sticky="e")

        # Scroll area
        self._scroll = ctk.CTkScrollableFrame(
            self,
            fg_color="transparent",
            scrollbar_button_color=("gray75", "gray35"),
            scrollbar_button_hover_color=("gray65", "gray45"),
        )
        self._scroll.grid(row=1, column=0, sticky="nsew", padx=8, pady=(0, 8))

        self._empty_lbl = ctk.CTkLabel(
            self._scroll,
            text="ยังไม่มีประวัติการดาวน์โหลด",
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_MUTED,
        )
        self._empty_lbl.pack(pady=35)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def add_job(self, job: "DownloadJob") -> None:
        """เพิ่ม card ใหม่"""
        self._empty_lbl.pack_forget()
        card = JobCard(
            self._scroll,
            job,
            on_cancel=self._on_cancel_job,
            on_dismiss=self.remove_card,
        )
        card.pack(fill="x", padx=4, pady=4)
        self._cards[job.job_id] = card

    def refresh_job(self, job: "DownloadJob") -> None:
        """อัพเดท card ที่ตรงกับ job_id"""
        card = self._cards.get(job.job_id)
        if card:
            self.after(0, card.refresh)

    def remove_card(self, job_id: str) -> None:
        """ลบการ์ดรายการใดรายการหนึ่งออกจาก UI"""
        card = self._cards.pop(job_id, None)
        if card:
            card.destroy()
        if not self._cards:
            self._empty_lbl.pack(pady=35)

    def clear_done(self) -> None:
        """ลบ card ที่เสร็จ/ยกเลิก/error ออกจาก UI"""
        to_remove = [
            jid for jid, card in self._cards.items()
            if card._job.status in (JobStatus.DONE, JobStatus.CANCELLED, JobStatus.ERROR)
        ]
        for jid in to_remove:
            self._cards[jid].destroy()
            del self._cards[jid]
        if not self._cards:
            self._empty_lbl.pack(pady=35)

    def _handle_clear(self) -> None:
        self.clear_done()
        if self._on_clear_finished:
            self._on_clear_finished()
