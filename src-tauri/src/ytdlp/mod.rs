pub mod adapter;
pub mod dto;
pub mod errors;
pub mod protocol;

pub use adapter::{adapt_media_info, FormatOption, MediaInfo, PlaylistEntry};
pub use errors::{classify_stderr, ErrorKind};
pub use protocol::{
    build_download_args, build_fetch_args, is_mixed_playlist_url, parse_telemetry_line,
    split_custom_args, DownloadRequest, TelemetryEvent,
};
