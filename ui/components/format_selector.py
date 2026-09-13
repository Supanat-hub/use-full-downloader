"""
ui/components/format_selector.py — Format selection panel (Video / Audio tabs)
"""
from __future__ import annotations

from typing import Callable, TYPE_CHECKING

import customtkinter as ctk

from ui import theme

if TYPE_CHECKING:
    from core.fetcher import FormatOption, MediaInfo
from core.utils import fmt_size


class FormatSelector(ctk.CTkFrame):
    """
    แสดงตัวเลือก format แบ่งเป็น 2 tab: Video | Audio
    แต่ละ format แสดงเป็น card เล็ก ๆ
    มีปุ่ม "ดาวน์โหลด" สีเด่น
    """

    def __init__(
        self,
        master,
        on_download: Callable[["FormatOption"], None] | None = None,
        **kwargs,
    ):
        super().__init__(master, corner_radius=theme.CORNER, **kwargs)
        self._on_download = on_download
        self._formats: list["FormatOption"] = []
        self._selected: "FormatOption | None" = None
        self._radio_var = ctk.StringVar(value="")
        self._build()

    # ------------------------------------------------------------------

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Tab bar
        self._tab_view = ctk.CTkTabview(self, height=220, corner_radius=theme.CORNER)
        self._tab_view.grid(row=0, column=0, sticky="nsew", padx=8, pady=8)
        self._tab_view.add("🎬 Video")
        self._tab_view.add("🎵 Audio")
        self.rowconfigure(0, weight=1)

        # Scrollable frames inside tabs
        self._video_scroll = ctk.CTkScrollableFrame(
            self._tab_view.tab("🎬 Video"),
            fg_color="transparent",
        )
        self._video_scroll.pack(fill="both", expand=True)

        self._audio_scroll = ctk.CTkScrollableFrame(
            self._tab_view.tab("🎵 Audio"),
            fg_color="transparent",
        )
        self._audio_scroll.pack(fill="both", expand=True)

        # Download button
        self._dl_btn = ctk.CTkButton(
            self,
            text="⬇️  ดาวน์โหลด",
            font=(theme.FONT_FAMILY, 14, "bold"),
            height=42,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            corner_radius=theme.CORNER,
            state="disabled",
            command=self._on_dl_click,
        )
        self._dl_btn.grid(row=1, column=0, sticky="ew", padx=8, pady=(0, 8))

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def update_formats(self, formats: list["FormatOption"]) -> None:
        """อัพเดทรายการ format ทั้งหมด"""
        self._formats = formats
        self._selected = None
        self._radio_var.set("")
        self._dl_btn.configure(state="disabled")
        self._rebuild_cards()

    def clear(self) -> None:
        self._formats = []
        self._selected = None
        self._radio_var.set("")
        self._dl_btn.configure(state="disabled", text="⬇️  ดาวน์โหลด")
        self._clear_frame(self._video_scroll)
        self._clear_frame(self._audio_scroll)

    def set_download_state(self, enabled: bool) -> None:
        self._dl_btn.configure(state="normal" if enabled else "disabled")

    # ------------------------------------------------------------------
    # Internal
    # ------------------------------------------------------------------

    def _rebuild_cards(self) -> None:
        self._clear_frame(self._video_scroll)
        self._clear_frame(self._audio_scroll)

        video_fmts = [f for f in self._formats if not f.is_audio_only]
        audio_fmts = [f for f in self._formats if f.is_audio_only]

        for fmt in video_fmts:
            self._add_card(self._video_scroll, fmt)

        for fmt in audio_fmts:
            self._add_card(self._audio_scroll, fmt)

        if not video_fmts:
            ctk.CTkLabel(
                self._video_scroll,
                text="ไม่พบ video format",
                font=theme.FONT_SMALL,
                text_color=theme.TEXT_MUTED,
            ).pack(pady=20)

        if not audio_fmts:
            ctk.CTkLabel(
                self._audio_scroll,
                text="ไม่พบ audio format",
                font=theme.FONT_SMALL,
                text_color=theme.TEXT_MUTED,
            ).pack(pady=20)

    def _add_card(self, parent: ctk.CTkScrollableFrame, fmt: "FormatOption") -> None:
        card = ctk.CTkFrame(parent, corner_radius=8, fg_color=("gray90", "gray20"))
        card.pack(fill="x", padx=4, pady=3)
        card.columnconfigure(1, weight=1)

        # Radio button
        rb = ctk.CTkRadioButton(
            card,
            text="",
            variable=self._radio_var,
            value=fmt.format_id,
            command=lambda f=fmt: self._select(f),
            width=24,
        )
        rb.grid(row=0, column=0, padx=(8, 4), pady=8, rowspan=2)

        # Resolution / quality label
        res_text = fmt.resolution_label
        ctk.CTkLabel(
            card,
            text=res_text,
            font=(theme.FONT_FAMILY, 13, "bold"),
            anchor="w",
        ).grid(row=0, column=1, sticky="w", padx=(0, 4))

        # Details: ext + filesize
        details = fmt.ext.upper()
        if fmt.filesize:
            details += f"  ·  {fmt_size(fmt.filesize)}"
        if fmt.vcodec and fmt.vcodec != "none":
            codec = fmt.vcodec.split(".")[0]
            details += f"  ·  {codec}"
        ctk.CTkLabel(
            card,
            text=details,
            font=theme.FONT_TINY,
            text_color=theme.TEXT_SECONDARY,
            anchor="w",
        ).grid(row=1, column=1, sticky="w", padx=(0, 4), pady=(0, 8))

    def _select(self, fmt: "FormatOption") -> None:
        self._selected = fmt
        self._dl_btn.configure(state="normal")

    def _on_dl_click(self) -> None:
        if self._selected and self._on_download:
            self._on_download(self._selected)

    @staticmethod
    def _clear_frame(frame: ctk.CTkScrollableFrame) -> None:
        for child in frame.winfo_children():
            child.destroy()

