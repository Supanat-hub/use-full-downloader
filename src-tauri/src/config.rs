use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    #[default]
    Simple,
    Advanced,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefaultPreset {
    #[default]
    BestMp4,
    BestMkv,
    P1080,
    P720,
    AudioM4a,
    AudioMp3,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum YtDlpChannel {
    #[default]
    Stable,
    Nightly,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    #[default]
    HideToTray,
    Ask,
    Quit,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CookiesBrowser {
    Chrome,
    Edge,
    Firefox,
    Brave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct CustomToolPaths {
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub deno: Option<PathBuf>,
    pub node: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub output_dir: PathBuf,
    pub ui_mode: UiMode,
    pub theme: ThemeMode,
    pub max_concurrent: u8,
    pub default_preset: DefaultPreset,
    pub ytdlp_channel: YtDlpChannel,
    pub cookies_browser: Option<CookiesBrowser>,
    pub cookies_file: Option<PathBuf>,
    pub custom_paths: CustomToolPaths,
    pub filename_template: String,
    pub custom_ytdlp_args: Vec<String>,
    pub close_behavior: CloseBehavior,
    pub notify_on_complete: bool,
    pub embed_metadata: bool,
    pub sponsorblock_remove: bool,
    pub rate_limit: Option<String>,
}

fn default_notify_on_complete() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_dir: default_output_dir(),
            ui_mode: UiMode::default(),
            theme: ThemeMode::default(),
            max_concurrent: 2,
            default_preset: DefaultPreset::default(),
            ytdlp_channel: YtDlpChannel::default(),
            cookies_browser: None,
            cookies_file: None,
            custom_paths: CustomToolPaths::default(),
            filename_template: "%(title)s [%(id)s].%(ext)s".to_string(),
            custom_ytdlp_args: Vec::new(),
            close_behavior: CloseBehavior::default(),
            notify_on_complete: default_notify_on_complete(),
            embed_metadata: false,
            sponsorblock_remove: false,
            rate_limit: None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML serialization error: {0}")]
    Serialize(#[from] toml::ser::Error),
}

fn default_output_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|dirs| {
            dirs.download_dir()
                .map(Path::to_path_buf)
                .or_else(|| Some(dirs.home_dir().join("Downloads")))
        })
        .unwrap_or_else(|| PathBuf::from("Downloads"))
}

/// Returns the default configuration file path (`%APPDATA%\use-full-downloader\config.toml` on Windows via `BaseDirs`).
pub fn default_config_path() -> PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.config_dir().join("use-full-downloader").join("config.toml"))
        .unwrap_or_else(|| PathBuf::from("config.toml"))
}

/// Loads configuration from `path`, falling back to defaults if the file is missing or corrupt.
pub fn load_config(path: &Path) -> AppConfig {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = match toml::from_str(&contents) {
        Ok(parsed) => parsed,
        Err(_) => return AppConfig::default(),
    };
    cfg.max_concurrent = cfg.max_concurrent.clamp(1, 4);
    cfg
}

/// Atomically persists `cfg` to `path` by writing and flushing a sibling `.tmp` file then renaming.
pub fn save_config_atomic(path: &Path, cfg: &AppConfig) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let mut normalized = cfg.clone();
    normalized.max_concurrent = normalized.max_concurrent.clamp(1, 4);
    let toml_content = toml::to_string_pretty(&normalized)?;

    let tmp_path = {
        let mut os = path.as_os_str().to_os_string();
        os.push(".tmp");
        PathBuf::from(os)
    };

    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(toml_content.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[test]
    fn roundtrip_toml_preserves_all_fields() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");

        let cfg = AppConfig {
            output_dir: PathBuf::from("C:/Downloads/Media"),
            ui_mode: UiMode::Advanced,
            theme: ThemeMode::Dark,
            max_concurrent: 3,
            default_preset: DefaultPreset::AudioMp3,
            ytdlp_channel: YtDlpChannel::Nightly,
            cookies_browser: Some(CookiesBrowser::Firefox),
            cookies_file: Some(PathBuf::from("C:/cookies/cookies.txt")),
            custom_paths: CustomToolPaths {
                ytdlp: Some(PathBuf::from("C:/tools/yt-dlp.exe")),
                ffmpeg: Some(PathBuf::from("C:/tools/ffmpeg.exe")),
                deno: Some(PathBuf::from("C:/tools/deno.exe")),
                node: Some(PathBuf::from("C:/tools/node.exe")),
            },
            filename_template: "%(uploader)s - %(title)s.%(ext)s".to_string(),
            custom_ytdlp_args: vec!["--no-mtime".to_string(), "--embed-thumbnail".to_string()],
            close_behavior: CloseBehavior::Ask,
            notify_on_complete: false,
            embed_metadata: true,
            sponsorblock_remove: true,
            rate_limit: Some("5M".to_string()),
        };

        save_config_atomic(&path, &cfg).unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn legacy_toml_without_new_fields_uses_defaults() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("legacy.toml");
        std::fs::write(
            &path,
            r#"output_dir = "C:/Downloads"
ui_mode = "simple"
theme = "dark"
max_concurrent = 2
default_preset = "best_mp4"
ytdlp_channel = "stable"
filename_template = "%(title)s [%(id)s].%(ext)s"
custom_ytdlp_args = []
"#,
        )
        .unwrap();

        let loaded = load_config(&path);
        assert_eq!(loaded.close_behavior, CloseBehavior::HideToTray);
        assert!(loaded.notify_on_complete);
        assert!(!loaded.embed_metadata);
        assert!(!loaded.sponsorblock_remove);
        assert_eq!(loaded.rate_limit, None);
    }

    #[test]
    fn missing_file_returns_defaults() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("does-not-exist.toml");

        let cfg = load_config(&path);
        assert_eq!(cfg.ui_mode, UiMode::Simple);
        assert_eq!(cfg.theme, ThemeMode::Auto);
        assert_eq!(cfg.max_concurrent, 2);
        assert_eq!(cfg.default_preset, DefaultPreset::BestMp4);
        assert_eq!(cfg.ytdlp_channel, YtDlpChannel::Stable);
        assert_eq!(cfg.filename_template, "%(title)s [%(id)s].%(ext)s");
        assert_eq!(cfg.cookies_browser, None);
        assert_eq!(cfg.cookies_file, None);
        assert_eq!(cfg.custom_paths, CustomToolPaths::default());
        assert!(cfg.custom_ytdlp_args.is_empty());
    }

    #[test]
    fn corrupt_toml_falls_back_to_defaults() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("corrupt.toml");
        std::fs::write(&path, "this is = [not valid toml\nui_mode = ???").unwrap();

        let loaded = load_config(&path);
        assert_eq!(loaded, AppConfig::default());
    }

    #[test]
    fn max_concurrent_clamped_to_1_4() {
        let dir = TempDir::new().unwrap();

        let low_path = dir.path().join("low.toml");
        std::fs::write(&low_path, "max_concurrent = 0\n").unwrap();
        assert_eq!(load_config(&low_path).max_concurrent, 1);

        let high_path = dir.path().join("high.toml");
        std::fs::write(&high_path, "max_concurrent = 99\n").unwrap();
        assert_eq!(load_config(&high_path).max_concurrent, 4);

        let mut cfg = AppConfig {
            max_concurrent: 0,
            ..Default::default()
        };
        let saved_low = dir.path().join("saved_low.toml");
        save_config_atomic(&saved_low, &cfg).unwrap();
        assert_eq!(load_config(&saved_low).max_concurrent, 1);

        cfg.max_concurrent = 99;
        let saved_high = dir.path().join("saved_high.toml");
        save_config_atomic(&saved_high, &cfg).unwrap();
        assert_eq!(load_config(&saved_high).max_concurrent, 4);
    }

    #[test]
    fn atomic_save_leaves_no_tmp_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("nested").join("config.toml");

        let mut cfg = AppConfig::default();
        save_config_atomic(&path, &cfg).unwrap();

        // Overwrite existing file atomically as well.
        cfg.ui_mode = UiMode::Advanced;
        save_config_atomic(&path, &cfg).unwrap();

        assert!(path.exists());
        assert_eq!(load_config(&path).ui_mode, UiMode::Advanced);
        let parent = path.parent().unwrap();
        let entries: Vec<String> = std::fs::read_dir(parent)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["config.toml".to_string()]);
    }

    #[test]
    fn default_config_path_ends_with_app_dir_and_config_toml() {
        let path = default_config_path();
        assert_eq!(path.file_name(), Some(std::ffi::OsStr::new("config.toml")));
        assert_eq!(
            path.parent().and_then(|p| p.file_name()),
            Some(std::ffi::OsStr::new("use-full-downloader"))
        );
    }
}
