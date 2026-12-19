use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    ExtractorBroken,
    AuthRequired,
    CookieAccessError,
    RateLimited,
    NetworkError,
    DiskFull,
    UnsupportedJsRuntimeFlag,
    Cancelled,
    Unknown,
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// Classifies `yt-dlp` stderr diagnostics into a structured [`ErrorKind`].
/// Specific failures (unsupported flags, cancellation, cookie DB errors) are checked before
/// broader categories so they are never shadowed by substrings like "extract" or "cookies".
pub fn classify_stderr(stderr: &str) -> ErrorKind {
    let lower = stderr.to_ascii_lowercase();
    if lower.trim().is_empty() {
        return ErrorKind::Unknown;
    }

    if (lower.contains("no such option") || lower.contains("unrecognized arguments"))
        && lower.contains("--js-runtimes")
    {
        return ErrorKind::UnsupportedJsRuntimeFlag;
    }

    if contains_any(
        &lower,
        &[
            "cancelled by user",
            "canceled by user",
            "download cancelled",
            "download canceled",
            "operation cancelled",
            "operation canceled",
            "interrupted by user",
            "keyboardinterrupt",
        ],
    ) {
        return ErrorKind::Cancelled;
    }

    if contains_any(
        &lower,
        &[
            "could not copy chrome cookie",
            "could not copy edge cookie",
            "could not copy brave cookie",
            "could not copy firefox cookie",
            "failed to decrypt",
            "error decrypting",
            "cannot decrypt",
            "dpapi",
            "app-bound",
            "cookie database",
            "cookies database",
            "database is locked",
            "failed to load cookies",
            "unable to extract cookies",
            "browser cookie",
        ],
    ) || (lower.contains("cookie")
        && contains_any(
            &lower,
            &[
                "lock",
                "decrypt",
                "copy",
                "permission denied",
                "cannot open",
                "failed to open",
            ],
        ))
    {
        return ErrorKind::CookieAccessError;
    }

    if contains_any(
        &lower,
        &[
            "no space left on device",
            "disk full",
            "not enough space",
            "insufficient disk space",
            "winerror 112",
            "enospc",
        ],
    ) {
        return ErrorKind::DiskFull;
    }

    if contains_any(
        &lower,
        &[
            "http error 429",
            "too many requests",
            "rate limit",
            "rate-limit",
            "temporarily blocked",
        ],
    ) {
        return ErrorKind::RateLimited;
    }

    if contains_any(
        &lower,
        &[
            "sign in to confirm",
            "sign in to view",
            "sign in if you",
            "login required",
            "log in to",
            "private video",
            "members-only",
            "members only",
            "join this channel",
            "http error 401",
            "use --cookies",
            "cookies are required",
            "age-restricted",
            "confirm your age",
            "authentication required",
            "requires authentication",
            "requires payment",
        ],
    ) {
        return ErrorKind::AuthRequired;
    }

    // Check HTTP 403 / forbidden before NetworkError so strings like
    // "unable to download webpage: HTTP Error 403: Forbidden" map to ExtractorBroken.
    if contains_any(&lower, &["http error 403", "403 forbidden", "forbidden"]) {
        return ErrorKind::ExtractorBroken;
    }

    if contains_any(
        &lower,
        &[
            "unable to download webpage",
            "connection reset",
            "connection refused",
            "connection aborted",
            "connection timed out",
            "timed out",
            "read timeout",
            "getaddrinfo failed",
            "name or service not known",
            "temporary failure in name resolution",
            "network is unreachable",
            "no route to host",
            "certificate verify failed",
            "remote end closed",
            "incomplete read",
            "proxy error",
            "http error 502",
            "http error 503",
            "http error 504",
            "failed to establish a new connection",
            "urlopen error",
            "ssl:",
        ],
    ) {
        return ErrorKind::NetworkError;
    }

    if contains_any(
        &lower,
        &[
            "unable to extract",
            "unsupported url",
            "signature extraction failed",
            "nsig extraction failed",
            "no video formats found",
            "extractorerror",
            "extractor error",
            "please report this issue",
            "requested format is not available",
            "js challenge",
        ],
    ) {
        return ErrorKind::ExtractorBroken;
    }

    ErrorKind::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_unsupported_js_runtime_flag() {
        assert_eq!(
            classify_stderr("Usage: yt-dlp [OPTIONS] URL\nyt-dlp: error: no such option: --js-runtimes"),
            ErrorKind::UnsupportedJsRuntimeFlag
        );
    }

    #[test]
    fn classifies_cookie_access_error_before_auth_or_extractor() {
        assert_eq!(
            classify_stderr("ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp"),
            ErrorKind::CookieAccessError
        );
        assert_eq!(
            classify_stderr("ERROR: Failed to decrypt with DPAPI"),
            ErrorKind::CookieAccessError
        );
        assert_eq!(
            classify_stderr("ERROR: Unable to extract cookies from browser"),
            ErrorKind::CookieAccessError
        );
    }

    #[test]
    fn classifies_auth_required() {
        assert_eq!(
            classify_stderr("ERROR: [youtube] xyz: Sign in to confirm you're not a bot. Use --cookies-from-browser"),
            ErrorKind::AuthRequired
        );
        assert_eq!(
            classify_stderr("ERROR: Private video. Sign in if you've been granted access"),
            ErrorKind::AuthRequired
        );
        assert_eq!(
            classify_stderr("ERROR: HTTP Error 401: Unauthorized"),
            ErrorKind::AuthRequired
        );
        assert_eq!(
            classify_stderr("ERROR: Private video. HTTP Error 403: Forbidden"),
            ErrorKind::AuthRequired
        );
    }

    #[test]
    fn classifies_rate_limited() {
        assert_eq!(
            classify_stderr("ERROR: unable to download webpage: HTTP Error 429: Too Many Requests"),
            ErrorKind::RateLimited
        );
    }

    #[test]
    fn classifies_network_error() {
        assert_eq!(
            classify_stderr("ERROR: unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>"),
            ErrorKind::NetworkError
        );
        assert_eq!(
            classify_stderr("ERROR: Connection timed out"),
            ErrorKind::NetworkError
        );
    }

    #[test]
    fn classifies_disk_full() {
        assert_eq!(
            classify_stderr("OSError: [Errno 28] No space left on device"),
            ErrorKind::DiskFull
        );
        assert_eq!(
            classify_stderr("OSError: [WinError 112] There is not enough space on the disk"),
            ErrorKind::DiskFull
        );
    }

    #[test]
    fn classifies_extractor_broken() {
        assert_eq!(
            classify_stderr("ERROR: [youtube] abc: Unable to extract video data; please report this issue"),
            ErrorKind::ExtractorBroken
        );
        assert_eq!(
            classify_stderr("ERROR: Unsupported URL: https://example.com/weird"),
            ErrorKind::ExtractorBroken
        );
        assert_eq!(
            classify_stderr("ERROR: unable to download webpage: HTTP Error 403: Forbidden"),
            ErrorKind::ExtractorBroken
        );
        assert_eq!(
            classify_stderr("ERROR: 403 Forbidden"),
            ErrorKind::ExtractorBroken
        );
    }

    #[test]
    fn classifies_cancelled() {
        assert_eq!(
            classify_stderr("Download cancelled by user"),
            ErrorKind::Cancelled
        );
        assert_eq!(
            classify_stderr("ERROR: Interrupted by user\nKeyboardInterrupt"),
            ErrorKind::Cancelled
        );
    }

    #[test]
    fn classifies_unknown() {
        assert_eq!(classify_stderr(""), ErrorKind::Unknown);
        assert_eq!(
            classify_stderr("some completely unexpected diagnostic message"),
            ErrorKind::Unknown
        );
    }
}
