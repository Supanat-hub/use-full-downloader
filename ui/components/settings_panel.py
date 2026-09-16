"""
ui/components/settings_panel.py — Settings: output folder, ffmpeg, theme
"""
from __future__ import annotations

from pathlib import Path
from tkinter import filedialog
from typing import Callable

import customtkinter as ctk

from ui import theme
from core.utils import detect_ffmpeg, get_default_download_dir


class SettingsPanel(ctk.CTkToplevel):
    """
    Popup settings window (Toplevel)
    """

    def __init__(
        self,
        master,
        output_dir: Path,
        ffmpeg_path: str | None,
        on_save: Callable[[Path, str | None], None] | None = None,
    ):
        super().__init__(master)
        self.configure(fg_color=theme.CARD_BG)
        self.title("ตั้งค่า")
        self.geometry("480x360")
        self.resizable(False, False)
        self.grab_set()  # modal

        self._output_dir = output_dir
        self._ffmpeg_path = ffmpeg_path
        self._on_save = on_save

        self._build()

    # ------------------------------------------------------------------

    def _build(self) -> None:
        self.columnconfigure(0, weight=1)

        # Title
        ctk.CTkLabel(
            self,
            text="ตั้งค่าการใช้งาน",
            font=theme.FONT_HEADER,
            text_color=theme.TEXT_PRIMARY,
        ).grid(row=0, column=0, sticky="w", padx=20, pady=(20, 14))

        # Output folder section
        ctk.CTkLabel(
            self,
            text="โฟลเดอร์บันทึกไฟล์",
            font=theme.FONT_BODY_B,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
        ).grid(row=1, column=0, sticky="w", padx=20, pady=(0, 4))

        folder_frame = ctk.CTkFrame(self, fg_color="transparent")
        folder_frame.grid(row=2, column=0, sticky="ew", padx=20, pady=(0, 14))
        folder_frame.columnconfigure(0, weight=1)

        self._folder_entry = ctk.CTkEntry(
            folder_frame,
            font=theme.FONT_SMALL,
            height=36,
            corner_radius=theme.CORNER,
        )
        self._folder_entry.insert(0, str(self._output_dir))
        self._folder_entry.grid(row=0, column=0, sticky="ew", padx=(0, 8))

        ctk.CTkButton(
            folder_frame,
            text="เลือก...",
            width=75,
            height=36,
            font=theme.FONT_SMALL,
            command=self._browse_folder,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            text_color="white",
            corner_radius=theme.CORNER,
        ).grid(row=0, column=1)

        # ffmpeg path section
        ctk.CTkLabel(
            self,
            text="ที่อยู่ไฟล์ ffmpeg (ระบุหรือไม่ก็ได้)",
            font=theme.FONT_BODY_B,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
        ).grid(row=3, column=0, sticky="w", padx=20, pady=(0, 4))

        ffmpeg_frame = ctk.CTkFrame(self, fg_color="transparent")
        ffmpeg_frame.grid(row=4, column=0, sticky="ew", padx=20, pady=(0, 14))
        ffmpeg_frame.columnconfigure(0, weight=1)

        self._ffmpeg_entry = ctk.CTkEntry(
            ffmpeg_frame,
            font=theme.FONT_SMALL,
            height=36,
            corner_radius=theme.CORNER,
        )
        self._ffmpeg_entry.insert(0, self._ffmpeg_path or "")
        self._ffmpeg_entry.grid(row=0, column=0, sticky="ew", padx=(0, 8))

        ctk.CTkButton(
            ffmpeg_frame,
            text="ค้นหา",
            width=75,
            height=36,
            font=theme.FONT_SMALL,
            command=self._detect_ffmpeg,
            fg_color=("gray85", "gray25"),
            hover_color=("gray75", "gray35"),
            text_color=theme.TEXT_PRIMARY,
            corner_radius=theme.CORNER,
        ).grid(row=0, column=1)

        # Appearance mode
        ctk.CTkLabel(
            self,
            text="ธีมการแสดงผล",
            font=theme.FONT_BODY_B,
            anchor="w",
            text_color=theme.TEXT_PRIMARY,
        ).grid(row=5, column=0, sticky="w", padx=20, pady=(0, 4))

        self._theme_seg = ctk.CTkSegmentedButton(
            self,
            values=["System", "Light", "Dark"],
            font=theme.FONT_SMALL,
            height=34,
            corner_radius=theme.CORNER,
            selected_color=theme.ACCENT,
            selected_hover_color=theme.ACCENT_HOVER,
            unselected_color=("gray55", "gray25"),
            unselected_hover_color=("gray45", "gray30"),
            command=self._change_theme,
        )
        self._theme_seg.set(ctk.get_appearance_mode())
        self._theme_seg.grid(row=6, column=0, sticky="w", padx=20, pady=(0, 20))

        # Save button
        ctk.CTkButton(
            self,
            text="บันทึกการตั้งค่า",
            height=40,
            font=theme.FONT_BODY_B,
            fg_color=theme.ACCENT,
            hover_color=theme.ACCENT_HOVER,
            text_color="white",
            corner_radius=theme.CORNER,
            command=self._save,
        ).grid(row=7, column=0, padx=20, pady=(0, 20), sticky="ew")

    # ------------------------------------------------------------------

    def _browse_folder(self) -> None:
        path = filedialog.askdirectory(initialdir=self._folder_entry.get())
        if path:
            self._folder_entry.delete(0, ctk.END)
            self._folder_entry.insert(0, path)

    def _detect_ffmpeg(self) -> None:
        found = detect_ffmpeg()
        self._ffmpeg_entry.delete(0, ctk.END)
        if found:
            self._ffmpeg_entry.insert(0, found)

    def _change_theme(self, value: str) -> None:
        ctk.set_appearance_mode(value)

    def _save(self) -> None:
        folder = Path(self._folder_entry.get().strip())
        folder.mkdir(parents=True, exist_ok=True)
        ffmpeg = self._ffmpeg_entry.get().strip() or None
        if self._on_save:
            self._on_save(folder, ffmpeg)
        self.destroy()
