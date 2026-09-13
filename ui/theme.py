"""
ui/theme.py — Color palette, fonts, and style constants for the app
"""
from __future__ import annotations

# ---------------------------------------------------------------------------
# Color Palette
# ---------------------------------------------------------------------------

# Brand accent
ACCENT       = "#3B82F6"   # Blue-500
ACCENT_HOVER = "#2563EB"   # Blue-600
ACCENT_DARK  = "#1D4ED8"   # Blue-700

# Status colors
SUCCESS  = "#22C55E"   # Green-500
WARNING  = "#F59E0B"   # Amber-500
ERROR    = "#EF4444"   # Red-500
MERGING  = "#A78BFA"   # Violet-400
PROGRESS = "#38BDF8"   # Sky-400

# Neutral — used in Dark mode
DARK_BG      = "#1A1A2E"   # deep navy
DARK_SURFACE = "#16213E"
DARK_CARD    = "#0F3460"

# Text
TEXT_PRIMARY   = "#F1F5F9"  # Slate-100
TEXT_SECONDARY = "#94A3B8"  # Slate-400
TEXT_MUTED     = "#475569"  # Slate-600

# Platform badge colors
PLATFORM_COLORS: dict[str, str] = {
    "youtube":    "#FF0000",
    "tiktok":     "#000000",
    "twitter":    "#1DA1F2",
    "instagram":  "#E1306C",
    "facebook":   "#1877F2",
    "vimeo":      "#1AB7EA",
    "soundcloud": "#FF5500",
    "twitch":     "#9146FF",
    "reddit":     "#FF4500",
    "dailymotion":"#00B8F1",
}

DEFAULT_PLATFORM_COLOR = ACCENT


# ---------------------------------------------------------------------------
# Fonts
# ---------------------------------------------------------------------------

FONT_FAMILY = "Segoe UI"   # Windows; fallback ผ่าน CTk

FONT_TITLE  = (FONT_FAMILY, 15, "bold")
FONT_BODY   = (FONT_FAMILY, 13)
FONT_SMALL  = (FONT_FAMILY, 11)
FONT_TINY   = (FONT_FAMILY, 10)
FONT_MONO   = ("Consolas", 11)


# ---------------------------------------------------------------------------
# Sizes
# ---------------------------------------------------------------------------

THUMB_W = 320
THUMB_H = 180
CORNER  = 10   # border_radius default
PAD     = 10


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def platform_color(extractor: str) -> str:
    """คืน hex color ตาม extractor name"""
    for key, color in PLATFORM_COLORS.items():
        if key in extractor.lower():
            return color
    return DEFAULT_PLATFORM_COLOR

