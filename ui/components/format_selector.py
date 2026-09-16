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
    แต่ละ format แสดงเป็นการ์ดเรียบง่าย สบายตา
    มีปุ่มดาวน์โหลดที่ปรับข้อความตามตัวเลือกอัตโนมัติ
    """

    def __init__(
        self,
        master,
        on_download: Callable[["FormatOption"], None] | None = None,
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
        self._on_download = on_download
        self._formats: list["FormatOption"] = []
        self._selected: "FormatOption | None" = None
        self._radio_var = ctk.StringVar(value="")
        self._build()

    # ------------------------------------------------------------------

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)
        self.rowconfigure(0, weight=1)

        # Tab bar
        self._tab_view = ctk.CTkTabview(
            self,
            corner_radius=theme.CORNER,
            fg_color="transparent",
            segmented_button_selected_color=theme.ACCENT,
            segmented_button_selected_hover_color=theme.ACCENT_HOVER,
            segmented_button_unselected_color=("gray55", "gray25"),
            segmented_button_unselected_hover_color=("gray45", "gray30"),
        )
        self._tab_view.grid(row=0, column=0, sticky="nsew", padx=12, pady=(10, 8))
        self._tab_view.add("Video")
        self._tab_view.add("Audio")

        # Fix CustomTkinter tab frame bug where tabs evaluate bg_color to static string at creation time
        self._tab_view.tab("Video").configure(fg_color=theme.CARD_BG)
        self._tab_view.tab("Audio").configure(fg_color=theme.CARD_BG)
        if hasattr(self._tab_view, "_segmented_button"):
            self._tab_view._segmented_button.configure(fg_color=("gray85", "gray20"))

        # Scrollable frames inside tabs
        self._video_scroll = ctk.CTkScrollableFrame(
            self._tab_view.tab("Video"),
            fg_color=theme.CARD_BG,
            scrollbar_button_color=("gray75", "gray35"),
            scrollbar_button_hover_color=("gray65", "gray45"),
        )
        self._video_scroll.pack(fill="both", expand=True)

        self._audio_scroll = ctk.CTkScrollableFrame(
            self._tab_view.tab("Audio"),
            fg_color=theme.CARD_BG,
            scrollbar_button_color=("gray75", "gray35"),
            scrollbar_button_hover_color=("gray65", "gray45"),
        )
        self._audio_scroll.pack(fill="both", expand=True)

        # Download button (dynamic text)
        self._dl_btn = ctk.CTkButton(
            self,
            text="เลือกรูปแบบที่ต้องการ",
            font=theme.FONT_BODY_B,
            height=44,
            fg_color=("gray85", "gray30"),
            text_color=("gray50", "gray55"),
            hover_color=("gray75", "gray35"),
            corner_radius=theme.CORNER,
            state="disabled",
            command=self._on_dl_click,
        )
        self._dl_btn.grid(row=1, column=0, sticky="ew", padx=12, pady=(0, 12))

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def update_formats(self, formats: list["FormatOption"]) -> None:
        """อัพเดทรายการ format ทั้งหมด"""
        self._formats = formats
        self._selected = None
        self._radio_var.set("")
        self._dl_btn.configure(state="disabled", text="เลือกรูปแบบที่ต้องการ")
        self._rebuild_cards()

    def clear(self) -> None:
        self._formats = []
        self._selected = None
        self._radio_var.set("")
        self._dl_btn.configure(
            state="disabled",
            fg_color=("gray85", "gray30"),
            text_color=("gray50", "gray55"),
            text="เลือกรูปแบบที่ต้องการ",
        )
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
                text="ไม่พบรูปแบบวิดีโอ",
                font=theme.FONT_SMALL,
                text_color=theme.TEXT_MUTED,
            ).pack(pady=30)

        if not audio_fmts:
            ctk.CTkLabel(
                self._audio_scroll,
                text="ไม่พบรูปแบบเสียง",
                font=theme.FONT_SMALL,
                text_color=theme.TEXT_MUTED,
            ).pack(pady=30)

    def _add_card(self, parent: ctk.CTkScrollableFrame, fmt: "FormatOption") -> None:
        card = ctk.CTkFrame(
            parent,
            corner_radius=8,
            fg_color=theme.CARD_ITEM,
            bg_color=theme.CARD_BG,
            border_width=1,
            border_color=theme.BORDER_COL,
            cursor="hand2",
        )
        card.pack(fill="x", padx=4, pady=3)
        card.columnconfigure(1, weight=1)

        def select_this(e=None, f=fmt):
            self._radio_var.set(f.format_id)
            self._select(f)

        # Radio button
        rb = ctk.CTkRadioButton(
            card,
            text="",
            variable=self._radio_var,
            value=fmt.format_id,
            command=lambda f=fmt: self._select(f),
            width=22,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            border_color=("gray65", "gray45"),
            bg_color=theme.CARD_ITEM,
        )
        rb.grid(row=0, column=0, padx=(10, 6), pady=10)

        # Quality label (Left)
        res_text = fmt.resolution_label
        lbl_res = ctk.CTkLabel(
            card,
            text=f"{fmt.ext.upper()} {res_text}",
            font=theme.FONT_BODY_B,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
            bg_color=theme.CARD_ITEM,
            cursor="hand2",
        )
        lbl_res.grid(row=0, column=1, sticky="w", padx=(0, 6))

        # Details: size + codec (Right)
        details_list = []
        if fmt.filesize:
            details_list.append(fmt_size(fmt.filesize))
        if fmt.vcodec and fmt.vcodec != "none":
            details_list.append(fmt.vcodec.split(".")[0].upper())
        elif fmt.acodec and fmt.acodec != "none":
            details_list.append(fmt.acodec.split(".")[0].upper())

        details = "  •  ".join(details_list)
        lbl_det = ctk.CTkLabel(
            card,
            text=details,
            font=theme.FONT_SMALL,
            text_color=theme.TEXT_SECONDARY,
            anchor="e",
            bg_color=theme.CARD_ITEM,
            cursor="hand2",
        )
        lbl_det.grid(row=0, column=2, sticky="e", padx=(6, 12))

        # Allow clicking anywhere on the card row
        card.bind("<Button-1>", select_this)
        lbl_res.bind("<Button-1>", select_this)
        lbl_det.bind("<Button-1>", select_this)

    def _select(self, fmt: "FormatOption") -> None:
        self._selected = fmt
        self._dl_btn.configure(
            state="normal",
            fg_color=theme.ACCENT,
            text_color="white",
            text=f"ดาวน์โหลด {fmt.ext.upper()} {fmt.resolution_label}",
        )

    def _on_dl_click(self) -> None:
        if self._selected and self._on_download:
            self._on_download(self._selected)

    @staticmethod
    def _clear_frame(frame: ctk.CTkScrollableFrame) -> None:
        for child in frame.winfo_children():
            child.destroy()
