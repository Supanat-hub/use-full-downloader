use crate::queue::job::{DownloadJob, JobStatus};
use crate::queue::win_job::ProcessGuard;
use crate::ytdlp::{
    build_download_args, classify_stderr, parse_telemetry_line, DownloadRequest, ErrorKind,
    TelemetryEvent,
};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;

pub type EmitFn = Arc<dyn Fn(DownloadJob) + Send + Sync>;
pub type YtDlpResolver = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;
type CommandFactory = Arc<dyn Fn(&Path, &[String]) -> Command + Send + Sync>;

pub(crate) const MAX_STDERR_BYTES: usize = 16 * 1024;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(80);
const STDERR_READ_CHUNK_BYTES: usize = 2048;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct BoundedBuffer {
    bytes: VecDeque<u8>,
    limit: usize,
}

impl BoundedBuffer {
    fn new(limit: usize) -> Self {
        Self {
            bytes: VecDeque::new(),
            limit,
        }
    }

    fn push(&mut self, chunk: &[u8]) {
        if self.limit == 0 || chunk.is_empty() {
            return;
        }

        let mut truncated = false;
        if chunk.len() >= self.limit {
            self.bytes.clear();
            let start = chunk.len() - self.limit;
            self.bytes.extend(&chunk[start..]);
            truncated = start > 0;
        } else {
            let overflow = (self.bytes.len() + chunk.len()).saturating_sub(self.limit);
            if overflow > 0 {
                self.bytes.drain(..overflow);
                truncated = true;
            }
            self.bytes.extend(chunk);
        }

        if truncated {
            while matches!(self.bytes.front(), Some(&b) if (b & 0xC0) == 0x80) {
                self.bytes.pop_front();
            }
        }
    }

    fn into_lossy_string(mut self) -> String {
        String::from_utf8_lossy(self.bytes.make_contiguous()).into_owned()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.bytes.len()
    }
}

struct GateState {
    active: usize,
    limit: usize,
}

struct ConcurrencyGate {
    state: Mutex<GateState>,
    notify: Notify,
}

impl ConcurrencyGate {
    fn new(max_concurrent: u8) -> Self {
        Self {
            state: Mutex::new(GateState {
                active: 0,
                limit: max_concurrent.clamp(1, 4) as usize,
            }),
            notify: Notify::new(),
        }
    }

    fn set_limit(&self, n: u8) {
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.limit = n.clamp(1, 4) as usize;
        }
        self.notify.notify_waiters();
    }

    fn limit(&self) -> u8 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).limit as u8
    }

    async fn acquire(
        self: &Arc<Self>,
        cancel_rx: &mut watch::Receiver<bool>,
    ) -> Option<PermitGuard> {
        loop {
            // Enable the waiter before checking state so a concurrent release/resize cannot miss us.
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if *cancel_rx.borrow() {
                    return None;
                }
                if st.active < st.limit {
                    st.active += 1;
                    return Some(PermitGuard {
                        gate: Arc::clone(self),
                    });
                }
            }

            tokio::select! {
                _ = notified => {}
                changed = cancel_rx.changed() => {
                    if changed.is_err() || *cancel_rx.borrow() {
                        return None;
                    }
                }
            }
        }
    }

    fn release(&self) {
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.active = st.active.saturating_sub(1);
        }
        self.notify.notify_waiters();
    }
}

struct PermitGuard {
    gate: Arc<ConcurrencyGate>,
}

impl Drop for PermitGuard {
    fn drop(&mut self) {
        self.gate.release();
    }
}

struct JobEntry {
    job: DownloadJob,
    cancel_tx: watch::Sender<bool>,
    seq: u64,
}

struct Inner {
    jobs: Mutex<Vec<JobEntry>>,
    handles: Mutex<HashMap<String, JoinHandle<()>>>,
    emit_gate: Mutex<HashMap<String, u64>>,
    gate: Arc<ConcurrencyGate>,
    emit_fn: EmitFn,
    ytdlp_resolver: RwLock<YtDlpResolver>,
    command_factory: CommandFactory,
}

fn default_command_factory(program: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

fn compute_progress(status: &str, downloaded: u64, total: Option<u64>) -> Option<f64> {
    if status == "finished" {
        return Some(100.0);
    }
    let total = total.filter(|&t| t > 0)?;
    Some(((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0))
}

fn format_error_message(kind: ErrorKind, exit_code: Option<i32>) -> String {
    match kind {
        ErrorKind::ExtractorBroken => "yt-dlp extractor failed to parse media".to_string(),
        ErrorKind::AuthRequired => "Authentication or cookies required".to_string(),
        ErrorKind::CookieAccessError => "Failed to read browser cookie database".to_string(),
        ErrorKind::RateLimited => "Rate limited by remote host".to_string(),
        ErrorKind::NetworkError => "Network error during download".to_string(),
        ErrorKind::DiskFull => "Not enough disk space".to_string(),
        ErrorKind::UnsupportedJsRuntimeFlag => {
            "Installed yt-dlp does not support --js-runtimes".to_string()
        }
        ErrorKind::Cancelled => "Download cancelled".to_string(),
        ErrorKind::Unknown => match exit_code {
            Some(code) => format!("yt-dlp exited with code {code}"),
            None => "yt-dlp terminated unexpectedly".to_string(),
        },
    }
}

async fn wait_for_cancel(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}

fn is_cancelled(inner: &Inner, job_id: &str, cancel_rx: &watch::Receiver<bool>) -> bool {
    if *cancel_rx.borrow() {
        return true;
    }
    let jobs = inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
    jobs.iter()
        .find(|e| e.job.id == job_id)
        .is_some_and(|e| e.job.status == JobStatus::Cancelled)
}

fn emit_snapshot(inner: &Inner, seq: u64, job: DownloadJob) {
    let mut gate = inner.emit_gate.lock().unwrap_or_else(|e| e.into_inner());
    let still_present = inner
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|e| e.job.id == job.id);
    if !still_present {
        return;
    }
    let last_seq = gate.get(&job.id).copied().unwrap_or(0);
    if last_seq >= seq {
        return;
    }
    gate.insert(job.id.clone(), seq);
    (inner.emit_fn)(job);
}

fn mark_cancelled(entry: &mut JobEntry) -> (u64, DownloadJob) {
    entry.cancel_tx.send_replace(true);
    entry.job.status = JobStatus::Cancelled;
    entry.job.speed = None;
    entry.job.eta = None;
    entry.job.stream_label = None;
    entry.seq += 1;
    (entry.seq, entry.job.clone())
}

fn update_job<F>(inner: &Inner, job_id: &str, mutate: F) -> Option<DownloadJob>
where
    F: FnOnce(&mut DownloadJob) -> bool,
{
    let emitted = {
        let mut jobs = inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let entry = jobs.iter_mut().find(|e| e.job.id == job_id)?;
        if !entry.job.status.is_active() || *entry.cancel_tx.borrow() {
            return None;
        }
        let should_emit = mutate(&mut entry.job);
        if !should_emit {
            return None;
        }
        entry.seq += 1;
        Some((entry.seq, entry.job.clone()))
    };
    if let Some((seq, job)) = emitted {
        emit_snapshot(inner, seq, job.clone());
        return Some(job);
    }
    None
}

fn fail_job(inner: &Inner, job_id: &str, kind: ErrorKind, message: String, raw_stderr: String) {
    update_job(inner, job_id, |job| {
        job.status = JobStatus::Failed {
            kind,
            message,
            raw_stderr,
        };
        job.speed = None;
        job.eta = None;
        job.stream_label = None;
        true
    });
}

fn apply_telemetry_event(
    inner: &Inner,
    job_id: &str,
    event: TelemetryEvent,
    last_progress_emit: &mut Option<Instant>,
    saw_stream_finished: &mut bool,
) {
    update_job(inner, job_id, |job| match event {
        TelemetryEvent::Progress {
            status,
            downloaded,
            total,
            speed,
            eta,
            vcodec,
            acodec,
        } => {
            let status_changed = job.status != JobStatus::Downloading;
            if status_changed {
                job.status = JobStatus::Downloading;
            }

            let stream_advanced =
                job.stream_index == 0 || (*saw_stream_finished && status != "finished");
            if stream_advanced {
                job.stream_index = job.stream_index.saturating_add(1);
                *saw_stream_finished = false;
            }

            let prev_label = job.stream_label.clone();
            let v_present = vcodec
                .as_deref()
                .is_some_and(|v| !v.eq_ignore_ascii_case("none"));
            let a_present = acodec
                .as_deref()
                .is_some_and(|a| !a.eq_ignore_ascii_case("none"));
            let v_none = vcodec
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("none"));
            let a_none = acodec
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case("none"));
            if v_present && a_none {
                job.stream_label = Some("วิดีโอ".to_string());
            } else if a_present && v_none {
                job.stream_label = Some("เสียง".to_string());
            } else if v_present && a_present {
                job.stream_label = None;
            }
            let label_changed = job.stream_label != prev_label;

            job.downloaded = downloaded;
            job.total = total;
            if status == "finished" {
                job.progress = 100.0;
                job.speed = None;
                job.eta = None;
                *saw_stream_finished = true;
            } else {
                job.speed = speed;
                job.eta = eta;
                if let Some(pct) = compute_progress(&status, downloaded, total) {
                    job.progress = pct;
                }
            }

            let now = Instant::now();
            let should_emit = status_changed
                || stream_advanced
                || label_changed
                || status == "finished"
                || last_progress_emit
                    .is_none_or(|last| now.duration_since(last) >= PROGRESS_EMIT_INTERVAL);
            if should_emit {
                *last_progress_emit = Some(now);
            }
            should_emit
        }
        TelemetryEvent::PostProcess { name, .. } => {
            let status_changed = job.status != JobStatus::PostProcessing;
            let next_label = if name.is_empty() { None } else { Some(name) };
            let label_changed = job.stream_label != next_label;
            job.status = JobStatus::PostProcessing;
            job.stream_label = next_label;
            job.speed = None;
            job.eta = None;
            status_changed || label_changed
        }
        TelemetryEvent::OutputFile(path) => {
            job.output_path = Some(path);
            true
        }
        TelemetryEvent::Title(title) => {
            let trimmed = title.trim();
            if !trimmed.is_empty()
                && (job.title == job.url
                    || job.title.starts_with("http://")
                    || job.title.starts_with("https://"))
            {
                job.title = trimmed.to_string();
                true
            } else {
                false
            }
        }
    });
}

async fn run_job(inner: Arc<Inner>, job_id: String, mut cancel_rx: watch::Receiver<bool>) {
    run_job_inner(&inner, &job_id, &mut cancel_rx).await;
    inner
        .handles
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&job_id);
}

async fn run_job_inner(inner: &Arc<Inner>, job_id: &str, cancel_rx: &mut watch::Receiver<bool>) {
    let Some(_permit) = inner.gate.acquire(cancel_rx).await else {
        return;
    };

    if is_cancelled(inner, job_id, cancel_rx) {
        return;
    }

    let Some(mut req) = ({
        let jobs = inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.iter()
            .find(|e| e.job.id == job_id)
            .map(|e| e.job.request.clone())
    }) else {
        return;
    };

    update_job(inner, job_id, |job| {
        job.status = JobStatus::Fetching;
        true
    });

    let mut retried_without_js_flag = false;

    loop {
        if is_cancelled(inner, job_id, cancel_rx) {
            return;
        }

        let resolver = inner
            .ytdlp_resolver
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(ytdlp_path) = resolver() else {
            fail_job(
                inner,
                job_id,
                ErrorKind::Unknown,
                "yt-dlp executable not found".to_string(),
                String::new(),
            );
            return;
        };

        let args = build_download_args(&req);
        let mut cmd = (inner.command_factory)(&ytdlp_path, &args);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                fail_job(
                    inner,
                    job_id,
                    ErrorKind::Unknown,
                    format!("Failed to launch yt-dlp: {err}"),
                    String::new(),
                );
                return;
            }
        };

        let guard = match ProcessGuard::new() {
            Ok(guard) => {
                if let Err(err) = guard.assign_process(&child) {
                    // On very fast exits, Windows may reject assigning a terminated process handle.
                    if !matches!(child.try_wait(), Ok(Some(_))) {
                        let _ = child.start_kill();
                        let _ = child.wait().await;
                        fail_job(
                            inner,
                            job_id,
                            ErrorKind::Unknown,
                            format!("Failed to attach process guard: {err}"),
                            String::new(),
                        );
                        return;
                    }
                    None
                } else {
                    Some(guard)
                }
            }
            Err(err) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                fail_job(
                    inner,
                    job_id,
                    ErrorKind::Unknown,
                    format!("Failed to create process guard: {err}"),
                    String::new(),
                );
                return;
            }
        };

        let stdout_task = child.stdout.take().map(|stdout| {
            let inner = Arc::clone(inner);
            let job_id = job_id.to_string();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout);
                let mut buf = Vec::with_capacity(512);
                let mut last_progress_emit = None;
                let mut saw_stream_finished = false;
                loop {
                    buf.clear();
                    match reader.read_until(b'\n', &mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&buf);
                            if let Some(event) = parse_telemetry_line(&line) {
                                apply_telemetry_event(
                                    &inner,
                                    &job_id,
                                    event,
                                    &mut last_progress_emit,
                                    &mut saw_stream_finished,
                                );
                            }
                        }
                    }
                }
            })
        });

        let stderr_task = child.stderr.take().map(|mut stderr| {
            tokio::spawn(async move {
                let mut ring = BoundedBuffer::new(MAX_STDERR_BYTES);
                let mut chunk = [0u8; STDERR_READ_CHUNK_BYTES];
                loop {
                    match stderr.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => ring.push(&chunk[..n]),
                    }
                }
                ring.into_lossy_string()
            })
        });

        let wait_outcome = tokio::select! {
            res = child.wait() => Some(res),
            _ = wait_for_cancel(cancel_rx) => None,
        };

        let Some(wait_res) = wait_outcome else {
            drop(guard);
            let _ = child.start_kill();
            let _ = child.wait().await;
            if let Some(task) = stdout_task {
                task.abort();
            }
            if let Some(task) = stderr_task {
                task.abort();
            }
            return;
        };

        drop(guard);

        if let Some(task) = stdout_task {
            let _ = task.await;
        }
        let raw_stderr = match stderr_task {
            Some(task) => task.await.unwrap_or_default(),
            None => String::new(),
        };

        if is_cancelled(inner, job_id, cancel_rx) {
            return;
        }

        match wait_res {
            Ok(status) if status.success() => {
                update_job(inner, job_id, |job| {
                    job.status = JobStatus::Done;
                    job.progress = 100.0;
                    job.speed = None;
                    job.eta = None;
                    job.stream_label = None;
                    true
                });
                return;
            }
            Ok(status) => {
                let kind = classify_stderr(&raw_stderr);
                if kind == ErrorKind::UnsupportedJsRuntimeFlag
                    && !req.disable_js_runtime_flag
                    && !retried_without_js_flag
                {
                    retried_without_js_flag = true;
                    req.disable_js_runtime_flag = true;
                    update_job(inner, job_id, |job| {
                        job.request.disable_js_runtime_flag = true;
                        false
                    });
                    continue;
                }
                fail_job(
                    inner,
                    job_id,
                    kind,
                    format_error_message(kind, status.code()),
                    raw_stderr,
                );
                return;
            }
            Err(err) => {
                fail_job(
                    inner,
                    job_id,
                    ErrorKind::Unknown,
                    format!("Failed waiting for yt-dlp: {err}"),
                    raw_stderr,
                );
                return;
            }
        }
    }
}

pub struct QueueScheduler {
    inner: Arc<Inner>,
}

impl QueueScheduler {
    pub fn new(max_concurrent: u8, emit_fn: EmitFn) -> Self {
        let default_resolver: YtDlpResolver =
            Arc::new(|| crate::tools::resolver::system_path_lookup("yt-dlp"));
        Self::new_with_resolver(max_concurrent, emit_fn, default_resolver)
    }

    pub fn new_with_resolver(
        max_concurrent: u8,
        emit_fn: EmitFn,
        ytdlp_resolver: YtDlpResolver,
    ) -> Self {
        Self::build(
            max_concurrent,
            emit_fn,
            ytdlp_resolver,
            Arc::new(default_command_factory),
        )
    }

    fn build(
        max_concurrent: u8,
        emit_fn: EmitFn,
        ytdlp_resolver: YtDlpResolver,
        command_factory: CommandFactory,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                jobs: Mutex::new(Vec::new()),
                handles: Mutex::new(HashMap::new()),
                emit_gate: Mutex::new(HashMap::new()),
                gate: Arc::new(ConcurrencyGate::new(max_concurrent)),
                emit_fn,
                ytdlp_resolver: RwLock::new(ytdlp_resolver),
                command_factory,
            }),
        }
    }

    #[cfg(test)]
    fn new_for_test(
        max_concurrent: u8,
        emit_fn: EmitFn,
        ytdlp_resolver: YtDlpResolver,
        command_factory: CommandFactory,
    ) -> Self {
        Self::build(max_concurrent, emit_fn, ytdlp_resolver, command_factory)
    }

    pub fn set_ytdlp_resolver(&self, resolver: YtDlpResolver) {
        *self
            .inner
            .ytdlp_resolver
            .write()
            .unwrap_or_else(|e| e.into_inner()) = resolver;
    }

    pub fn set_max_concurrent(&self, n: u8) {
        self.inner.gate.set_limit(n);
    }

    pub fn max_concurrent(&self) -> u8 {
        self.inner.gate.limit()
    }

    pub fn has_active_jobs(&self) -> bool {
        self.inner
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|e| e.job.status.is_active())
    }

    pub fn active_job_count(&self) -> usize {
        self.inner
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|e| e.job.status.is_active())
            .count()
    }

    pub fn remove_job(&self, job_id: &str) -> bool {
        {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            let Some(pos) = jobs.iter().position(|e| e.job.id == job_id) else {
                return false;
            };
            if jobs[pos].job.status.is_active() {
                return false;
            }
            jobs.remove(pos);
        }
        self.inner
            .handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
        self.inner
            .emit_gate
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
        true
    }

    pub fn list_jobs(&self) -> Vec<DownloadJob> {
        self.inner
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|e| e.job.clone())
            .collect()
    }

    pub fn enqueue(&self, title: String, format_label: String, req: DownloadRequest) -> DownloadJob {
        let id = uuid::Uuid::new_v4().to_string();
        let job = DownloadJob {
            id: id.clone(),
            url: req.url.clone(),
            title,
            format_label,
            status: JobStatus::Queued,
            progress: 0.0,
            downloaded: 0,
            total: None,
            speed: None,
            eta: None,
            output_path: None,
            stream_index: 0,
            stream_label: None,
            request: req,
        };

        let (cancel_tx, cancel_rx) = watch::channel(false);
        let initial_seq = 1;
        {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            jobs.push(JobEntry {
                job: job.clone(),
                cancel_tx,
                seq: initial_seq,
            });
        }

        // Emit Queued synchronously before spawning the worker so event order is deterministic.
        emit_snapshot(&self.inner, initial_seq, job.clone());

        let inner = Arc::clone(&self.inner);
        let task_id = id.clone();
        let handle = tokio::spawn(run_job(inner, task_id, cancel_rx));
        self.inner
            .handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, handle);

        job
    }

    pub fn cancel_job(&self, job_id: &str) -> bool {
        let (seq, snapshot) = {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            let Some(entry) = jobs.iter_mut().find(|e| e.job.id == job_id) else {
                return false;
            };
            if !entry.job.status.is_active() {
                return false;
            }
            mark_cancelled(entry)
        };

        emit_snapshot(&self.inner, seq, snapshot);
        true
    }

    pub async fn cancel_all_and_wait(&self) {
        let cancelled_snapshots = {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            let mut snapshots = Vec::new();
            for entry in jobs.iter_mut() {
                if entry.job.status.is_active() {
                    snapshots.push(mark_cancelled(entry));
                }
            }
            snapshots
        };

        for (seq, snapshot) in cancelled_snapshots {
            emit_snapshot(&self.inner, seq, snapshot);
        }

        let handles: Vec<JoinHandle<()>> = {
            let mut map = self
                .inner
                .handles
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.drain().map(|(_, h)| h).collect()
        };

        for handle in handles {
            let _ = handle.await;
        }
    }

    pub fn clear_finished(&self) {
        let removed_ids: Vec<String> = {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            let mut removed = Vec::new();
            jobs.retain(|e| {
                if e.job.status.is_active() {
                    true
                } else {
                    removed.push(e.job.id.clone());
                    false
                }
            });
            removed
        };

        if removed_ids.is_empty() {
            return;
        }

        {
            let mut handles = self
                .inner
                .handles
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for id in &removed_ids {
                handles.remove(id);
            }
        }

        {
            let mut gate = self
                .inner
                .emit_gate
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for id in &removed_ids {
                gate.remove(id);
            }
        }
    }

    pub fn should_hide_on_close(has_active: bool) -> bool {
        has_active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DefaultPreset;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample_request(url: &str) -> DownloadRequest {
        DownloadRequest {
            url: url.to_string(),
            preset: Some(DefaultPreset::BestMp4),
            format_expr: None,
            container_override: None,
            output_dir: PathBuf::from(r"C:\Downloads"),
            filename_template: "%(title)s.%(ext)s".to_string(),
            is_playlist_item: false,
            playlist_title: None,
            write_subs: false,
            sub_langs: None,
            cookies_browser: None,
            cookies_file: None,
            custom_args: Vec::new(),
            ffmpeg_dir: None,
            js_runtime: None,
            disable_js_runtime_flag: false,
            clip_start: None,
            clip_end: None,
            embed_metadata: false,
            sponsorblock_remove: false,
            rate_limit: None,
        }
    }

    fn fake_resolver() -> YtDlpResolver {
        Arc::new(|| Some(PathBuf::from("fake-yt-dlp")))
    }

    #[cfg(windows)]
    fn shell_command(script: &str) -> Command {
        let mut cmd = Command::new("cmd");
        cmd.args(["/D", "/C", script]);
        cmd
    }

    #[cfg(not(windows))]
    fn shell_command(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[cfg(windows)]
    fn sleep_script() -> &'static str {
        "ping -n 20 127.0.0.1 >nul"
    }

    #[cfg(not(windows))]
    fn sleep_script() -> &'static str {
        "sleep 20"
    }

    #[cfg(windows)]
    fn progress_then_sleep_script() -> &'static str {
        "echo UFD_PROG^|downloading^|100^|1000^|NA^|50^|18 & ping -n 20 127.0.0.1 >nul"
    }

    #[cfg(not(windows))]
    fn progress_then_sleep_script() -> &'static str {
        "echo 'UFD_PROG|downloading|100|1000|NA|50|18'; sleep 20"
    }

    #[cfg(windows)]
    fn fast_done_script() -> &'static str {
        "echo UFD_FILE^|C:\\temp\\done.mp4"
    }

    #[cfg(not(windows))]
    fn fast_done_script() -> &'static str {
        "echo 'UFD_FILE|/tmp/done.mp4'"
    }

    #[cfg(windows)]
    fn js_flag_err_script() -> &'static str {
        "echo yt-dlp: error: no such option: --js-runtimes 1>&2 & exit /b 2"
    }

    #[cfg(not(windows))]
    fn js_flag_err_script() -> &'static str {
        "echo 'yt-dlp: error: no such option: --js-runtimes' >&2; exit 2"
    }

    #[cfg(windows)]
    fn retry_ok_script() -> &'static str {
        "echo UFD_FILE^|C:\\temp\\ok.mp4"
    }

    #[cfg(not(windows))]
    fn retry_ok_script() -> &'static str {
        "echo 'UFD_FILE|/tmp/ok.mp4'"
    }

    #[cfg(windows)]
    fn burst_progress_script() -> &'static str {
        "(for /L %i in (1,1,20) do @echo UFD_PROG^|downloading^|%i00^|2000^|NA^|100^|1) & echo UFD_PP^|started^|Merger"
    }

    #[cfg(not(windows))]
    fn burst_progress_script() -> &'static str {
        "for i in $(seq 1 20); do echo \"UFD_PROG|downloading|${i}00|2000|NA|100|1\"; done; echo 'UFD_PP|started|Merger'"
    }

    async fn wait_until<F>(timeout: Duration, mut pred: F) -> bool
    where
        F: FnMut() -> bool,
    {
        let deadline = Instant::now() + timeout;
        loop {
            if pred() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }

    #[test]
    fn should_hide_on_close_matches_active_state() {
        assert!(QueueScheduler::should_hide_on_close(true));
        assert!(!QueueScheduler::should_hide_on_close(false));
    }

    #[tokio::test]
    async fn scheduler_enforces_active_job_state_and_clear_finished() {
        let emit: EmitFn = Arc::new(|_| {});
        let factory: CommandFactory = Arc::new(|_path: &Path, args: &[String]| {
            if args.iter().any(|a| a.contains("slow")) {
                shell_command(sleep_script())
            } else {
                shell_command(fast_done_script())
            }
        });

        let scheduler = QueueScheduler::new_for_test(2, emit, fake_resolver(), factory);
        assert!(!scheduler.has_active_jobs());

        let fast_job = scheduler.enqueue(
            "Fast".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/fast"),
        );
        assert!(scheduler.has_active_jobs());

        let finished = wait_until(Duration::from_secs(5), || !scheduler.has_active_jobs()).await;
        assert!(finished, "fast job should complete and clear active state");
        let jobs = scheduler.list_jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, fast_job.id);
        assert_eq!(jobs[0].status, JobStatus::Done);

        let slow_job = scheduler.enqueue(
            "Slow".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/slow"),
        );
        assert!(scheduler.has_active_jobs());

        scheduler.clear_finished();
        let remaining = scheduler.list_jobs();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, slow_job.id);
        assert!(remaining[0].status.is_active());

        scheduler.cancel_all_and_wait().await;
        assert!(!scheduler.has_active_jobs());

        scheduler.clear_finished();
        assert!(scheduler.list_jobs().is_empty());
    }

    #[tokio::test]
    async fn cancel_job_marks_cancelled_and_drops_guard() {
        let events: Arc<Mutex<Vec<DownloadJob>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);
        let emit: EmitFn = Arc::new(move |job| {
            events_clone.lock().unwrap().push(job);
        });
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(progress_then_sleep_script()));

        let scheduler = QueueScheduler::new_for_test(2, emit, fake_resolver(), factory);
        let job = scheduler.enqueue(
            "Cancellable".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/cancel"),
        );

        let entered_downloading = wait_until(Duration::from_secs(5), || {
            scheduler
                .list_jobs()
                .iter()
                .any(|j| j.id == job.id && j.status == JobStatus::Downloading)
        })
        .await;
        assert!(entered_downloading, "job should reach Downloading status");

        assert!(scheduler.cancel_job(&job.id));
        assert!(!scheduler.cancel_job(&job.id));

        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!scheduler.has_active_jobs());

        let snapshot = scheduler.list_jobs();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].status, JobStatus::Cancelled);

        let recorded = events.lock().unwrap().clone();
        let cancel_idx = recorded
            .iter()
            .position(|e| e.id == job.id && e.status == JobStatus::Cancelled)
            .expect("Cancelled event must be emitted");
        for after in &recorded[cancel_idx + 1..] {
            assert_eq!(
                after.status,
                JobStatus::Cancelled,
                "cancelled job must never transition back to {:?}",
                after.status
            );
        }

        scheduler.cancel_all_and_wait().await;
    }

    #[tokio::test]
    async fn scheduler_retries_once_without_js_runtime_flag() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_clone = Arc::clone(&attempts);
        let resolver_calls = Arc::new(AtomicUsize::new(0));
        let resolver_calls_clone = Arc::clone(&resolver_calls);

        let resolver: YtDlpResolver = Arc::new(move || {
            resolver_calls_clone.fetch_add(1, Ordering::SeqCst);
            Some(PathBuf::from("fake-yt-dlp"))
        });

        let factory: CommandFactory = Arc::new(move |_path: &Path, args: &[String]| {
            let n = attempts_clone.fetch_add(1, Ordering::SeqCst);
            let has_js_flag = args.iter().any(|a| a == "--js-runtimes");
            if n == 0 {
                assert!(has_js_flag, "first attempt must include --js-runtimes");
                shell_command(js_flag_err_script())
            } else {
                assert!(
                    !has_js_flag,
                    "retry attempt must omit --js-runtimes flag"
                );
                shell_command(retry_ok_script())
            }
        });

        let scheduler = QueueScheduler::new_for_test(2, Arc::new(|_| {}), resolver, factory);
        let mut req = sample_request("https://example.com/retry");
        req.js_runtime = Some(crate::tools::resolver::ResolvedJsRuntime {
            kind: crate::tools::JsRuntimeKind::Deno,
            path: PathBuf::from(r"C:\tools\deno.exe"),
            source: crate::tools::ToolSource::Managed,
        });

        let job = scheduler.enqueue("Retry".to_string(), "MP4".to_string(), req);
        let done = wait_until(Duration::from_secs(5), || !scheduler.has_active_jobs()).await;
        assert!(done, "retry job should finish");

        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        assert_eq!(resolver_calls.load(Ordering::SeqCst), 2);
        let jobs = scheduler.list_jobs();
        let finished = jobs.iter().find(|j| j.id == job.id).unwrap();
        assert_eq!(finished.status, JobStatus::Done);
        #[cfg(windows)]
        assert_eq!(
            finished.output_path,
            Some(PathBuf::from(r"C:\temp\ok.mp4"))
        );
        #[cfg(not(windows))]
        assert_eq!(finished.output_path, Some(PathBuf::from("/tmp/ok.mp4")));
    }

    #[test]
    fn scheduler_bounds_stderr_buffer_to_16kb() {
        let mut buf = BoundedBuffer::new(MAX_STDERR_BYTES);
        let chunk = "ทดสอบ log line 0123456789\n".repeat(1200);
        assert!(chunk.len() > MAX_STDERR_BYTES * 2);
        buf.push(chunk.as_bytes());
        buf.push(b"ERROR: disk full\n");

        assert!(buf.len() <= MAX_STDERR_BYTES);
        let text = buf.into_lossy_string();
        assert!(text.ends_with("ERROR: disk full\n"));
        assert!(
            !text.starts_with('\u{FFFD}'),
            "truncated UTF-8 buffer should drop orphaned continuation bytes"
        );
    }

    #[tokio::test]
    async fn scheduler_throttles_progress_emits_but_emits_status_changes_immediately() {
        let events: Arc<Mutex<Vec<DownloadJob>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);
        let emit: EmitFn = Arc::new(move |job| {
            events_clone.lock().unwrap().push(job);
        });
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(burst_progress_script()));

        let scheduler = QueueScheduler::new_for_test(1, emit, fake_resolver(), factory);
        scheduler.enqueue(
            "Burst".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/burst"),
        );

        let done = wait_until(Duration::from_secs(5), || !scheduler.has_active_jobs()).await;
        assert!(done, "burst job should finish");

        let recorded = events.lock().unwrap().clone();
        let downloading_count = recorded
            .iter()
            .filter(|e| e.status == JobStatus::Downloading)
            .count();
        assert!(
            (1..10).contains(&downloading_count),
            "expected throttled Downloading emits, got {downloading_count}"
        );

        let statuses: Vec<&JobStatus> = recorded.iter().map(|e| &e.status).collect();
        assert!(statuses.contains(&&JobStatus::Queued));
        assert!(statuses.contains(&&JobStatus::Fetching));
        assert!(statuses.contains(&&JobStatus::Downloading));
        assert!(statuses.contains(&&JobStatus::PostProcessing));
        assert_eq!(statuses.last(), Some(&&JobStatus::Done));

        let jobs = scheduler.list_jobs();
        assert_eq!(jobs[0].downloaded, 2000);
    }

    #[tokio::test]
    async fn scheduler_respects_dynamic_max_concurrent_clamp() {
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(sleep_script()));
        let scheduler = QueueScheduler::new_for_test(0, Arc::new(|_| {}), fake_resolver(), factory);
        assert_eq!(scheduler.max_concurrent(), 1);

        scheduler.set_max_concurrent(99);
        assert_eq!(scheduler.max_concurrent(), 4);

        scheduler.set_max_concurrent(1);
        assert_eq!(scheduler.max_concurrent(), 1);

        for i in 0..3 {
            scheduler.enqueue(
                format!("Job {i}"),
                "MP4".to_string(),
                sample_request(&format!("https://example.com/j{i}")),
            );
        }

        let one_running = wait_until(Duration::from_secs(3), || {
            scheduler
                .list_jobs()
                .iter()
                .filter(|j| j.status != JobStatus::Queued && j.status.is_active())
                .count()
                == 1
        })
        .await;
        assert!(one_running, "exactly one job should start when limit is 1");
        tokio::time::sleep(Duration::from_millis(150)).await;
        let running_at_limit_1 = scheduler
            .list_jobs()
            .iter()
            .filter(|j| j.status != JobStatus::Queued && j.status.is_active())
            .count();
        assert_eq!(running_at_limit_1, 1);

        scheduler.set_max_concurrent(2);
        let two_running = wait_until(Duration::from_secs(3), || {
            scheduler
                .list_jobs()
                .iter()
                .filter(|j| j.status != JobStatus::Queued && j.status.is_active())
                .count()
                == 2
        })
        .await;
        assert!(two_running, "second job should start after raising limit to 2");
        tokio::time::sleep(Duration::from_millis(150)).await;
        let running_at_limit_2 = scheduler
            .list_jobs()
            .iter()
            .filter(|j| j.status != JobStatus::Queued && j.status.is_active())
            .count();
        assert_eq!(running_at_limit_2, 2);

        scheduler.cancel_all_and_wait().await;
    }

    #[tokio::test]
    async fn scheduler_fails_cleanly_when_ytdlp_missing() {
        let missing: YtDlpResolver = Arc::new(|| None);
        let scheduler = QueueScheduler::new_with_resolver(1, Arc::new(|_| {}), missing);
        let job = scheduler.enqueue(
            "Missing".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/missing"),
        );

        let done = wait_until(Duration::from_secs(3), || !scheduler.has_active_jobs()).await;
        assert!(done);
        let jobs = scheduler.list_jobs();
        let entry = jobs.iter().find(|j| j.id == job.id).unwrap();
        assert!(matches!(
            &entry.status,
            JobStatus::Failed {
                kind: ErrorKind::Unknown,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn emit_snapshot_drops_stale_sequence_after_terminal() {
        let events: Arc<Mutex<Vec<DownloadJob>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);
        let scheduler_ref: Arc<std::sync::OnceLock<Arc<QueueScheduler>>> =
            Arc::new(std::sync::OnceLock::new());
        let scheduler_ref_clone = Arc::clone(&scheduler_ref);
        let emit: EmitFn = Arc::new(move |job| {
            // Verify emit_fn can query scheduler state without deadlocking against emit_gate.
            if let Some(s) = scheduler_ref_clone.get() {
                let _ = s.list_jobs();
                let _ = s.has_active_jobs();
            }
            events_clone.lock().unwrap().push(job);
        });
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(progress_then_sleep_script()));

        let scheduler = Arc::new(QueueScheduler::new_for_test(
            1,
            emit,
            fake_resolver(),
            factory,
        ));
        let _ = scheduler_ref.set(Arc::clone(&scheduler));

        let job = scheduler.enqueue(
            "Race".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/race"),
        );

        let entered_downloading = wait_until(Duration::from_secs(5), || {
            scheduler
                .list_jobs()
                .iter()
                .any(|j| j.id == job.id && j.status == JobStatus::Downloading)
        })
        .await;
        assert!(entered_downloading, "job should reach Downloading status");

        let stale_seq = {
            let jobs = scheduler.inner.jobs.lock().unwrap();
            jobs.iter().find(|e| e.job.id == job.id).unwrap().seq
        };
        let mut stale_downloading = job.clone();
        stale_downloading.status = JobStatus::Downloading;
        stale_downloading.downloaded = 123;

        assert!(scheduler.cancel_job(&job.id));

        // Simulate a preempted worker attempting to emit the pre-cancel Downloading snapshot.
        emit_snapshot(&scheduler.inner, stale_seq, stale_downloading);

        let recorded = events.lock().unwrap().clone();
        let cancel_idx = recorded
            .iter()
            .position(|e| e.id == job.id && e.status == JobStatus::Cancelled)
            .expect("Cancelled event must be emitted");
        assert_eq!(
            recorded.len(),
            cancel_idx + 1,
            "stale snapshot with seq <= cancel seq must be dropped after Cancelled"
        );

        scheduler.cancel_all_and_wait().await;
    }

    #[tokio::test]
    async fn emit_snapshot_drops_cleared_job_without_reinserting_gate() {
        let events: Arc<Mutex<Vec<DownloadJob>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);
        let emit: EmitFn = Arc::new(move |job| {
            events_clone.lock().unwrap().push(job);
        });
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(progress_then_sleep_script()));

        let scheduler = QueueScheduler::new_for_test(1, emit, fake_resolver(), factory);
        let job = scheduler.enqueue(
            "Cleared".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/cleared"),
        );

        let entered_downloading = wait_until(Duration::from_secs(5), || {
            scheduler
                .list_jobs()
                .iter()
                .any(|j| j.id == job.id && j.status == JobStatus::Downloading)
        })
        .await;
        assert!(entered_downloading, "job should reach Downloading status");

        let stale_seq = {
            let jobs = scheduler.inner.jobs.lock().unwrap();
            jobs.iter().find(|e| e.job.id == job.id).unwrap().seq
        };
        let mut stale_downloading = job.clone();
        stale_downloading.status = JobStatus::Downloading;
        stale_downloading.downloaded = 456;

        assert!(scheduler.cancel_job(&job.id));
        scheduler.clear_finished();
        assert!(
            !scheduler
                .inner
                .emit_gate
                .lock()
                .unwrap()
                .contains_key(&job.id),
            "clear_finished should remove finished job from emit_gate"
        );

        let count_before_stale = events.lock().unwrap().len();
        emit_snapshot(&scheduler.inner, stale_seq, stale_downloading);

        let recorded = events.lock().unwrap().clone();
        assert_eq!(
            recorded.len(),
            count_before_stale,
            "stale snapshot for cleared job must be dropped"
        );
        assert!(
            !scheduler
                .inner
                .emit_gate
                .lock()
                .unwrap()
                .contains_key(&job.id),
            "dropped stale snapshot must not re-insert job into emit_gate"
        );

        scheduler.cancel_all_and_wait().await;
    }

    #[tokio::test]
    async fn remove_job_rejects_active_and_removes_terminal_and_gate() {
        let factory: CommandFactory = Arc::new(|_path: &Path, args: &[String]| {
            if args.iter().any(|a| a.contains("slow")) {
                shell_command(sleep_script())
            } else {
                shell_command(fast_done_script())
            }
        });

        let scheduler = QueueScheduler::new_for_test(2, Arc::new(|_| {}), fake_resolver(), factory);
        let fast = scheduler.enqueue(
            "Fast".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/fast"),
        );
        let done = wait_until(Duration::from_secs(5), || !scheduler.has_active_jobs()).await;
        assert!(done);

        let slow = scheduler.enqueue(
            "Slow".to_string(),
            "MP4".to_string(),
            sample_request("https://example.com/slow"),
        );
        assert_eq!(scheduler.active_job_count(), 1);
        assert!(!scheduler.remove_job(&slow.id));
        assert!(!scheduler.remove_job("non-existent-id"));
        assert!(scheduler.remove_job(&fast.id));
        assert!(
            !scheduler
                .inner
                .emit_gate
                .lock()
                .unwrap()
                .contains_key(&fast.id)
        );
        assert_eq!(scheduler.list_jobs().len(), 1);
        assert_eq!(scheduler.list_jobs()[0].id, slow.id);

        scheduler.cancel_all_and_wait().await;
        assert_eq!(scheduler.active_job_count(), 0);
        assert!(scheduler.remove_job(&slow.id));
        assert!(scheduler.list_jobs().is_empty());
    }

    #[tokio::test]
    async fn scheduler_tracks_multi_stream_index_and_labels_and_updates_url_title() {
        #[cfg(windows)]
        fn multi_stream_script() -> &'static str {
            "echo UFD_TITLE^|Real Video Title & echo UFD_PROG^|downloading^|50^|100^|NA^|10^|5^|avc1^|none & echo UFD_PROG^|finished^|100^|100^|NA^|NA^|NA^|avc1^|none & echo UFD_PROG^|downloading^|25^|50^|NA^|10^|2^|none^|mp4a & echo UFD_PROG^|finished^|50^|50^|NA^|NA^|NA^|none^|mp4a & echo UFD_PP^|started^|Merger & echo UFD_FILE^|C:\\temp\\merged.mp4"
        }

        #[cfg(not(windows))]
        fn multi_stream_script() -> &'static str {
            "echo 'UFD_TITLE|Real Video Title'; echo 'UFD_PROG|downloading|50|100|NA|10|5|avc1|none'; echo 'UFD_PROG|finished|100|100|NA|NA|NA|avc1|none'; echo 'UFD_PROG|downloading|25|50|NA|10|2|none|mp4a'; echo 'UFD_PROG|finished|50|50|NA|NA|NA|none|mp4a'; echo 'UFD_PP|started|Merger'; echo 'UFD_FILE|/tmp/merged.mp4'"
        }

        let events: Arc<Mutex<Vec<DownloadJob>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);
        let emit: EmitFn = Arc::new(move |job| {
            events_clone.lock().unwrap().push(job);
        });
        let factory: CommandFactory =
            Arc::new(|_path: &Path, _args: &[String]| shell_command(multi_stream_script()));

        let scheduler = QueueScheduler::new_for_test(1, emit, fake_resolver(), factory);
        let url = "https://example.com/raw-url";
        let job = scheduler.enqueue(url.to_string(), "MP4".to_string(), sample_request(url));

        let finished = wait_until(Duration::from_secs(5), || !scheduler.has_active_jobs()).await;
        assert!(finished);

        let recorded = events.lock().unwrap().clone();
        assert!(recorded
            .iter()
            .any(|j| j.id == job.id && j.stream_index == 1 && j.stream_label.as_deref() == Some("วิดีโอ")));
        assert!(recorded
            .iter()
            .any(|j| j.id == job.id && j.stream_index == 2 && j.stream_label.as_deref() == Some("เสียง")));
        assert!(recorded
            .iter()
            .any(|j| j.id == job.id && j.status == JobStatus::PostProcessing && j.stream_label.as_deref() == Some("Merger")));

        let final_job = scheduler.list_jobs().into_iter().find(|j| j.id == job.id).unwrap();
        assert_eq!(final_job.title, "Real Video Title");
        assert_eq!(final_job.status, JobStatus::Done);
        assert_eq!(final_job.stream_label, None);
    }
}
