"""
tests/test_fetcher.py — Unit tests for core/fetcher.py
"""
import pytest
from unittest.mock import MagicMock, patch
from core.fetcher import parse_formats, Fetcher, FormatOption, MediaInfo


# ---------------------------------------------------------------------------
# Fixtures: raw yt-dlp format dicts
# ---------------------------------------------------------------------------

def _video_fmt(fid, height, ext, vcodec="avc1", acodec="none", tbr=None):
    return {
        "format_id": fid, "height": height, "ext": ext,
        "vcodec": vcodec, "acodec": acodec, "tbr": tbr,
        "filesize": 10_000_000,
    }

def _audio_fmt(fid, ext, acodec="mp4a", abr=128.0):
    return {
        "format_id": fid, "height": None, "ext": ext,
        "vcodec": "none", "acodec": acodec, "abr": abr,
        "filesize": 3_000_000,
    }

def _muxed_fmt(fid, height, ext, vcodec="avc1", acodec="mp4a"):
    return {
        "format_id": fid, "height": height, "ext": ext,
        "vcodec": vcodec, "acodec": acodec,
        "filesize": 50_000_000, "tbr": 2000.0,
    }


SAMPLE_FORMATS = [
    _video_fmt("137", 1080, "mp4", tbr=4000),
    _video_fmt("136", 720, "mp4", tbr=2000),
    _video_fmt("247", 720, "webm", tbr=1800),
    _audio_fmt("140", "m4a", abr=128.0),
    _audio_fmt("251", "webm", abr=160.0),
    _muxed_fmt("22", 720, "mp4"),
]


# ---------------------------------------------------------------------------
# parse_formats
# ---------------------------------------------------------------------------

class TestParseFormats:
    def _info(self, fmts):
        return {"formats": fmts}

    def test_returns_list_of_format_options(self):
        result = parse_formats(self._info(SAMPLE_FORMATS))
        assert all(isinstance(f, FormatOption) for f in result)

    def test_identifies_audio_only(self):
        result = parse_formats(self._info(SAMPLE_FORMATS))
        audio = [f for f in result if f.is_audio_only]
        assert len(audio) >= 1

    def test_identifies_video_only(self):
        result = parse_formats(self._info(SAMPLE_FORMATS))
        video = [f for f in result if not f.is_audio_only]
        assert len(video) >= 1

    def test_sorted_best_first(self):
        result = parse_formats(self._info(SAMPLE_FORMATS))
        # ตรวจว่าไม่มี format resolution ต่ำกว่าตามก่อน format resolution สูงกว่า
        heights = [f.height for f in result if f.height]
        for i in range(len(heights) - 1):
            assert heights[i] >= heights[i + 1]

    def test_deduplicates_same_height_ext(self):
        # สอง format เดียวกัน ext+height แต่ format_id ต่างกัน → เก็บแค่ดีที่สุด
        fmts = [
            _video_fmt("100", 1080, "mp4", tbr=3000),
            _video_fmt("200", 1080, "mp4", tbr=5000),  # ดีกว่า → ควรชนะ
        ]
        result = parse_formats(self._info(fmts))
        mp4_1080 = [f for f in result if f.height == 1080 and f.ext == "mp4" and not f.is_audio_only]
        assert len(mp4_1080) == 1
        assert mp4_1080[0].format_id == "200"

    def test_empty_formats(self):
        result = parse_formats({"formats": []})
        assert result == []

    def test_skips_formats_missing_id_or_ext(self):
        fmts = [{"height": 720}]  # ไม่มี format_id หรือ ext
        result = parse_formats({"formats": fmts})
        assert result == []

    def test_resolution_label_for_video(self):
        result = parse_formats(self._info([_video_fmt("137", 1080, "mp4")]))
        video = [f for f in result if f.height == 1080]
        assert video[0].resolution_label == "1080p"

    def test_resolution_label_for_audio(self):
        result = parse_formats(self._info([_audio_fmt("140", "m4a", abr=128.0)]))
        audio = [f for f in result if f.is_audio_only]
        assert "128" in audio[0].resolution_label


# ---------------------------------------------------------------------------
# Fetcher
# ---------------------------------------------------------------------------

class TestFetcher:
    def test_calls_on_error_for_bad_url(self):
        fetcher = Fetcher()
        on_success = MagicMock()
        on_error = MagicMock()

        with patch("yt_dlp.YoutubeDL") as MockYDL:
            instance = MockYDL.return_value.__enter__.return_value
            instance.extract_info.side_effect = Exception("Unsupported URL: https://bad")
            t = fetcher.fetch("https://bad", on_success, on_error)
            t.join(timeout=5)

        on_error.assert_called_once()
        on_success.assert_not_called()
        assert "URL" in on_error.call_args[0][0] or "ข้อผิดพลาด" in on_error.call_args[0][0]

    def test_calls_on_success_with_media_info(self):
        fetcher = Fetcher()
        on_success = MagicMock()
        on_error = MagicMock()

        mock_info = {
            "title": "Test Video",
            "uploader": "Test Channel",
            "duration": 120,
            "thumbnail": "https://example.com/thumb.jpg",
            "extractor_key": "Youtube",
            "extractor": "youtube",
            "webpage_url": "https://youtube.com/watch?v=test",
            "_type": "video",
            "formats": SAMPLE_FORMATS,
        }

        with patch("yt_dlp.YoutubeDL") as MockYDL:
            instance = MockYDL.return_value.__enter__.return_value
            instance.extract_info.return_value = mock_info
            t = fetcher.fetch("https://youtube.com/watch?v=test", on_success, on_error)
            t.join(timeout=5)

        on_success.assert_called_once()
        on_error.assert_not_called()
        media: MediaInfo = on_success.call_args[0][0]
        assert media.title == "Test Video"
        assert media.uploader == "Test Channel"
        assert media.duration == 120
        assert len(media.formats) > 0

    def test_playlist_sets_is_playlist(self):
        fetcher = Fetcher()
        on_success = MagicMock()
        on_error = MagicMock()

        mock_info = {
            "title": "Test Playlist",
            "uploader": "Channel",
            "duration": None,
            "thumbnail": None,
            "extractor_key": "YoutubeTab",
            "extractor": "youtube",
            "webpage_url": "https://youtube.com/playlist?list=abc",
            "_type": "playlist",
            "playlist_count": 5,
            "formats": [],
            "entries": [
                {"title": f"Video {i}", "url": f"https://youtube.com/watch?v={i}"}
                for i in range(5)
            ],
        }

        with patch("yt_dlp.YoutubeDL") as MockYDL:
            instance = MockYDL.return_value.__enter__.return_value
            instance.extract_info.return_value = mock_info
            t = fetcher.fetch("https://youtube.com/playlist?list=abc", on_success, on_error)
            t.join(timeout=5)

        on_success.assert_called_once()
        media: MediaInfo = on_success.call_args[0][0]
        assert media.is_playlist is True
        assert media.playlist_count == 5

