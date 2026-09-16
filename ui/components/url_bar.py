"""
ui/components/url_bar.py — URL input bar with paste & clear buttons + debounce
"""
from __future__ import annotations

import customtkinter as ctk
from typing import Callable

from ui import theme


class URLBar(ctk.CTkFrame):
    """
    Frame ที่รวม:
    - CTkEntry รับ URL
    - ปุ่ม "วาง" (paste จาก clipboard)
    - ปุ่ม "✕" (clear)
    - Debounce 800ms ก่อน fire on_url_changed
    """

    DEBOUNCE_MS = 800

    def __init__(
        self,
        master,
        on_url_changed: Callable[[str], None] | None = None,
        **kwargs,
    ):
        super().__init__(master, fg_color="transparent", **kwargs)
        self._on_url_changed = on_url_changed
        self._after_id: str | None = None

        self._build()

    # ------------------------------------------------------------------
    # Build UI
    # ------------------------------------------------------------------

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Container for entry + buttons
        bar_box = ctk.CTkFrame(self, fg_color="transparent")
        bar_box.grid(row=0, column=0, sticky="ew")
        bar_box.columnconfigure(0, weight=1)

        # Entry
        self._entry = ctk.CTkEntry(
            bar_box,
            placeholder_text="วางลิงก์วิดีโอที่นี่ (YouTube, TikTok, Facebook, Twitter, ...)",
            font=theme.FONT_BODY,
            height=42,
            corner_radius=theme.CORNER,
            border_width=1,
        )
        self._entry.grid(row=0, column=0, sticky="ew", padx=(0, 8))
        self._entry.bind("<KeyRelease>", self._on_keyrelease)
        self._entry.bind("<<Paste>>", self._on_paste_event)

        # Paste button
        self._paste_btn = ctk.CTkButton(
            bar_box,
            text="วางลิงก์",
            width=85,
            height=42,
            font=theme.FONT_BODY_B,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            text_color="white",
            corner_radius=theme.CORNER,
            command=self._paste_from_clipboard,
        )
        self._paste_btn.grid(row=0, column=1, padx=(0, 6))

        # Clear button
        self._clear_btn = ctk.CTkButton(
            bar_box,
            text="✕",
            width=40,
            height=42,
            font=theme.FONT_BODY,
            fg_color=("gray85", "gray25"),
            hover_color=("gray75", "gray35"),
            text_color=("gray20", "gray85"),
            corner_radius=theme.CORNER,
            command=self._clear,
        )
        self._clear_btn.grid(row=0, column=2)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def get_url(self) -> str:
        return self._entry.get().strip()

    def set_url(self, url: str) -> None:
        self._entry.delete(0, ctk.END)
        self._entry.insert(0, url)

    def set_state(self, enabled: bool) -> None:
        state = "normal" if enabled else "disabled"
        self._entry.configure(state=state)
        self._paste_btn.configure(state=state)

    # ------------------------------------------------------------------
    # Internal
    # ------------------------------------------------------------------

    def _on_keyrelease(self, event=None) -> None:
        self._debounce()

    def _on_paste_event(self, event=None) -> None:
        self.after(50, self._debounce)

    def _paste_from_clipboard(self) -> None:
        try:
            text = self.clipboard_get()
            self._entry.delete(0, ctk.END)
            self._entry.insert(0, text)
            self._fire_now()
        except Exception:
            pass

    def _clear(self) -> None:
        self._cancel_debounce()
        self._entry.delete(0, ctk.END)
        if self._on_url_changed:
            self._on_url_changed("")

    def _debounce(self) -> None:
        self._cancel_debounce()
        self._after_id = self.after(self.DEBOUNCE_MS, self._fire_now)

    def _cancel_debounce(self) -> None:
        if self._after_id:
            self.after_cancel(self._after_id)
            self._after_id = None

    def _fire_now(self) -> None:
        url = self.get_url()
        if url and self._on_url_changed:
            self._on_url_changed(url)
