"""
main.py — Entry point for use-full-downloader
Usage:
    python main.py
    python main.py --url "https://youtube.com/watch?v=..."
"""
from __future__ import annotations

import argparse
import sys


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="use-full-downloader — download video/audio from 1000+ sites"
    )
    parser.add_argument(
        "--url", "-u",
        type=str,
        default=None,
        help="URL to load on startup",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()

    try:
        import customtkinter  # noqa: F401
    except ImportError:
        print("[Error] ขาด customtkinter — รัน: pip install -r requirements.txt", file=sys.stderr)
        sys.exit(1)

    try:
        import yt_dlp  # noqa: F401
    except ImportError:
        print("[Error] ขาด yt-dlp — รัน: pip install -r requirements.txt", file=sys.stderr)
        sys.exit(1)

    from ui.app import App

    app = App(initial_url=args.url)
    app.mainloop()


if __name__ == "__main__":
    main()

