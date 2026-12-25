use crate::config::{CookiesBrowser, DefaultPreset};
use crate::tools::resolver::ResolvedJsRuntime;
use crate::tools::JsRuntimeKind;
use crate::ytdlp::dto::{parse_opt_f64_str, parse_opt_u64_str};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const PROG_TEMPLATE: &str = "download:UFD_PROG|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(info.vcodec)s|%(info.acodec)s";
const PP_TEMPLATE: &str = "postprocess:UFD_PP|%(progress.status)s|%(progress.postprocessor)s";
const FILE_PRINT_TEMPLATE: &str = "after_move:UFD_FILE|%(filepath)s";
const TITLE_PRINT_TEMPLATE: &str = "before_dl:UFD_TITLE|%(title)s";
const PLAYLIST_PREFIX: &str = "%(playlist_title)s/";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DownloadRequest {
    pub url: String,
    pub preset: Option<DefaultPreset>,
    pub format_expr: Option<String>,
    pub container_override: Option<String>,
    pub output_dir: PathBuf,
    pub filename_template: String,
    pub is_playlist_item: bool,
    pub playlist_title: Option<String>,
    pub write_subs: bool,
    pub sub_langs: Option<String>,
    pub cookies_browser: Option<CookiesBrowser>,
    pub cookies_file: Option<PathBuf>,
    pub custom_args: Vec<String>,
    pub ffmpeg_dir: Option<PathBuf>,
    pub js_runtime: Option<ResolvedJsRuntime>,
    pub disable_js_runtime_flag: bool,
    #[serde(default)]
    pub clip_start: Option<String>,
    #[serde(default)]
    pub clip_end: Option<String>,
    #[serde(default)]
    pub embed_metadata: bool,
    #[serde(default)]
    pub sponsorblock_remove: bool,
    #[serde(default)]
    pub rate_limit: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TelemetryEvent {
    Progress {
        status: String,
        downloaded: u64,
        total: Option<u64>,
        speed: Option<f64>,
        eta: Option<u64>,
        vcodec: Option<String>,
        acodec: Option<String>,
    },
    PostProcess {
        status: String,
        name: String,
    },
    OutputFile(PathBuf),
    Title(String),
}

fn push_ffmpeg_args(args: &mut Vec<String>, ffmpeg_dir: Option<&Path>) {
    if let Some(dir) = ffmpeg_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(dir.to_string_lossy().into_owned());
    }
}

fn push_js_runtime_args(
    args: &mut Vec<String>,
    js_runtime: Option<&ResolvedJsRuntime>,
    disable_js_runtime_flag: bool,
) {
    if disable_js_runtime_flag {
        return;
    }
    if let Some(rt) = js_runtime {
        let kind = match rt.kind {
            JsRuntimeKind::Deno => "deno",
            JsRuntimeKind::Node => "node",
        };
        args.push("--js-runtimes".to_string());
        args.push(format!("{kind}:{}", rt.path.to_string_lossy()));
    }
}

fn push_cookie_args(
    args: &mut Vec<String>,
    cookies_browser: Option<CookiesBrowser>,
    cookies_file: Option<&Path>,
) {
    // Prefer Netscape cookies file over browser extraction (Windows Chrome App-Bound Encryption).
    if let Some(file) = cookies_file {
        args.push("--cookies".to_string());
        args.push(file.to_string_lossy().into_owned());
    } else if let Some(browser) = cookies_browser {
        let name = match browser {
            CookiesBrowser::Chrome => "chrome",
            CookiesBrowser::Edge => "edge",
            CookiesBrowser::Firefox => "firefox",
            CookiesBrowser::Brave => "brave",
        };
        args.push("--cookies-from-browser".to_string());
        args.push(name.to_string());
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_playlist_folder(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let safe = if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    };
    Some(safe.replace('%', "%%"))
}

/// Builds argv for metadata inspection (`yt-dlp --dump-single-json`).
pub fn build_fetch_args(
    url: &str,
    include_playlist: bool,
    ffmpeg_dir: Option<&Path>,
    js_runtime: Option<&ResolvedJsRuntime>,
    disable_js_runtime_flag: bool,
    cookies_browser: Option<CookiesBrowser>,
    cookies_file: Option<&Path>,
) -> Vec<String> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--flat-playlist".to_string(),
        "--no-playlist-reverse".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-progress".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
    ];

    if !include_playlist {
        args.push("--no-playlist".to_string());
    }

    push_ffmpeg_args(&mut args, ffmpeg_dir);
    push_js_runtime_args(&mut args, js_runtime, disable_js_runtime_flag);
    push_cookie_args(&mut args, cookies_browser, cookies_file);

    args.push("--".to_string());
    args.push(url.to_string());
    args
}

/// Builds argv for a download job with machine-parseable telemetry templates.
pub fn build_download_args(req: &DownloadRequest) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--no-simulate".to_string(),
        "--no-warnings".to_string(),
        "--no-colors".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--progress-template".to_string(),
        PROG_TEMPLATE.to_string(),
        "--progress-template".to_string(),
        PP_TEMPLATE.to_string(),
        "--print".to_string(),
        FILE_PRINT_TEMPLATE.to_string(),
        "--print".to_string(),
        TITLE_PRINT_TEMPLATE.to_string(),
        "--no-playlist".to_string(),
        "-P".to_string(),
        req.output_dir.to_string_lossy().into_owned(),
    ];

    let output_template = if req.is_playlist_item {
        let base_template = req
            .filename_template
            .strip_prefix(PLAYLIST_PREFIX)
            .unwrap_or(&req.filename_template);
        if let Some(folder) = req.playlist_title.as_deref().and_then(sanitize_playlist_folder) {
            format!("{folder}/{base_template}")
        } else {
            format!("{PLAYLIST_PREFIX}{base_template}")
        }
    } else {
        req.filename_template.clone()
    };
    args.push("-o".to_string());
    args.push(output_template);

    let container_override = req
        .container_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(expr) = req
        .format_expr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("-f".to_string());
        args.push(expr.to_string());
        if let Some(container) = container_override {
            args.push("--merge-output-format".to_string());
            args.push(container.to_string());
        }
    } else if let Some(preset) = req.preset.as_ref() {
        match preset {
            DefaultPreset::BestMp4 => {
                args.push("-S".to_string());
                args.push("vcodec:h264,ext:mp4:m4a".to_string());
                args.push("--merge-output-format".to_string());
                args.push(container_override.unwrap_or("mp4").to_string());
            }
            DefaultPreset::P1080 => {
                args.push("-f".to_string());
                args.push("bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b".to_string());
                args.push("-S".to_string());
                args.push("vcodec:h264,ext:mp4:m4a".to_string());
                args.push("--merge-output-format".to_string());
                args.push(container_override.unwrap_or("mp4").to_string());
            }
            DefaultPreset::P720 => {
                args.push("-f".to_string());
                args.push("bv*[height<=720]+ba/b[height<=720]/bv*+ba/b".to_string());
                args.push("-S".to_string());
                args.push("vcodec:h264,ext:mp4:m4a".to_string());
                args.push("--merge-output-format".to_string());
                args.push(container_override.unwrap_or("mp4").to_string());
            }
            DefaultPreset::BestMkv => {
                args.push("-f".to_string());
                args.push("bv*+ba/b".to_string());
                args.push("--merge-output-format".to_string());
                args.push(container_override.unwrap_or("mkv").to_string());
            }
            DefaultPreset::AudioM4a => {
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("m4a".to_string());
            }
            DefaultPreset::AudioMp3 => {
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("mp3".to_string());
            }
        }
    } else if let Some(container) = container_override {
        args.push("--merge-output-format".to_string());
        args.push(container.to_string());
    }

    if req.write_subs {
        args.push("--write-subs".to_string());
        args.push("--write-auto-subs".to_string());
        if let Some(langs) = req
            .sub_langs
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            args.push("--sub-langs".to_string());
            args.push(langs.to_string());
        }
    }

    if let Ok(Some(section)) =
        format_download_section(req.clip_start.as_deref(), req.clip_end.as_deref())
    {
        args.push("--download-sections".to_string());
        args.push(section);
        args.push("--force-keyframes-at-cuts".to_string());
    }

    if req.embed_metadata {
        args.push("--embed-metadata".to_string());
        args.push("--embed-chapters".to_string());
        args.push("--embed-thumbnail".to_string());
    }

    if req.sponsorblock_remove {
        args.push("--sponsorblock-remove".to_string());
        args.push("sponsor".to_string());
    }

    if let Ok(Some(limit)) = normalize_rate_limit(req.rate_limit.as_deref()) {
        args.push("-r".to_string());
        args.push(limit);
    }

    push_ffmpeg_args(&mut args, req.ffmpeg_dir.as_deref());
    push_js_runtime_args(&mut args, req.js_runtime.as_ref(), req.disable_js_runtime_flag);
    push_cookie_args(&mut args, req.cookies_browser.clone(), req.cookies_file.as_deref());

    // Expand quote-aware multi-token lines and filter bare "--" so user custom args cannot break URL separator.
    match expand_custom_args(&req.custom_args) {
        Ok(expanded) => args.extend(expanded),
        Err(_) => args.extend(req.custom_args.iter().filter(|a| a.as_str() != "--").cloned()),
    }

    args.push("--".to_string());
    args.push(req.url.clone());
    args
}

/// Expands each raw custom-arg line using quote-aware tokenization and drops bare `"--"`.
pub fn expand_custom_args(lines: &[String]) -> Result<Vec<String>, String> {
    let mut expanded = Vec::new();
    for line in lines {
        for token in split_custom_args(line)? {
            if token != "--" {
                expanded.push(token);
            }
        }
    }
    Ok(expanded)
}

/// Validates and normalizes an optional `yt-dlp -r` rate limit (e.g. `"5m"` -> `"5M"`).
pub fn normalize_rate_limit(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let (num_part, unit_part) = match trimmed.chars().last() {
        Some(ch) if ch.is_ascii_alphabetic() => {
            let split_idx = trimmed.len() - ch.len_utf8();
            (&trimmed[..split_idx], Some(ch.to_ascii_uppercase()))
        }
        _ => (trimmed, None),
    };

    if num_part.is_empty() {
        return Err(format!("Invalid rate limit '{trimmed}': missing number"));
    }

    let valid_num = match num_part.split_once('.') {
        Some((int_p, frac_p)) => {
            !int_p.is_empty()
                && !frac_p.is_empty()
                && int_p.bytes().all(|b| b.is_ascii_digit())
                && frac_p.bytes().all(|b| b.is_ascii_digit())
        }
        None => num_part.bytes().all(|b| b.is_ascii_digit()),
    };

    if !valid_num {
        return Err(format!(
            "Invalid rate limit '{trimmed}': expected digits optionally followed by K, M, or G"
        ));
    }

    let unit_str = match unit_part {
        None => String::new(),
        Some(u @ ('K' | 'M' | 'G')) => u.to_string(),
        Some(_) => {
            return Err(format!(
                "Invalid rate limit '{trimmed}': unit must be K, M, or G"
            ));
        }
    };

    Ok(Some(format!("{num_part}{unit_str}")))
}

/// Validates timestamp tokens accepted by `yt-dlp --download-sections` (`SS`, `MM:SS`, `HH:MM:SS`, optional `.ms`).
pub fn is_valid_timestamp_token(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return false;
    }
    for (idx, part) in parts.iter().enumerate() {
        let is_last = idx == parts.len() - 1;
        if is_last {
            match part.split_once('.') {
                Some((sec, frac)) => {
                    if sec.is_empty()
                        || frac.is_empty()
                        || !sec.bytes().all(|b| b.is_ascii_digit())
                        || !frac.bytes().all(|b| b.is_ascii_digit())
                    {
                        return false;
                    }
                }
                None => {
                    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                        return false;
                    }
                }
            }
        } else if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    true
}

/// Formats validated clip bounds into a `yt-dlp --download-sections` expression (`*start-end`).
pub fn format_download_section(
    start: Option<&str>,
    end: Option<&str>,
) -> Result<Option<String>, String> {
    let start = start.map(str::trim).filter(|s| !s.is_empty());
    let end = end.map(str::trim).filter(|s| !s.is_empty());

    if start.is_none() && end.is_none() {
        return Ok(None);
    }

    if let Some(s) = start {
        if !is_valid_timestamp_token(s) {
            return Err(format!("Invalid clip start timestamp: '{s}'"));
        }
    }
    if let Some(e) = end {
        if !is_valid_timestamp_token(e) {
            return Err(format!("Invalid clip end timestamp: '{e}'"));
        }
    }

    let s = start.unwrap_or("0");
    let e = end.unwrap_or("inf");
    Ok(Some(format!("*{s}-{e}")))
}

/// Quote-aware tokenizer for advanced user arguments passed directly as argv (never via a shell).
pub fn split_custom_args(raw: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            None => match ch {
                c if c.is_whitespace() => {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                '"' | '\'' => {
                    quote = Some(ch);
                    in_token = true;
                }
                other => {
                    current.push(other);
                    in_token = true;
                }
            },
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('"') => match ch {
                '"' => quote = None,
                '\\' => match chars.peek().copied() {
                    Some('"') | Some('\\') => {
                        if let Some(escaped) = chars.next() {
                            current.push(escaped);
                        }
                    }
                    _ => current.push('\\'),
                },
                other => current.push(other),
            },
            Some(_) => unreachable!(),
        }
    }

    if let Some(open) = quote {
        return Err(format!("Unclosed quote ({open}) in custom arguments"));
    }

    if in_token {
        tokens.push(current);
    }

    Ok(tokens)
}

fn has_non_empty_path_segment_after(before_query: &str, marker: &str) -> bool {
    let lower = before_query.to_ascii_lowercase();
    let Some(idx) = lower.find(marker) else {
        return false;
    };
    let rest = &before_query[idx + marker.len()..];
    rest.split('/').next().is_some_and(|seg| !seg.is_empty())
}

/// Returns true when `url` references both a specific video id and a `list=` playlist parameter.
pub fn is_mixed_playlist_url(url: &str) -> bool {
    let without_fragment = url.split('#').next().unwrap_or(url);
    let Some((before_query, query)) = without_fragment.split_once('?') else {
        return false;
    };

    if before_query.to_ascii_lowercase().ends_with("/playlist") {
        return false;
    }

    let mut has_list = false;
    let mut has_video_param = false;

    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if value.is_empty() {
                continue;
            }
            if key.eq_ignore_ascii_case("list") {
                has_list = true;
            } else if key.eq_ignore_ascii_case("v") {
                has_video_param = true;
            }
        }
    }

    if !has_list {
        return false;
    }

    has_video_param
        || has_non_empty_path_segment_after(before_query, "youtu.be/")
        || has_non_empty_path_segment_after(before_query, "/shorts/")
        || has_non_empty_path_segment_after(before_query, "/embed/")
}

fn parse_codec_token(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("na") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Parses a single stdout line emitted by our `--progress-template` / `--print` templates.
pub fn parse_telemetry_line(line: &str) -> Option<TelemetryEvent> {
    let line = line.trim_end_matches(['\r', '\n']);

    if let Some(rest) = line.strip_prefix("UFD_PROG|") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() != 6 && parts.len() != 8 {
            return None;
        }
        let status = parts[0].trim();
        if status.is_empty() {
            return None;
        }

        let vcodec = if parts.len() == 8 {
            parse_codec_token(Some(parts[6]))
        } else {
            None
        };
        let acodec = if parts.len() == 8 {
            parse_codec_token(Some(parts[7]))
        } else {
            None
        };

        return Some(TelemetryEvent::Progress {
            status: status.to_string(),
            downloaded: parse_opt_u64_str(parts[1]).unwrap_or(0),
            total: parse_opt_u64_str(parts[2]).or_else(|| parse_opt_u64_str(parts[3])),
            speed: parse_opt_f64_str(parts[4]),
            eta: parse_opt_u64_str(parts[5]),
            vcodec,
            acodec,
        });
    }

    if let Some(rest) = line.strip_prefix("UFD_PP|") {
        let (status, name) = rest.split_once('|')?;
        let status = status.trim();
        let name = name.trim();
        if status.is_empty() {
            return None;
        }
        return Some(TelemetryEvent::PostProcess {
            status: status.to_string(),
            name: name.to_string(),
        });
    }

    if let Some(path) = line.strip_prefix("UFD_FILE|") {
        if path.is_empty() {
            return None;
        }
        return Some(TelemetryEvent::OutputFile(PathBuf::from(path)));
    }

    if let Some(title) = line.strip_prefix("UFD_TITLE|") {
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("na") {
            return None;
        }
        return Some(TelemetryEvent::Title(trimmed.to_string()));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ToolSource;

    fn sample_request() -> DownloadRequest {
        DownloadRequest {
            url: "https://www.youtube.com/watch?v=abc".to_string(),
            preset: Some(DefaultPreset::BestMp4),
            format_expr: None,
            container_override: None,
            output_dir: PathBuf::from(r"C:\Downloads"),
            filename_template: "%(title)s [%(id)s].%(ext)s".to_string(),
            is_playlist_item: false,
            playlist_title: None,
            write_subs: false,
            sub_langs: None,
            cookies_browser: None,
            cookies_file: None,
            custom_args: Vec::new(),
            ffmpeg_dir: Some(PathBuf::from(r"C:\tools\ffmpeg")),
            js_runtime: Some(ResolvedJsRuntime {
                kind: JsRuntimeKind::Deno,
                path: PathBuf::from(r"C:\tools\deno.exe"),
                source: ToolSource::Managed,
            }),
            disable_js_runtime_flag: false,
            clip_start: None,
            clip_end: None,
            embed_metadata: false,
            sponsorblock_remove: false,
            rate_limit: None,
        }
    }

    #[test]
    fn fetch_args_put_double_dash_before_leading_dash_url() {
        let url = "-abc&x=1|y";
        let args = build_fetch_args(url, false, None, None, false, None, None);
        let sep_idx = args.iter().position(|a| a == "--").expect("must contain --");
        assert_eq!(sep_idx + 2, args.len());
        assert_eq!(args[sep_idx + 1], url);
    }

    #[test]
    fn fetch_args_default_no_playlist_for_mixed_url() {
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL12345";
        assert!(is_mixed_playlist_url(url));
        assert!(is_mixed_playlist_url("https://youtu.be/abc?list=PL123"));
        assert!(!is_mixed_playlist_url(
            "https://www.youtube.com/playlist?list=PL12345"
        ));
        assert!(!is_mixed_playlist_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        ));

        let single_args = build_fetch_args(url, false, None, None, false, None, None);
        assert!(single_args.iter().any(|a| a == "--flat-playlist"));
        assert!(single_args.iter().any(|a| a == "--no-playlist-reverse"));
        assert!(single_args.iter().any(|a| a == "--no-playlist"));
        assert!(!single_args.iter().any(|a| a == "--yes-playlist"));

        let playlist_args = build_fetch_args(url, true, None, None, false, None, None);
        assert!(playlist_args.iter().any(|a| a == "--flat-playlist"));
        assert!(playlist_args.iter().any(|a| a == "--no-playlist-reverse"));
        assert!(!playlist_args.iter().any(|a| a == "--no-playlist"));
        assert!(!playlist_args.iter().any(|a| a == "--yes-playlist"));
    }

    #[test]
    fn fetch_args_cookies_file_takes_precedence_over_browser() {
        let cookies = Path::new(r"C:\cookies\cookies.txt");
        let args = build_fetch_args(
            "https://example.com/v",
            false,
            None,
            None,
            false,
            Some(CookiesBrowser::Chrome),
            Some(cookies),
        );
        assert!(args.iter().any(|a| a == "--cookies"));
        assert!(!args.iter().any(|a| a == "--cookies-from-browser"));

        let browser_args = build_fetch_args(
            "https://example.com/v",
            false,
            None,
            None,
            false,
            Some(CookiesBrowser::Firefox),
            None,
        );
        let idx = browser_args
            .iter()
            .position(|a| a == "--cookies-from-browser")
            .unwrap();
        assert_eq!(browser_args[idx + 1], "firefox");
    }

    #[test]
    fn download_args_best_mp4_uses_h264_sort() {
        let req = sample_request();
        let args = build_download_args(&req);

        let s_idx = args.iter().position(|a| a == "-S").expect("must pass -S");
        assert_eq!(args[s_idx + 1], "vcodec:h264,ext:mp4:m4a");

        let merge_idx = args
            .iter()
            .position(|a| a == "--merge-output-format")
            .expect("must pass --merge-output-format");
        assert_eq!(args[merge_idx + 1], "mp4");

        // Verify --print does not suppress progress or simulate download.
        assert!(args.contains(&"--progress".to_string()));
        assert!(args.contains(&"--no-simulate".to_string()));
        assert!(args.contains(&"--no-colors".to_string()));
        assert!(args.contains(&"--no-playlist".to_string()));

        // Verify verbatim telemetry templates without outer quotes.
        assert!(args.contains(&"download:UFD_PROG|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(info.vcodec)s|%(info.acodec)s".to_string()));
        assert!(args.contains(
            &"postprocess:UFD_PP|%(progress.status)s|%(progress.postprocessor)s".to_string()
        ));
        assert!(args.contains(&"after_move:UFD_FILE|%(filepath)s".to_string()));
        assert!(args.contains(&"before_dl:UFD_TITLE|%(title)s".to_string()));

        // Double dash strictly precedes URL.
        let sep_idx = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[sep_idx + 1], req.url);
    }

    #[test]
    fn download_args_supports_other_presets_and_subtitles() {
        let mut mkv_req = sample_request();
        mkv_req.preset = Some(DefaultPreset::BestMkv);
        let mkv_args = build_download_args(&mkv_req);
        let f_idx = mkv_args.iter().position(|a| a == "-f").unwrap();
        assert_eq!(mkv_args[f_idx + 1], "bv*+ba/b");
        let merge_idx = mkv_args
            .iter()
            .position(|a| a == "--merge-output-format")
            .unwrap();
        assert_eq!(mkv_args[merge_idx + 1], "mkv");

        let mut p1080_req = sample_request();
        p1080_req.preset = Some(DefaultPreset::P1080);
        let p1080_args = build_download_args(&p1080_req);
        assert!(p1080_args
            .windows(2)
            .any(|w| w == ["-S", "vcodec:h264,ext:mp4:m4a"]));
        assert!(p1080_args
            .windows(2)
            .any(|w| w == ["--merge-output-format", "mp4"]));
        assert!(p1080_args.iter().any(|a| a.contains("height<=1080")));

        let mut audio_req = sample_request();
        audio_req.preset = Some(DefaultPreset::AudioM4a);
        let audio_args = build_download_args(&audio_req);
        assert!(audio_args.contains(&"-x".to_string()));
        assert!(audio_args
            .windows(2)
            .any(|w| w == ["--audio-format", "m4a"]));

        let mut mp3_req = sample_request();
        mp3_req.preset = Some(DefaultPreset::AudioMp3);
        mp3_req.write_subs = true;
        mp3_req.sub_langs = Some("en,th".to_string());
        let mp3_args = build_download_args(&mp3_req);
        assert!(mp3_args
            .windows(2)
            .any(|w| w == ["--audio-format", "mp3"]));
        assert!(mp3_args.contains(&"--write-subs".to_string()));
        assert!(mp3_args.windows(2).any(|w| w == ["--sub-langs", "en,th"]));
    }

    #[test]
    fn download_args_playlist_uses_subfolder_template() {
        // (a) Explicit playlist title is sanitized and '%' escaped without %(playlist_title)s.
        let mut req = sample_request();
        req.is_playlist_item = true;
        req.playlist_title = Some("My List: 100% Best".to_string());
        let args = build_download_args(&req);
        assert!(args.contains(&"--no-playlist".to_string()));
        let o_idx = args.iter().position(|a| a == "-o").expect("must pass -o");
        assert_eq!(args[o_idx + 1], "My List 100%% Best/%(title)s [%(id)s].%(ext)s");
        assert!(!args[o_idx + 1].contains("%(playlist_title)s"));

        // (b) Missing playlist title falls back to %(playlist_title)s/.
        req.playlist_title = None;
        let fallback_args = build_download_args(&req);
        assert!(fallback_args.contains(&"--no-playlist".to_string()));
        let o_idx = fallback_args.iter().position(|a| a == "-o").unwrap();
        assert!(fallback_args[o_idx + 1].starts_with("%(playlist_title)s/"));

        // Reserved names and all-invalid titles are handled safely.
        req.playlist_title = Some("CON".to_string());
        let reserved_args = build_download_args(&req);
        let o_idx = reserved_args.iter().position(|a| a == "-o").unwrap();
        assert_eq!(reserved_args[o_idx + 1], "_CON/%(title)s [%(id)s].%(ext)s");

        req.playlist_title = Some("<>:\"/\\|?*..".to_string());
        let invalid_args = build_download_args(&req);
        let o_idx = invalid_args.iter().position(|a| a == "-o").unwrap();
        assert!(invalid_args[o_idx + 1].starts_with("%(playlist_title)s/"));
    }

    #[test]
    fn download_args_filters_bare_double_dash_from_custom_args() {
        let mut req = sample_request();
        req.custom_args = vec![
            "--no-mtime".to_string(),
            "--".to_string(),
            "--embed-thumbnail".to_string(),
        ];
        let args = build_download_args(&req);
        assert!(args.contains(&"--no-mtime".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
        let double_dash_positions: Vec<_> = args
            .iter()
            .enumerate()
            .filter_map(|(i, a)| (a == "--").then_some(i))
            .collect();
        assert_eq!(double_dash_positions, vec![args.len() - 2]);
        assert_eq!(args.last().map(String::as_str), Some(req.url.as_str()));
    }

    #[test]
    fn download_args_omits_js_runtimes_when_disabled() {
        let mut req = sample_request();
        let enabled_args = build_download_args(&req);
        assert!(enabled_args.contains(&"--js-runtimes".to_string()));

        req.disable_js_runtime_flag = true;
        let disabled_args = build_download_args(&req);
        assert!(!disabled_args.contains(&"--js-runtimes".to_string()));
    }

    #[test]
    fn parse_telemetry_handles_na_floats_and_thai_filepath() {
        assert_eq!(
            parse_telemetry_line("UFD_PROG|downloading|1024|NA|4096.0|512.5|6"),
            Some(TelemetryEvent::Progress {
                status: "downloading".to_string(),
                downloaded: 1024,
                total: Some(4096),
                speed: Some(512.5),
                eta: Some(6),
                vcodec: None,
                acodec: None,
            })
        );

        assert_eq!(
            parse_telemetry_line("UFD_PROG|downloading|2048|4096|NA|1024|2|avc1.640028|none"),
            Some(TelemetryEvent::Progress {
                status: "downloading".to_string(),
                downloaded: 2048,
                total: Some(4096),
                speed: Some(1024.0),
                eta: Some(2),
                vcodec: Some("avc1.640028".to_string()),
                acodec: Some("none".to_string()),
            })
        );

        assert_eq!(
            parse_telemetry_line("UFD_PROG|downloading|512|1024|NA|256|2|NA|mp4a.40.2"),
            Some(TelemetryEvent::Progress {
                status: "downloading".to_string(),
                downloaded: 512,
                total: Some(1024),
                speed: Some(256.0),
                eta: Some(2),
                vcodec: None,
                acodec: Some("mp4a.40.2".to_string()),
            })
        );

        assert_eq!(
            parse_telemetry_line("UFD_TITLE|ทดสอบชื่อวิดีโอ"),
            Some(TelemetryEvent::Title("ทดสอบชื่อวิดีโอ".to_string()))
        );
        assert_eq!(parse_telemetry_line("UFD_TITLE|NA"), None);
        assert_eq!(parse_telemetry_line("UFD_TITLE|  "), None);

        assert_eq!(
            parse_telemetry_line("UFD_PP|started|Merger\r\n"),
            Some(TelemetryEvent::PostProcess {
                status: "started".to_string(),
                name: "Merger".to_string(),
            })
        );

        let thai_path = r"C:\Users\ทดสอบ\วิดีโอ & เสียง.mp4";
        assert_eq!(
            parse_telemetry_line(&format!("UFD_FILE|{thai_path}")),
            Some(TelemetryEvent::OutputFile(PathBuf::from(thai_path)))
        );

        assert_eq!(parse_telemetry_line("random log output"), None);
    }

    #[test]
    fn split_custom_args_handles_quotes_and_preserves_metachars() {
        let tokens =
            split_custom_args(r#"--proxy "http://127.0.0.1:8080" --add-header "X-A: 1&2""#)
                .expect("valid custom args");
        assert_eq!(
            tokens,
            vec![
                "--proxy",
                "http://127.0.0.1:8080",
                "--add-header",
                "X-A: 1&2",
            ]
        );

        let win_path = split_custom_args(r#"--cookies "C:\Users\test\cookies.txt""#)
            .expect("valid Windows path");
        assert_eq!(win_path, vec!["--cookies", r"C:\Users\test\cookies.txt"]);

        assert!(split_custom_args(r#"--proxy "unclosed"#).is_err());
        assert_eq!(split_custom_args("   ").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn expand_custom_args_splits_multi_token_lines_and_strips_double_dash() {
        let lines = vec![
            r#"--proxy "http://127.0.0.1:8080""#.to_string(),
            "--".to_string(),
            "--no-mtime --embed-thumbnail".to_string(),
        ];
        assert_eq!(
            expand_custom_args(&lines).unwrap(),
            vec![
                "--proxy",
                "http://127.0.0.1:8080",
                "--no-mtime",
                "--embed-thumbnail",
            ]
        );
    }

    #[test]
    fn normalize_rate_limit_validates_and_uppercases_unit() {
        assert_eq!(normalize_rate_limit(None).unwrap(), None);
        assert_eq!(normalize_rate_limit(Some("  ")).unwrap(), None);
        assert_eq!(normalize_rate_limit(Some("5m")).unwrap(), Some("5M".to_string()));
        assert_eq!(normalize_rate_limit(Some("500k")).unwrap(), Some("500K".to_string()));
        assert_eq!(normalize_rate_limit(Some("1.5G")).unwrap(), Some("1.5G".to_string()));
        assert_eq!(normalize_rate_limit(Some("1048576")).unwrap(), Some("1048576".to_string()));
        assert!(normalize_rate_limit(Some("abc")).is_err());
        assert!(normalize_rate_limit(Some("-5M")).is_err());
        assert!(normalize_rate_limit(Some("5MB")).is_err());
    }

    #[test]
    fn format_download_section_validates_timestamps() {
        assert_eq!(format_download_section(None, None).unwrap(), None);
        assert_eq!(format_download_section(Some(""), Some("  ")).unwrap(), None);
        assert_eq!(
            format_download_section(Some("01:20"), Some("03:45")).unwrap(),
            Some("*01:20-03:45".to_string())
        );
        assert_eq!(
            format_download_section(Some("90"), None).unwrap(),
            Some("*90-inf".to_string())
        );
        assert_eq!(
            format_download_section(None, Some("01:02:03.5")).unwrap(),
            Some("*0-01:02:03.5".to_string())
        );
        assert!(format_download_section(Some("bad"), Some("02:00")).is_err());
        assert!(format_download_section(Some("01:02:03:04"), None).is_err());
    }

    #[test]
    fn download_args_includes_clip_embed_sponsorblock_rate_limit_and_expanded_custom_args() {
        let mut req = sample_request();
        req.clip_start = Some("01:10".to_string());
        req.clip_end = Some("02:20".to_string());
        req.embed_metadata = true;
        req.sponsorblock_remove = true;
        req.rate_limit = Some("5m".to_string());
        req.custom_args = vec![r#"--proxy "http://127.0.0.1:8080""#.to_string()];

        let args = build_download_args(&req);
        assert!(args
            .windows(2)
            .any(|w| w == ["--download-sections", "*01:10-02:20"]));
        assert!(args.contains(&"--force-keyframes-at-cuts".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--embed-chapters".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
        assert!(args
            .windows(2)
            .any(|w| w == ["--sponsorblock-remove", "sponsor"]));
        assert!(args.windows(2).any(|w| w == ["-r", "5M"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--proxy", "http://127.0.0.1:8080"]));
    }
}
