"""
tests/test_utils.py — Unit tests for core/utils.py
"""
import pytest
from pathlib import Path
from unittest.mock import patch, MagicMock

from core.utils import (
    sanitize_filename,
    fmt_speed,
    fmt_size,
    fmt_duration,
    detect_ffmpeg,
    open_file,
    open_folder,
)


# ---------------------------------------------------------------------------
# sanitize_filename
# ---------------------------------------------------------------------------

class TestSanitizeFilename:
    def test_removes_windows_forbidden_chars(self):
        result = sanitize_filename('my:video?"<test>|file\\name')
        for ch in r'\/*?:"<>|':
            assert ch not in result

    def test_collapses_whitespace(self):
        result = sanitize_filename("hello   world\t\ttest")
        assert "  " not in result

    def test_strips_leading_trailing_dots(self):
        assert not sanitize_filename("...myfile...").startswith(".")
        assert not sanitize_filename("...myfile...").endswith(".")

    def test_empty_string_returns_fallback(self):
        assert sanitize_filename("") == "download"
        assert sanitize_filename("   ") == "download"
        assert sanitize_filename(":::") == "download"

    def test_truncates_long_name(self):
        long_name = "a" * 200
        result = sanitize_filename(long_name, max_length=50)
        assert len(result.encode("utf-8")) <= 50

    def test_unicode_safe(self):
        result = sanitize_filename("วิดีโอ ทดสอบ 🎬")
        assert len(result) > 0

    def test_normal_name_unchanged(self):
        assert sanitize_filename("my_video_2024") == "my_video_2024"

    def test_newlines_replaced(self):
        result = sanitize_filename("line1\nline2\r\nline3")
        assert "\n" not in result
        assert "\r" not in result


# ---------------------------------------------------------------------------
# fmt_speed
# ---------------------------------------------------------------------------

class TestFmtSpeed:
    def test_none_returns_dash(self):
        assert fmt_speed(None) == "—"

    def test_negative_returns_dash(self):
        assert fmt_speed(-5) == "—"

    def test_bytes_per_sec(self):
        assert "B/s" in fmt_speed(512)

    def test_kilobytes_per_sec(self):
        result = fmt_speed(2048)
        assert "KB/s" in result

    def test_megabytes_per_sec(self):
        result = fmt_speed(3.5 * 1024 * 1024)
        assert "MB/s" in result
        assert "3.5" in result

    def test_gigabytes_per_sec(self):
        result = fmt_speed(2 * 1024 ** 3)
        assert "GB/s" in result

    def test_zero_returns_bytes(self):
        result = fmt_speed(0)
        assert "B/s" in result


# ---------------------------------------------------------------------------
# fmt_size
# ---------------------------------------------------------------------------

class TestFmtSize:
    def test_none_returns_dash(self):
        assert fmt_size(None) == "—"

    def test_zero_returns_dash(self):
        assert fmt_size(0) == "—"

    def test_bytes(self):
        assert "B" in fmt_size(500)

    def test_megabytes(self):
        result = fmt_size(10 * 1024 * 1024)
        assert "MB" in result

    def test_gigabytes(self):
        result = fmt_size(2 * 1024 ** 3)
        assert "GB" in result


# ---------------------------------------------------------------------------
# fmt_duration
# ---------------------------------------------------------------------------

class TestFmtDuration:
    def test_none_returns_dash(self):
        assert fmt_duration(None) == "—"

    def test_zero_returns_dash(self):
        assert fmt_duration(0) == "—"

    def test_seconds_only(self):
        assert fmt_duration(45) == "0:45"

    def test_minutes_and_seconds(self):
        assert fmt_duration(125) == "2:05"

    def test_hours(self):
        assert fmt_duration(3661) == "1:01:01"

    def test_padding(self):
        result = fmt_duration(61)
        assert result == "1:01"


# ---------------------------------------------------------------------------
# detect_ffmpeg
# ---------------------------------------------------------------------------

class TestDetectFfmpeg:
    def test_returns_none_when_not_found(self):
        with patch("shutil.which", return_value=None), \
             patch("os.path.isfile", return_value=False):
            result = detect_ffmpeg()
            assert result is None

    def test_finds_via_path(self):
        with patch("shutil.which", return_value="/usr/bin/ffmpeg"):
            result = detect_ffmpeg()
            assert result == "/usr/bin/ffmpeg"

    def test_finds_windows_path(self):
        with patch("shutil.which", return_value=None), \
             patch("os.path.isfile", return_value=True), \
             patch("sys.platform", "win32"):
            result = detect_ffmpeg()
            assert result is not None
            assert "ffmpeg" in result.lower()


# ---------------------------------------------------------------------------
# open_file & open_folder
# ---------------------------------------------------------------------------

class TestOpenFileAndFolder:
    def test_open_file_returns_false_if_missing(self, tmp_path):
        fake_file = tmp_path / "nonexistent.mp4"
        assert open_file(fake_file) is False

    def test_open_folder_returns_false_if_missing(self, tmp_path):
        fake_folder = tmp_path / "nonexistent_folder"
        assert open_folder(fake_folder) is False

    def test_open_file_invokes_launcher(self, tmp_path):
        real_file = tmp_path / "test.mp4"
        real_file.write_text("dummy")
        with patch("os.startfile", create=True) as mock_startfile, \
             patch("sys.platform", "win32"):
            assert open_file(real_file) is True
            mock_startfile.assert_called_once_with(str(real_file.resolve()))

    def test_open_folder_invokes_explorer(self, tmp_path):
        real_file = tmp_path / "test.mp4"
        real_file.write_text("dummy")
        with patch("subprocess.Popen") as mock_popen, \
             patch("sys.platform", "win32"):
            assert open_folder(real_file) is True
            mock_popen.assert_called_once()


