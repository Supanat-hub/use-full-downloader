"""
core/downloader.py — Download queue, job management, yt-dlp download wrapper
"""
from __future__ import annotations

import threading
import uuid
from dataclasses import dataclass, field
from enum import Enum, auto
from pathlib import Path
from typing import Callable, Any

from core.utils import detect_ffmpeg, sanitize_filename, get_default_download_dir
from core.fetcher import FormatOption


# ---------------------------------------------------------------------------
# Enums & Data Classes
# ---------------------------------------------------------------------------

class JobStatus(Enum):
    PENDING   = auto()
    RUNNING   = auto()
    MERGING   = auto()
    DONE      = auto()
    CANCELLED = auto()
    ERROR     = auto()


@dataclass
class DownloadJob:
    """หนึ่งงานดาวน์โหลด"""
    url: str
    format_opt: FormatOption
    output_dir: Path
    title: str

    # ฟิลด์ที่คำนวณอัตโนมัติ
    job_id: str = field(default_factory=lambda: str(uuid.uuid4())[:8])
    status: JobStatus = JobStatus.PENDING

    # state ระหว่างโหลด (อัพเดทโดย progress_hook)
    progress: float = 0.0       # 0.0 – 1.0
    speed: float | None = None  # bytes/s
    downloaded: int = 0          # bytes
    total: int = 0               # bytes
    output_path: Path | None = None
    error_msg: str = ""

    # Callbacks (ตั้งค่าโดย DownloadQueue หลัง add_job)
    on_progress: Callable[["DownloadJob"], None] | None = None
    on_done: Callable[["DownloadJob"], None] | None = None
    on_error: Callable[["DownloadJob"], None] | None = None

    # internal
    _cancel_flag: bool = field(default=False, repr=False)
    _thread: Any = field(default=None, repr=False)

    def cancel(self) -> None:
        self._cancel_flag = True
        self.status = JobStatus.CANCELLED


# ---------------------------------------------------------------------------
# Download Queue
# ---------------------------------------------------------------------------

class DownloadQueue:
    """
    คิวดาวน์โหลดแบบ Sequential (ทีละงาน)
    Thread-safe: ใช้ Lock สำหรับ _jobs list
    """

    def __init__(self) -> None:
        self._jobs: list[DownloadJob] = []
        self._lock = threading.Lock()
        self._worker_thread: threading.Thread | None = None
        self._active_job: DownloadJob | None = None
        self._running = False
        self._ffmpeg_path: str | None = detect_ffmpeg()

        # Global callbacks (ถูกเรียกเมื่อ job เปลี่ยน state)
        self.on_job_progress: Callable[[DownloadJob], None] | None = None
        self.on_job_done: Callable[[DownloadJob], None] | None = None
        self.on_job_error: Callable[[DownloadJob], None] | None = None
        self.on_queue_empty: Callable[[], None] | None = None

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    @property
    def jobs(self) -> list[DownloadJob]:
        with self._lock:
            return list(self._jobs)

    @property
    def ffmpeg_available(self) -> bool:
        return self._ffmpeg_path is not None

    def set_ffmpeg_path(self, path: str | None) -> None:
        self._ffmpeg_path = path

    def add_job(self, job: DownloadJob) -> None:
        """เพิ่มงานเข้าคิว แล้วเริ่ม worker ถ้ายังไม่รัน"""
        job.on_progress = self.on_job_progress
        job.on_done = self.on_job_done
        job.on_error = self.on_job_error
        with self._lock:
            self._jobs.append(job)
        self._ensure_worker()

    def cancel_job(self, job_id: str) -> None:
        """ยกเลิกงานที่ pending หรือ running"""
        with self._lock:
            for job in self._jobs:
                if job.job_id == job_id:
                    job.cancel()
                    break

    def clear_finished(self) -> None:
        """ลบงานที่เสร็จ/ยกเลิก/error ออกจาก list"""
        with self._lock:
            self._jobs = [j for j in self._jobs if j.status in (JobStatus.PENDING, JobStatus.RUNNING, JobStatus.MERGING)]

    # ------------------------------------------------------------------
    # Worker
    # ------------------------------------------------------------------

    def _ensure_worker(self) -> None:
        if self._worker_thread and self._worker_thread.is_alive():
            return
        self._worker_thread = threading.Thread(target=self._worker_loop, daemon=True)
        self._worker_thread.start()

    def _worker_loop(self) -> None:
        while True:
            job = self._next_pending()
            if job is None:
                if self.on_queue_empty:
                    self.on_queue_empty()
                break
            self._active_job = job
            self._execute(job)
            self._active_job = None

    def _next_pending(self) -> DownloadJob | None:
        with self._lock:
            for job in self._jobs:
                if job.status == JobStatus.PENDING:
                    return job
        return None

    def _execute(self, job: DownloadJob) -> None:
        if job._cancel_flag:
            return

        job.status = JobStatus.RUNNING
        if job.on_progress:
            job.on_progress(job)

        try:
            from yt_dlp import YoutubeDL
        except ImportError:
            self._fail(job, "ไม่พบ yt-dlp")
            return

        # สร้างชื่อไฟล์ temp unique
        safe_title = sanitize_filename(job.title)
        temp_stem = f"{safe_title}_{job.job_id}"
        outtmpl = str(job.output_dir / f"{temp_stem}.%(ext)s")

        # กำหนด format string
        fmt_id = job.format_opt.format_id
        is_audio = job.format_opt.is_audio_only
        is_video_only = (
            not is_audio
            and job.format_opt.vcodec
            and job.format_opt.vcodec != "none"
            and (not job.format_opt.acodec or job.format_opt.acodec == "none")
        )

        if is_audio:
            fmt_str = fmt_id
        elif is_video_only and self._ffmpeg_path:
            # รวม video ความละเอียดที่เลือก + เสียงคุณภาพดีที่สุด (ffmpeg รวมไฟล์ให้อัตโนมัติ)
            fmt_str = f"{fmt_id}+bestaudio/best"
        else:
            fmt_str = fmt_id  # muxed stream

        ydl_opts: dict[str, Any] = {
            "quiet": True,
            "no_warnings": True,
            "format": fmt_str,
            "outtmpl": outtmpl,
            "merge_output_format": "mp4",
            "progress_hooks": [self._make_progress_hook(job)],
            "postprocessor_hooks": [self._make_pp_hook(job)],
            "noplaylist": True,  # แต่ละ job คือ video เดี่ยว
        }

        if self._ffmpeg_path:
            ydl_opts["ffmpeg_location"] = self._ffmpeg_path

        try:
            if job._cancel_flag:
                return
            with YoutubeDL(ydl_opts) as ydl:
                ydl.download([job.url])
        except Exception as e:
            if job._cancel_flag:
                job.status = JobStatus.CANCELLED
                return
            msg = str(e)
            if "No space left" in msg or "Errno 28" in msg:
                self._fail(job, "พื้นที่เก็บข้อมูลไม่เพียงพอ")
            else:
                self._fail(job, f"{msg[:160]}")
            return

        if job.status not in (JobStatus.DONE, JobStatus.ERROR, JobStatus.CANCELLED):
            # ค้นหาไฟล์ผลลัพธ์
            result = self._find_output_file(job.output_dir, temp_stem)
            if result:
                job.output_path = result
                job.status = JobStatus.DONE
                if job.on_done:
                    job.on_done(job)
            else:
                self._fail(job, "ไม่พบไฟล์ผลลัพธ์")

    def _make_progress_hook(self, job: DownloadJob) -> Callable[[dict], None]:
        def hook(d: dict) -> None:
            if job._cancel_flag:
                raise Exception("Download cancelled by user")

            status = d.get("status")
            if status == "downloading":
                job.downloaded = d.get("downloaded_bytes", 0)
                total = d.get("total_bytes") or d.get("total_bytes_estimate") or 0
                job.total = total
                job.speed = d.get("speed")
                if total > 0:
                    job.progress = job.downloaded / total
                if job.on_progress:
                    job.on_progress(job)

            elif status == "finished":
                job.progress = 1.0
                fname = d.get("filename")
                if fname:
                    job.output_path = Path(fname)

        return hook

    def _make_pp_hook(self, job: DownloadJob) -> Callable[[dict], None]:
        def hook(d: dict) -> None:
            if d.get("status") == "started":
                postprocessor = d.get("postprocessor", "")
                if "Merger" in postprocessor or "FFmpeg" in postprocessor:
                    job.status = JobStatus.MERGING
                    if job.on_progress:
                        job.on_progress(job)

        return hook

    def _find_output_file(self, output_dir: Path, stem: str) -> Path | None:
        """ค้นหาไฟล์ที่มี stem ตรงกันใน output_dir"""
        for ext in ["mp4", "mkv", "webm", "m4a", "mp3", "opus", "flac", "wav", "ogg"]:
            candidate = output_dir / f"{stem}.{ext}"
            if candidate.exists():
                return candidate
        # fallback: glob
        matches = list(output_dir.glob(f"{stem}.*"))
        if matches:
            return matches[0]
        return None

    def _fail(self, job: DownloadJob, msg: str) -> None:
        job.status = JobStatus.ERROR
        job.error_msg = msg
        if job.on_error:
            job.on_error(job)

