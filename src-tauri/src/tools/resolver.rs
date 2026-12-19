use crate::config::CustomToolPaths;
use crate::tools::{JsRuntimeKind, ToolId, ToolSource};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTool {
    pub id: ToolId,
    pub path: PathBuf,
    pub source: ToolSource,
    pub has_rollback: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ResolvedJsRuntime {
    pub kind: JsRuntimeKind,
    pub path: PathBuf,
    pub source: ToolSource,
}

/// Searches `PATH` for `name` (appending `.exe` on Windows).
pub fn system_path_lookup(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        #[cfg(windows)]
        {
            if !name.to_ascii_lowercase().ends_with(".exe") {
                let candidate = dir.join(format!("{name}.exe"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            let exact = dir.join(name);
            if exact.is_file() {
                return Some(exact);
            }
            for ext in ["cmd", "bat"] {
                let candidate = dir.join(format!("{name}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let exact = dir.join(name);
            if exact.is_file() {
                return Some(exact);
            }
        }
    }
    None
}

fn custom_path_for(id: ToolId, custom: &CustomToolPaths) -> Option<PathBuf> {
    let candidate = match id {
        ToolId::YtDlp => custom.ytdlp.clone(),
        ToolId::Ffmpeg => custom.ffmpeg.clone(),
        ToolId::Ffprobe => custom
            .ffmpeg
            .as_deref()
            .filter(|p| p.is_file())
            .and_then(|p| p.parent())
            .map(|dir| dir.join(ToolId::Ffprobe.exe_name())),
        ToolId::Deno => custom.deno.clone(),
    }?;
    candidate.is_file().then_some(candidate)
}

/// Resolves a sidecar tool by precedence: custom path -> managed bin dir -> system PATH.
pub fn resolve_tool(
    id: ToolId,
    custom: &CustomToolPaths,
    bin_dir: &Path,
    path_lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Option<ResolvedTool> {
    if let Some(path) = custom_path_for(id, custom) {
        return Some(ResolvedTool {
            id,
            path,
            source: ToolSource::Custom,
            has_rollback: false,
        });
    }

    let managed_path = bin_dir.join(id.exe_name());
    if managed_path.is_file() {
        let has_rollback = bin_dir.join(id.prev_exe_name()).is_file();
        return Some(ResolvedTool {
            id,
            path: managed_path,
            source: ToolSource::Managed,
            has_rollback,
        });
    }

    path_lookup(id.manifest_key()).map(|path| ResolvedTool {
        id,
        path,
        source: ToolSource::SystemPath,
        has_rollback: false,
    })
}

/// Resolves a JS runtime by precedence: custom deno -> managed deno -> PATH deno -> custom node -> PATH node.
pub fn resolve_js_runtime(
    custom: &CustomToolPaths,
    bin_dir: &Path,
    path_lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Option<ResolvedJsRuntime> {
    if let Some(deno) = resolve_tool(ToolId::Deno, custom, bin_dir, &path_lookup) {
        return Some(ResolvedJsRuntime {
            kind: JsRuntimeKind::Deno,
            path: deno.path,
            source: deno.source,
        });
    }

    if let Some(custom_node) = custom.node.as_deref().filter(|p| p.is_file()) {
        return Some(ResolvedJsRuntime {
            kind: JsRuntimeKind::Node,
            path: custom_node.to_path_buf(),
            source: ToolSource::Custom,
        });
    }

    path_lookup("node").map(|path| ResolvedJsRuntime {
        kind: JsRuntimeKind::Node,
        path,
        source: ToolSource::SystemPath,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, b"fake-binary").unwrap();
    }

    #[test]
    fn ytdlp_prefers_custom_then_managed_then_system_path() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let custom_dir = dir.path().join("custom");
        let sys_dir = dir.path().join("sys");

        let custom_ytdlp = custom_dir.join("my-yt-dlp.exe");
        let managed_ytdlp = bin_dir.join(ToolId::YtDlp.exe_name());
        let managed_prev = bin_dir.join(ToolId::YtDlp.prev_exe_name());
        let sys_ytdlp = sys_dir.join(ToolId::YtDlp.exe_name());

        touch(&custom_ytdlp);
        touch(&managed_ytdlp);
        touch(&managed_prev);
        touch(&sys_ytdlp);

        let sys_lookup = |name: &str| {
            if name == "yt-dlp" {
                Some(sys_ytdlp.clone())
            } else {
                None
            }
        };

        // 1. Custom wins over managed & system PATH
        let custom = CustomToolPaths {
            ytdlp: Some(custom_ytdlp.clone()),
            ..Default::default()
        };
        let resolved = resolve_tool(ToolId::YtDlp, &custom, &bin_dir, sys_lookup).unwrap();
        assert_eq!(resolved.id, ToolId::YtDlp);
        assert_eq!(resolved.path, custom_ytdlp);
        assert_eq!(resolved.source, ToolSource::Custom);
        assert!(!resolved.has_rollback);

        // 2. Managed wins over system PATH and reports has_rollback when yt-dlp.prev.exe exists
        let no_custom = CustomToolPaths::default();
        let resolved = resolve_tool(ToolId::YtDlp, &no_custom, &bin_dir, sys_lookup).unwrap();
        assert_eq!(resolved.path, managed_ytdlp);
        assert_eq!(resolved.source, ToolSource::Managed);
        assert!(resolved.has_rollback);

        // 3. Removing prev clears has_rollback
        std::fs::remove_file(&managed_prev).unwrap();
        let resolved = resolve_tool(ToolId::YtDlp, &no_custom, &bin_dir, sys_lookup).unwrap();
        assert_eq!(resolved.source, ToolSource::Managed);
        assert!(!resolved.has_rollback);

        // 4. Removing managed falls back to system PATH
        std::fs::remove_file(&managed_ytdlp).unwrap();
        let resolved = resolve_tool(ToolId::YtDlp, &no_custom, &bin_dir, sys_lookup).unwrap();
        assert_eq!(resolved.path, sys_ytdlp);
        assert_eq!(resolved.source, ToolSource::SystemPath);
        assert!(!resolved.has_rollback);
    }

    #[test]
    fn js_runtime_prefers_custom_deno_then_managed_deno_then_path_deno_then_path_node() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let custom_dir = dir.path().join("custom");
        let sys_dir = dir.path().join("sys");

        let custom_deno = custom_dir.join("deno.exe");
        let managed_deno = bin_dir.join(ToolId::Deno.exe_name());
        let sys_deno = sys_dir.join("deno.exe");
        let sys_node = sys_dir.join("node.exe");

        touch(&custom_deno);
        touch(&managed_deno);
        touch(&sys_deno);
        touch(&sys_node);

        let both_on_path = |name: &str| match name {
            "deno" => Some(sys_deno.clone()),
            "node" => Some(sys_node.clone()),
            _ => None,
        };
        let only_node_on_path = |name: &str| match name {
            "node" => Some(sys_node.clone()),
            _ => None,
        };

        // 1. Custom deno wins over everything
        let custom = CustomToolPaths {
            deno: Some(custom_deno.clone()),
            ..Default::default()
        };
        let rt = resolve_js_runtime(&custom, &bin_dir, both_on_path).unwrap();
        assert_eq!(rt.kind, JsRuntimeKind::Deno);
        assert_eq!(rt.path, custom_deno);
        assert_eq!(rt.source, ToolSource::Custom);

        // 2. Managed deno wins over PATH deno and PATH node
        let empty_custom = CustomToolPaths::default();
        let rt = resolve_js_runtime(&empty_custom, &bin_dir, both_on_path).unwrap();
        assert_eq!(rt.kind, JsRuntimeKind::Deno);
        assert_eq!(rt.path, managed_deno);
        assert_eq!(rt.source, ToolSource::Managed);

        // 3. Removing managed deno falls back to PATH deno (not node)
        std::fs::remove_file(&managed_deno).unwrap();
        let rt = resolve_js_runtime(&empty_custom, &bin_dir, both_on_path).unwrap();
        assert_eq!(rt.kind, JsRuntimeKind::Deno);
        assert_eq!(rt.path, sys_deno);
        assert_eq!(rt.source, ToolSource::SystemPath);

        // 4. Only when no deno is present does node fallback trigger
        let rt = resolve_js_runtime(&empty_custom, &bin_dir, only_node_on_path).unwrap();
        assert_eq!(rt.kind, JsRuntimeKind::Node);
        assert_eq!(rt.path, sys_node);
        assert_eq!(rt.source, ToolSource::SystemPath);

        // 5. Neither deno nor node -> None
        let rt = resolve_js_runtime(&empty_custom, &bin_dir, |_| None);
        assert_eq!(rt, None);
    }

    #[test]
    fn missing_custom_path_falls_through_to_managed() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let managed_ffmpeg = bin_dir.join(ToolId::Ffmpeg.exe_name());
        touch(&managed_ffmpeg);

        let custom = CustomToolPaths {
            ffmpeg: Some(dir.path().join("does-not-exist").join("ffmpeg.exe")),
            ..Default::default()
        };

        let resolved = resolve_tool(ToolId::Ffmpeg, &custom, &bin_dir, |_| None).unwrap();
        assert_eq!(resolved.id, ToolId::Ffmpeg);
        assert_eq!(resolved.path, managed_ffmpeg);
        assert_eq!(resolved.source, ToolSource::Managed);
        assert!(!resolved.has_rollback);
    }
}
