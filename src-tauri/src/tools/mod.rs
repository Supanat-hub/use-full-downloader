use serde::{Deserialize, Serialize};

pub mod manifest;
pub mod resolver;
pub mod updater;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ToolId {
    YtDlp,
    Ffmpeg,
    Ffprobe,
    Deno,
}

impl ToolId {
    pub fn manifest_key(&self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Ffprobe => "ffprobe",
            Self::Deno => "deno",
        }
    }

    pub fn exe_name(&self) -> &'static str {
        #[cfg(windows)]
        {
            match self {
                Self::YtDlp => "yt-dlp.exe",
                Self::Ffmpeg => "ffmpeg.exe",
                Self::Ffprobe => "ffprobe.exe",
                Self::Deno => "deno.exe",
            }
        }
        #[cfg(not(windows))]
        {
            self.manifest_key()
        }
    }

    pub fn prev_exe_name(&self) -> &'static str {
        #[cfg(windows)]
        {
            match self {
                Self::YtDlp => "yt-dlp.prev.exe",
                Self::Ffmpeg => "ffmpeg.prev.exe",
                Self::Ffprobe => "ffprobe.prev.exe",
                Self::Deno => "deno.prev.exe",
            }
        }
        #[cfg(not(windows))]
        {
            match self {
                Self::YtDlp => "yt-dlp.prev",
                Self::Ffmpeg => "ffmpeg.prev",
                Self::Ffprobe => "ffprobe.prev",
                Self::Deno => "deno.prev",
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    Custom,
    Managed,
    SystemPath,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum JsRuntimeKind {
    Deno,
    Node,
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Checksum mismatch: expected {expected}, actual {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Invalid archive: {0}")]
    InvalidArchive(String),
    #[error("Smoke test failed: {0}")]
    SmokeTestFailed(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Tool not found: {0}")]
    NotFound(String),
    #[error("Rollback unavailable: {0}")]
    RollbackUnavailable(String),
    #[error("Target binary is locked: {0}")]
    TargetLocked(String),
}
