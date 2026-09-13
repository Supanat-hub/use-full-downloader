"""
tests/test_downloader.py — Unit tests for core/downloader.py
"""
import time
import threading
from pathlib import Path
from unittest.mock import MagicMock, patch, call
import pytest

from core.downloader import DownloadJob, DownloadQueue, JobStatus
from core.fetcher import FormatOption


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------

def _make_fmt(is_audio=False, format_id="137", ext="mp4"):
    return FormatOption(
        format_id=format_id,
        label="mp4 – 1080p",
        ext=ext,
        is_audio_only=is_audio,
        height=None if is_audio else 1080,
        filesize=None,
        vcodec=None if is_audio else "avc1",
        acodec="mp4a" if not is_audio else "opus",
        tbr=None,
        abr=128.0 if is_audio else None,
    )


def _make_job(tmp_path, **kwargs) -> DownloadJob:
    defaults = dict(
        url="https://example.com/video",
        format_opt=_make_fmt(),
        output_dir=tmp_path,
        title="Test Video",
    )
    defaults.update(kwargs)
    return DownloadJob(**defaults)


# ---------------------------------------------------------------------------
# DownloadJob
# ---------------------------------------------------------------------------

class TestDownloadJob:
    def test_default_status_is_pending(self, tmp_path):
        job = _make_job(tmp_path)
        assert job.status == JobStatus.PENDING

    def test_cancel_sets_cancelled(self, tmp_path):
        job = _make_job(tmp_path)
        job.cancel()
        assert job.status == JobStatus.CANCELLED
        assert job._cancel_flag is True

    def test_unique_job_ids(self, tmp_path):
        ids = {_make_job(tmp_path).job_id for _ in range(50)}
        assert len(ids) == 50

    def test_progress_default_zero(self, tmp_path):
        job = _make_job(tmp_path)
        assert job.progress == 0.0


# ---------------------------------------------------------------------------
# DownloadQueue
# ---------------------------------------------------------------------------

class TestDownloadQueue:
    def test_add_job_appears_in_jobs(self, tmp_path):
        q = DownloadQueue()
        job = _make_job(tmp_path)
        with patch.object(q, "_ensure_worker"):  # ไม่รัน worker จริง
            q.add_job(job)
        assert job in q.jobs

    def test_cancel_job_by_id(self, tmp_path):
        q = DownloadQueue()
        job = _make_job(tmp_path)
        with patch.object(q, "_ensure_worker"):
            q.add_job(job)
        q.cancel_job(job.job_id)
        assert job.status == JobStatus.CANCELLED

    def test_clear_finished_removes_done_jobs(self, tmp_path):
        q = DownloadQueue()
        job = _make_job(tmp_path)
        job.status = JobStatus.DONE
        with patch.object(q, "_ensure_worker"):
            q.add_job(job)
        q.clear_finished()
        assert job not in q.jobs

    def test_ffmpeg_available_false_when_not_found(self, tmp_path):
        with patch("core.downloader.detect_ffmpeg", return_value=None):
            q = DownloadQueue()
        assert q.ffmpeg_available is False

    def test_set_ffmpeg_path(self, tmp_path):
        q = DownloadQueue()
        q.set_ffmpeg_path("/usr/bin/ffmpeg")
        assert q._ffmpeg_path == "/usr/bin/ffmpeg"
        assert q.ffmpeg_available is True

    def test_progress_callback_called(self, tmp_path):
        """ทดสอบว่า on_job_progress ถูกเรียกผ่าน hook"""
        q = DownloadQueue()
        job = _make_job(tmp_path, format_opt=_make_fmt(is_audio=True, format_id="140", ext="m4a"))
        progress_calls = []

        q.on_job_progress = lambda j: progress_calls.append(j.progress)

        # mock yt-dlp ให้เรียก hook จำลอง
        done_event = threading.Event()

        def fake_ydl_download(urls):
            # จำลอง progress hook: downloading → finished
            hook = ydl_opts_capture["progress_hooks"][0]
            hook({
                "status": "downloading",
                "downloaded_bytes": 500_000,
                "total_bytes": 1_000_000,
                "speed": 100_000,
            })
            hook({
                "status": "finished",
                "filename": str(tmp_path / f"Test_Video_{job.job_id}.m4a"),
            })
            # สร้างไฟล์จริงเพื่อ _find_output_file
            (tmp_path / f"Test Video_{job.job_id}.m4a").touch()
            done_event.set()

        ydl_opts_capture = {}

        class FakeYDL:
            def __init__(self, opts):
                ydl_opts_capture.update(opts)
                self._opts = opts
            def __enter__(self): return self
            def __exit__(self, *a): pass
            def download(self, urls): fake_ydl_download(urls)

        with patch("yt_dlp.YoutubeDL", FakeYDL):
            q.add_job(job)
            done_event.wait(timeout=5)
            time.sleep(0.1)  # ให้ callback ทำงานเสร็จ

        assert len(progress_calls) > 0
        assert 0.5 in progress_calls  # 500k/1M = 0.5

    def test_error_callback_called_on_exception(self, tmp_path):
        q = DownloadQueue()
        job = _make_job(tmp_path, format_opt=_make_fmt(is_audio=True, format_id="140", ext="m4a"))
        error_calls = []
        done_event = threading.Event()

        def on_error(j):
            error_calls.append(j.error_msg)
            done_event.set()

        q.on_job_error = on_error

        class BrokenYDL:
            def __init__(self, opts): pass
            def __enter__(self): return self
            def __exit__(self, *a): pass
            def download(self, urls): raise Exception("Network error")

        with patch("yt_dlp.YoutubeDL", BrokenYDL):
            q.add_job(job)
            done_event.wait(timeout=5)

        assert len(error_calls) == 1
        assert "Network error" in error_calls[0] or "❌" in error_calls[0]
        assert job.status == JobStatus.ERROR

