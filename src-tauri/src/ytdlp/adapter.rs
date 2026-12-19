use crate::ytdlp::dto::{RawFormat, RawMediaInfo, RawPlaylistEntry, RawThumbnail};
use crate::ytdlp::protocol::is_mixed_playlist_url;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FormatOption {
    pub format_id: String,
    pub ext: String,
    pub label: String,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub filesize: Option<u64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub tbr: Option<f64>,
    pub abr: Option<f64>,
    pub is_audio_only: bool,
    pub is_video_only: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub uploader: Option<String>,
    pub duration: Option<u64>,
    pub thumbnail_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub id: String,
    pub title: String,
    pub uploader: String,
    pub duration: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub extractor: String,
    pub webpage_url: String,
    pub is_playlist: bool,
    pub playlist_count: Option<u32>,
    pub has_mixed_playlist: bool,
    pub formats: Vec<FormatOption>,
    pub entries: Vec<PlaylistEntry>,
}

enum CodecState {
    Present(String),
    ExplicitlyNone,
    Unknown,
}

impl CodecState {
    fn from_raw(raw: Option<String>) -> Self {
        match raw.map(|s| s.trim().to_string()) {
            None => Self::Unknown,
            Some(s) if s.is_empty() => Self::Unknown,
            Some(s) if s.eq_ignore_ascii_case("none") => Self::ExplicitlyNone,
            Some(s) => Self::Present(s),
        }
    }

    fn into_option(self) -> Option<String> {
        match self {
            Self::Present(s) => Some(s),
            Self::ExplicitlyNone | Self::Unknown => None,
        }
    }
}

fn pick_best_thumbnail(thumbnails: &[RawThumbnail]) -> Option<String> {
    thumbnails
        .iter()
        .filter_map(|t| {
            let url = t.url.as_deref()?.trim();
            if url.is_empty() {
                return None;
            }
            let area = u64::from(t.width.unwrap_or(0)) * u64::from(t.height.unwrap_or(0));
            Some((area, url.to_string()))
        })
        .max_by_key(|(area, _)| *area)
        .map(|(_, url)| url)
}

fn format_label(
    ext: &str,
    height: Option<u32>,
    fps: Option<f64>,
    tbr: Option<f64>,
    abr: Option<f64>,
    is_audio_only: bool,
    is_video_only: bool,
) -> String {
    let ext_upper = ext.to_ascii_uppercase();
    if is_audio_only {
        if let Some(rate) = abr.or(tbr) {
            return format!("{ext_upper} {}kbps (audio)", rate.round() as u64);
        }
        return format!("{ext_upper} (audio)");
    }

    let mut label = String::new();
    if let Some(h) = height {
        label.push_str(&format!("{h}p"));
        if let Some(f) = fps.filter(|f| *f >= 50.0) {
            label.push_str(&format!("{}", f.round() as u32));
        }
        label.push(' ');
    }
    label.push_str(&ext_upper);
    if is_video_only {
        label.push_str(" (video only)");
    }
    label
}

fn adapt_format(raw: RawFormat) -> Option<FormatOption> {
    let format_id = raw.format_id?.trim().to_string();
    if format_id.is_empty() {
        return None;
    }

    let ext = raw
        .ext
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_ascii_lowercase();

    if ext == "mhtml" {
        return None;
    }
    if raw
        .format_note
        .as_deref()
        .is_some_and(|n| n.to_ascii_lowercase().contains("storyboard"))
    {
        return None;
    }

    let vcodec = CodecState::from_raw(raw.vcodec);
    let acodec = CodecState::from_raw(raw.acodec);

    if matches!(vcodec, CodecState::ExplicitlyNone) && matches!(acodec, CodecState::ExplicitlyNone) {
        return None;
    }

    let is_audio_only =
        matches!(vcodec, CodecState::ExplicitlyNone) && !matches!(acodec, CodecState::ExplicitlyNone);
    let is_video_only =
        !matches!(vcodec, CodecState::ExplicitlyNone) && matches!(acodec, CodecState::ExplicitlyNone);

    let filesize = raw.filesize.or(raw.filesize_approx);
    let label = format_label(
        &ext,
        raw.height,
        raw.fps,
        raw.tbr,
        raw.abr,
        is_audio_only,
        is_video_only,
    );

    Some(FormatOption {
        format_id,
        ext,
        label,
        height: raw.height,
        fps: raw.fps,
        filesize,
        vcodec: vcodec.into_option(),
        acodec: acodec.into_option(),
        tbr: raw.tbr,
        abr: raw.abr,
        is_audio_only,
        is_video_only,
    })
}

fn cmp_f64_desc(a: Option<f64>, b: Option<f64>) -> Ordering {
    let av = a.unwrap_or(-1.0);
    let bv = b.unwrap_or(-1.0);
    bv.partial_cmp(&av).unwrap_or(Ordering::Equal)
}

fn is_better_video(candidate: &FormatOption, existing: &FormatOption) -> bool {
    cmp_f64_desc(candidate.tbr, existing.tbr)
        .then_with(|| cmp_f64_desc(candidate.fps, existing.fps))
        .then_with(|| existing.filesize.cmp(&candidate.filesize))
        .is_lt()
}

fn is_better_audio(candidate: &FormatOption, existing: &FormatOption) -> bool {
    cmp_f64_desc(candidate.abr.or(candidate.tbr), existing.abr.or(existing.tbr))
        .then_with(|| existing.filesize.cmp(&candidate.filesize))
        .is_lt()
}

fn adapt_formats(raw_formats: Vec<RawFormat>) -> Vec<FormatOption> {
    let mut best_videos: HashMap<(Option<u32>, String, bool), FormatOption> = HashMap::new();
    let mut best_audios: HashMap<String, FormatOption> = HashMap::new();

    for raw in raw_formats {
        let Some(fmt) = adapt_format(raw) else {
            continue;
        };

        if fmt.is_audio_only {
            let key = fmt.ext.clone();
            match best_audios.get(&key) {
                Some(existing) if !is_better_audio(&fmt, existing) => {}
                _ => {
                    best_audios.insert(key, fmt);
                }
            }
        } else {
            let key = (fmt.height, fmt.ext.clone(), fmt.is_video_only);
            match best_videos.get(&key) {
                Some(existing) if !is_better_video(&fmt, existing) => {}
                _ => {
                    best_videos.insert(key, fmt);
                }
            }
        }
    }

    let mut videos: Vec<FormatOption> = best_videos.into_values().collect();
    videos.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| a.is_video_only.cmp(&b.is_video_only))
            .then_with(|| cmp_f64_desc(a.tbr, b.tbr))
            .then_with(|| a.ext.cmp(&b.ext))
            .then_with(|| a.format_id.cmp(&b.format_id))
    });

    let mut audios: Vec<FormatOption> = best_audios.into_values().collect();
    audios.sort_by(|a, b| {
        cmp_f64_desc(a.abr.or(a.tbr), b.abr.or(b.tbr))
            .then_with(|| a.ext.cmp(&b.ext))
            .then_with(|| a.format_id.cmp(&b.format_id))
    });

    videos.extend(audios);
    videos
}

fn adapt_entry(raw: RawPlaylistEntry) -> PlaylistEntry {
    let url = raw
        .url
        .filter(|s| !s.is_empty())
        .or_else(|| raw.webpage_url.filter(|s| !s.is_empty()))
        .unwrap_or_default();
    let thumbnail_url = raw
        .thumbnail
        .filter(|s| !s.is_empty())
        .or_else(|| raw.thumbnails.as_deref().and_then(pick_best_thumbnail));

    PlaylistEntry {
        id: raw.id.unwrap_or_default(),
        title: raw
            .title
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Untitled".to_string()),
        url,
        uploader: raw.uploader.or(raw.channel),
        duration: raw.duration,
        thumbnail_url,
    }
}

/// Adapts raw `yt-dlp --dump-single-json` output into a defensive, normalized [`MediaInfo`].
pub fn adapt_media_info(raw_json: &str, requested_url: &str) -> Result<MediaInfo, serde_json::Error> {
    let raw: RawMediaInfo = serde_json::from_str(raw_json)?;

    let is_playlist = matches!(
        raw.entry_type.as_deref(),
        Some("playlist") | Some("multi_video")
    );
    let webpage_url = raw
        .webpage_url
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| requested_url.to_string());
    let has_mixed_playlist =
        is_mixed_playlist_url(requested_url) || is_mixed_playlist_url(&webpage_url);
    let thumbnail_url = raw
        .thumbnail
        .filter(|s| !s.is_empty())
        .or_else(|| raw.thumbnails.as_deref().and_then(pick_best_thumbnail));
    let extractor = raw
        .extractor_key
        .or(raw.extractor)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let formats = adapt_formats(raw.formats.unwrap_or_default());
    let entries: Vec<PlaylistEntry> = raw
        .entries
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(adapt_entry)
        .collect();
    let playlist_count = if is_playlist {
        raw.playlist_count
            .or_else(|| u32::try_from(entries.len()).ok())
    } else {
        None
    };

    Ok(MediaInfo {
        id: raw.id.unwrap_or_default(),
        title: raw
            .title
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Untitled".to_string()),
        uploader: raw.uploader.or(raw.channel).unwrap_or_default(),
        duration: raw.duration,
        thumbnail_url,
        extractor,
        webpage_url,
        is_playlist,
        playlist_count,
        has_mixed_playlist,
        formats,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINGLE_VIDEO_JSON: &str = include_str!("../../tests/fixtures/single_video.json");
    const FLAT_PLAYLIST_JSON: &str = include_str!("../../tests/fixtures/flat_playlist.json");
    const DRIFTED_SCHEMA_JSON: &str = include_str!("../../tests/fixtures/drifted_schema.json");

    #[test]
    fn adapts_single_video_sorts_and_deduplicates_formats() {
        let info = adapt_media_info(
            SINGLE_VIDEO_JSON,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL999",
        )
        .expect("single_video.json should adapt");

        assert_eq!(info.id, "dQw4w9WgXcQ");
        assert_eq!(info.title, "Sample Video Title");
        assert_eq!(info.uploader, "Sample Channel");
        assert_eq!(info.duration, Some(212));
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg")
        );
        assert_eq!(info.extractor, "Youtube");
        assert!(!info.is_playlist);
        assert_eq!(info.playlist_count, None);
        assert!(info.has_mixed_playlist);
        assert!(info.entries.is_empty());

        // Storyboard mhtml must be filtered out.
        assert!(!info.formats.iter().any(|f| f.format_id == "sb0"));

        // Video formats come before audio-only formats and are sorted best-first by height desc.
        let first_audio_idx = info
            .formats
            .iter()
            .position(|f| f.is_audio_only)
            .expect("should contain audio-only formats");
        assert!(first_audio_idx > 0);
        let videos = &info.formats[..first_audio_idx];
        let audios = &info.formats[first_audio_idx..];

        assert!(videos.iter().all(|f| !f.is_audio_only));
        assert!(audios.iter().all(|f| f.is_audio_only));

        // 1080p video-only MP4 deduplicated to higher-bitrate format 399 (4200 kbps) over 137 (2800 kbps).
        let mp4_1080_video_only: Vec<_> = videos
            .iter()
            .filter(|f| f.height == Some(1080) && f.ext == "mp4" && f.is_video_only)
            .collect();
        assert_eq!(mp4_1080_video_only.len(), 1);
        assert_eq!(mp4_1080_video_only[0].format_id, "399");

        // 720p muxed (22) and 720p video-only (136) remain distinct.
        assert!(videos
            .iter()
            .any(|f| f.format_id == "22" && !f.is_video_only && !f.is_audio_only));
        assert!(videos.iter().any(|f| f.format_id == "136" && f.is_video_only));

        // Videos sorted by height descending.
        for pair in videos.windows(2) {
            assert!(pair[0].height.unwrap_or(0) >= pair[1].height.unwrap_or(0));
        }

        // Audio m4a deduplicated to higher-bitrate format 140 (129.4 kbps) over 139 (48.8 kbps).
        let m4a_audios: Vec<_> = audios.iter().filter(|f| f.ext == "m4a").collect();
        assert_eq!(m4a_audios.len(), 1);
        assert_eq!(m4a_audios[0].format_id, "140");
        assert!(audios.iter().any(|f| f.format_id == "251" && f.ext == "webm"));
    }

    #[test]
    fn adapts_flat_playlist_entries() {
        let info = adapt_media_info(
            FLAT_PLAYLIST_JSON,
            "https://www.youtube.com/playlist?list=PL1234567890",
        )
        .expect("flat_playlist.json should adapt");

        assert!(info.is_playlist);
        assert!(!info.has_mixed_playlist);
        assert_eq!(info.playlist_count, Some(3));
        assert_eq!(info.id, "PL1234567890");
        assert_eq!(info.title, "Sample Playlist");
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/aaa111/maxresdefault.jpg")
        );
        assert_eq!(info.entries.len(), 3);

        assert_eq!(info.entries[0].id, "aaa111");
        assert_eq!(info.entries[0].title, "First Entry");
        assert_eq!(info.entries[0].uploader.as_deref(), Some("Author One"));
        assert_eq!(info.entries[0].duration, Some(180));
        assert_eq!(
            info.entries[0].thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/aaa111/mqdefault.jpg")
        );

        // Falls back to channel when uploader is absent.
        assert_eq!(info.entries[1].uploader.as_deref(), Some("Author Two"));
        assert_eq!(info.entries[1].duration, Some(245));

        // Handles missing uploader, thumbnails, and null duration.
        assert_eq!(info.entries[2].id, "ccc333");
        assert_eq!(info.entries[2].uploader, None);
        assert_eq!(info.entries[2].duration, None);
        assert_eq!(info.entries[2].thumbnail_url, None);
    }

    #[test]
    fn adapts_drifted_schema_without_error() {
        let info = adapt_media_info(
            DRIFTED_SCHEMA_JSON,
            "https://example.com/watch?v=drift001",
        )
        .expect("drifted_schema.json should adapt without error");

        assert_eq!(info.id, "drift001");
        assert_eq!(info.title, "Future Schema Video");
        assert_eq!(info.uploader, "Future Uploader");
        assert_eq!(info.duration, Some(123));
        assert_eq!(info.extractor, "future_site");
        assert!(!info.is_playlist);
        assert!(!info.has_mixed_playlist);
        assert!(info.formats.is_empty());
        assert!(info.entries.is_empty());
    }

    #[test]
    fn adapts_drifted_format_numeric_strings_and_nulls() {
        let raw = r#"{
            "id": 99999,
            "title": "Drifted Formats",
            "duration": "45.6",
            "formats": [
                {
                    "format_id": "f1",
                    "ext": "mp4",
                    "height": "1080",
                    "fps": "59.94",
                    "filesize": null,
                    "filesize_approx": "2048000.4",
                    "tbr": "NA",
                    "abr": "None",
                    "vcodec": "avc1",
                    "acodec": "mp4a",
                    "unknown_nested": {"x": [1, 2, 3]}
                },
                {
                    "format_id": "f2",
                    "ext": "m4a",
                    "vcodec": "none",
                    "acodec": "mp4a",
                    "tbr": 128.5,
                    "abr": "N/A",
                    "filesize": "not-a-number"
                }
            ]
        }"#;

        let info = adapt_media_info(raw, "https://example.com/video").unwrap();
        assert_eq!(info.id, "99999");
        assert_eq!(info.duration, Some(46));
        assert_eq!(info.formats.len(), 2);

        let f1 = info.formats.iter().find(|f| f.format_id == "f1").unwrap();
        assert_eq!(f1.height, Some(1080));
        assert_eq!(f1.fps, Some(59.94));
        assert_eq!(f1.filesize, Some(2048000));
        assert_eq!(f1.tbr, None);
        assert_eq!(f1.abr, None);
        assert!(!f1.is_audio_only);
        assert!(!f1.is_video_only);

        let f2 = info.formats.iter().find(|f| f.format_id == "f2").unwrap();
        assert!(f2.is_audio_only);
        assert_eq!(f2.tbr, Some(128.5));
        assert_eq!(f2.abr, None);
        assert_eq!(f2.filesize, None);
    }

    #[test]
    fn skips_null_playlist_entries() {
        let raw = r#"{
            "_type": "playlist",
            "id": "PLnull",
            "title": "Playlist With Deleted Items",
            "entries": [
                {
                    "id": "ok1",
                    "title": "Available Video",
                    "url": "https://www.youtube.com/watch?v=ok1"
                },
                null,
                {
                    "id": "ok2",
                    "title": "Another Video",
                    "url": "https://www.youtube.com/watch?v=ok2"
                }
            ]
        }"#;

        let info = adapt_media_info(raw, "https://www.youtube.com/playlist?list=PLnull")
            .expect("playlist with null entries should parse");
        assert!(info.is_playlist);
        assert_eq!(info.entries.len(), 2);
        assert_eq!(info.playlist_count, Some(2));
        assert_eq!(info.entries[0].id, "ok1");
        assert_eq!(info.entries[1].id, "ok2");
    }
}
