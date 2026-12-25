use crate::ytdlp::{DownloadRequest, ErrorKind};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Fetching,
    Downloading,
    PostProcessing,
    Done,
    Cancelled,
    Failed {
        kind: ErrorKind,
        message: String,
        raw_stderr: String,
    },
}

impl JobStatus {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Fetching | Self::Downloading | Self::PostProcessing
        )
    }

    pub fn is_terminal(&self) -> bool {
        !self.is_active()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub title: String,
    pub format_label: String,
    pub status: JobStatus,
    pub progress: f64,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub output_path: Option<PathBuf>,
    #[serde(default)]
    pub stream_index: u8,
    #[serde(default)]
    pub stream_label: Option<String>,
    pub request: DownloadRequest,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_status_serializes_tagged_snake_case() {
        let pp = serde_json::to_value(JobStatus::PostProcessing).unwrap();
        assert_eq!(pp, serde_json::json!({ "type": "post_processing" }));

        let failed = serde_json::to_value(JobStatus::Failed {
            kind: ErrorKind::AuthRequired,
            message: "auth required".to_string(),
            raw_stderr: "HTTP 403".to_string(),
        })
        .unwrap();
        assert_eq!(
            failed,
            serde_json::json!({
                "type": "failed",
                "kind": "auth_required",
                "message": "auth required",
                "raw_stderr": "HTTP 403",
            })
        );
    }

    #[test]
    fn job_status_active_and_terminal_states() {
        assert!(JobStatus::Queued.is_active());
        assert!(JobStatus::Fetching.is_active());
        assert!(JobStatus::Downloading.is_active());
        assert!(JobStatus::PostProcessing.is_active());
        assert!(!JobStatus::Done.is_active());
        assert!(!JobStatus::Cancelled.is_active());
        assert!(
            !(JobStatus::Failed {
                kind: ErrorKind::Unknown,
                message: "err".to_string(),
                raw_stderr: String::new(),
            })
            .is_active()
        );
    }
}
