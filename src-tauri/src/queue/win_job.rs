use std::io;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// Owns a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so assigned
/// subprocesses (and their descendants, e.g. `ffmpeg`) are terminated immediately on drop.
/// On non-Windows targets this is a no-op guard so callers stay portable.
#[cfg(windows)]
pub struct ProcessGuard(HANDLE);

// SAFETY: A Windows Job Object kernel handle can be used and closed from any thread;
// ProcessGuard holds exclusive ownership and closes it exactly once in Drop.
#[cfg(windows)]
unsafe impl Send for ProcessGuard {}
#[cfg(windows)]
unsafe impl Sync for ProcessGuard {}

#[cfg(windows)]
impl ProcessGuard {
    pub fn new() -> io::Result<Self> {
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }

        // Wrap immediately so Drop closes the handle if SetInformationJobObject fails.
        let guard = Self(handle);

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        let ok = unsafe {
            SetInformationJobObject(
                guard.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(guard)
    }

    pub fn assign_process(&self, child: &tokio::process::Child) -> io::Result<()> {
        let Some(raw) = child.raw_handle() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "child process handle is no longer available",
            ));
        };

        let ok = unsafe { AssignProcessToJobObject(self.0, raw) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(())
    }
}

#[cfg(windows)]
impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
pub struct ProcessGuard;

#[cfg(not(windows))]
impl ProcessGuard {
    pub fn new() -> io::Result<Self> {
        Ok(Self)
    }

    pub fn assign_process(&self, _child: &tokio::process::Child) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[tokio::test]
    async fn win_job_guard_terminates_spawned_child_on_drop() {
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args(["/D", "/C", "ping -n 20 127.0.0.1 >nul"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd.spawn().expect("spawn ping subprocess");
        let guard = ProcessGuard::new().expect("create Windows job object");
        guard
            .assign_process(&child)
            .expect("assign child process to job object");

        assert!(
            child.try_wait().expect("try_wait before drop").is_none(),
            "child should still be running before dropping guard"
        );

        drop(guard);

        let deadline = Instant::now() + Duration::from_secs(3);
        let exited = loop {
            if let Some(status) = child.try_wait().expect("try_wait after drop") {
                break Some(status);
            }
            if Instant::now() >= deadline {
                break None;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        };

        if exited.is_none() {
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        assert!(
            exited.is_some(),
            "dropping ProcessGuard must terminate assigned child promptly"
        );
    }
}
