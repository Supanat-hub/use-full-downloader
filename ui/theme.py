"""
ui/theme.py — Color palette, fonts, and style constants for the app
"""
from __future__ import annotations

# ---------------------------------------------------------------------------
# Color Palette
# ---------------------------------------------------------------------------

# Brand accent
ACCENT       = "#2563EB"   # Blue-600
ACCENT_HOVER = "#1D4ED8"   # Blue-700
ACCENT_DARK  = "#1E40AF"   # Blue-800

# Status colors
SUCCESS  = "#16A34A"   # Green-600
WARNING  = "#D97706"   # Amber-600
ERROR    = "#DC2626"   # Red-600
MERGING  = "#7C3AED"   # Violet-600
PROGRESS = "#0284C7"   # Sky-600

# Surface & Cards (Light mode, Dark mode)
BG_MAIN     = ("#F1F5F9", "#0F172A")  # Slate-100 / Slate-900
CARD_BG     = ("#FFFFFF", "#1E293B")  # White / Slate-800
CARD_ITEM   = ("#F1F5F9", "#27354A")  # Slate-100 / Slate-750 (ชัดเจนบนพื้นขาว)
BORDER_COL  = ("#E2E8F0", "#334155")  # Slate-200 / Slate-700

# Text colors
TEXT_PRIMARY   = ("#0F172A", "#F8FAFC")  # Slate-900 / Slate-50
TEXT_SECONDARY = ("#475569", "#94A3B8")  # Slate-600 / Slate-400
TEXT_MUTED     = ("#64748B", "#94A3B8")  # Slate-500 / Slate-400

# Platform badge colors
PLATFORM_COLORS: dict[str, str] = {
    "youtube":    "#DC2626",
    "tiktok":     "#111827",
    "twitter":    "#0284C7",
    "instagram":  "#C026D3",
    "facebook":   "#1D4ED8",
    "vimeo":      "#0284C7",
    "soundcloud": "#EA580C",
    "twitch":     "#7C3AED",
    "reddit":     "#EA580C",
    "dailymotion":"#0284C7",
}

DEFAULT_PLATFORM_COLOR = ACCENT


# ---------------------------------------------------------------------------
# Fonts
# ---------------------------------------------------------------------------

# Leelawadee UI: Official modern Sans-serif Thai/Latin font on Windows
FONT_FAMILY = "Leelawadee UI"

FONT_HEADER = (FONT_FAMILY, 16, "bold")
FONT_TITLE  = (FONT_FAMILY, 14, "bold")
FONT_BODY   = (FONT_FAMILY, 13)
FONT_BODY_B = (FONT_FAMILY, 13, "bold")
FONT_SMALL  = (FONT_FAMILY, 12)
FONT_TINY   = (FONT_FAMILY, 11)
FONT_MONO   = ("Consolas", 11)


# ---------------------------------------------------------------------------
# Sizes & Layout
# ---------------------------------------------------------------------------

THUMB_W = 340
THUMB_H = 192   # 16:9 ratio
CORNER  = 12    # modern rounded corners
PAD     = 14    # breathing room spacing


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def platform_color(extractor: str) -> str:
    """คืน hex color ตาม extractor name"""
    for key, color in PLATFORM_COLORS.items():
        if key in extractor.lower():
            return color
    return DEFAULT_PLATFORM_COLOR
