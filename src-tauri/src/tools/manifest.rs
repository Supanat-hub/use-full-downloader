use crate::tools::ToolError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ToolRecord {
    pub version: String,
    pub channel: Option<String>,
    pub sha256: Option<String>,
    pub source_url: String,
    pub etag: Option<String>,
    pub last_checked_at: Option<String>,
    pub installed_at: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ToolsManifest {
    pub schema_version: u32,
    pub tools: BTreeMap<String, ToolRecord>,
}

impl Default for ToolsManifest {
    fn default() -> Self {
        Self {
            schema_version: MANIFEST_SCHEMA_VERSION,
            tools: BTreeMap::new(),
        }
    }
}

/// Returns `%LOCALAPPDATA%\use-full-downloader\bin` on Windows via `BaseDirs`.
pub fn managed_bin_dir() -> PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.data_local_dir().join("use-full-downloader").join("bin"))
        .unwrap_or_else(|| PathBuf::from("bin"))
}

/// Returns the manifest file path inside `bin_dir`.
pub fn manifest_path(bin_dir: &Path) -> PathBuf {
    bin_dir.join("tools-manifest.json")
}

/// Loads `tools-manifest.json` from `bin_dir`, falling back to default manifest if missing or corrupt.
pub fn load_manifest(bin_dir: &Path) -> ToolsManifest {
    let path = manifest_path(bin_dir);
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return ToolsManifest::default();
    };
    let Ok(parsed) = serde_json::from_str::<ToolsManifest>(&contents) else {
        return ToolsManifest::default();
    };
    if parsed.schema_version != MANIFEST_SCHEMA_VERSION {
        return ToolsManifest::default();
    }
    parsed
}

/// Atomically writes `tools-manifest.json` inside `bin_dir` via a sibling `.tmp` file.
pub fn save_manifest_atomic(bin_dir: &Path, manifest: &ToolsManifest) -> Result<(), ToolError> {
    if !bin_dir.as_os_str().is_empty() {
        std::fs::create_dir_all(bin_dir)?;
    }

    let path = manifest_path(bin_dir);
    let tmp_path = bin_dir.join("tools-manifest.json.tmp");
    let json = serde_json::to_string_pretty(manifest)?;

    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    if let Err(err) = std::fs::rename(&tmp_path, &path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn manifest_roundtrip_and_corrupt_fallback() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");

        // Missing manifest returns schema_version == 1 default.
        let initial = load_manifest(&bin_dir);
        assert_eq!(initial.schema_version, 1);
        assert!(initial.tools.is_empty());

        let mut manifest = ToolsManifest::default();
        manifest.tools.insert(
            "yt-dlp".to_string(),
            ToolRecord {
                version: "2025.01.15".to_string(),
                channel: Some("stable".to_string()),
                sha256: Some("abc123".to_string()),
                source_url: "https://example.invalid/yt-dlp.exe".to_string(),
                etag: Some("\"etag-1\"".to_string()),
                last_checked_at: Some("2025-01-15T00:00:00Z".to_string()),
                installed_at: Some("2025-01-15T00:01:00Z".to_string()),
            },
        );

        save_manifest_atomic(&bin_dir, &manifest).unwrap();
        let loaded = load_manifest(&bin_dir);
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(loaded, manifest);

        // Ensure no leftover .tmp file.
        let entries: Vec<String> = std::fs::read_dir(&bin_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["tools-manifest.json".to_string()]);

        // Corrupt JSON falls back to default schema_version == 1.
        std::fs::write(bin_dir.join("tools-manifest.json"), "{ not valid json !!!").unwrap();
        let fallback = load_manifest(&bin_dir);
        assert_eq!(fallback.schema_version, 1);
        assert!(fallback.tools.is_empty());
    }
}
