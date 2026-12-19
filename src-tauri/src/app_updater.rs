use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_updater::UpdaterExt;

pub const APP_UPDATE_AVAILABLE_EVENT: &str = "app-update-available";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AppUpdateInfo {
    pub version: String,
    pub current_version: String,
    pub body: Option<String>,
    pub date: Option<String>,
}

/// Returns whether the updater plugin should attempt remote checks.
pub fn should_check_app_update(updater_enabled: bool) -> bool {
    updater_enabled
}

/// Validates that installing an app update is permitted (plugin configured and no active jobs).
pub fn ensure_can_install_app_update(
    updater_enabled: bool,
    has_active_jobs: bool,
) -> Result<(), String> {
    if !updater_enabled {
        return Err("App updater is not configured in this unsigned local build.".to_string());
    }
    if has_active_jobs {
        return Err(
            "Cannot install app update while downloads are active. Cancel or wait for active downloads to finish."
                .to_string(),
        );
    }
    Ok(())
}

fn should_treat_check_error_as_offline(err: &tauri_plugin_updater::Error) -> bool {
    matches!(
        err,
        tauri_plugin_updater::Error::Reqwest(_)
            | tauri_plugin_updater::Error::Network(_)
            | tauri_plugin_updater::Error::ReleaseNotFound
    )
}

/// Checks for signed app updates via `tauri-plugin-updater`.
/// Returns `Ok(None)` when updater is disabled, no update exists, or the remote is offline/unreachable.
pub async fn check_app_update<R: Runtime>(
    app: &AppHandle<R>,
    updater_enabled: bool,
) -> Result<Option<AppUpdateInfo>, String> {
    if !should_check_app_update(updater_enabled) {
        return Ok(None);
    }

    let updater = app
        .updater()
        .map_err(|e| format!("Failed to initialize app updater: {e}"))?;

    match updater.check().await {
        Ok(Some(update)) => {
            let info = AppUpdateInfo {
                version: update.version,
                current_version: update.current_version,
                body: update.body,
                date: update.date.map(|d| d.to_string()),
            };
            let _ = app.emit(APP_UPDATE_AVAILABLE_EVENT, &info);
            Ok(Some(info))
        }
        Ok(None) => Ok(None),
        Err(err) if should_treat_check_error_as_offline(&err) => Ok(None),
        Err(err) => Err(format!("Failed to check for app updates: {err}")),
    }
}

/// Downloads and installs a signed app update via `tauri-plugin-updater`, then restarts the app.
pub async fn install_app_update<R: Runtime>(
    app: &AppHandle<R>,
    updater_enabled: bool,
    has_active_jobs: impl Fn() -> bool,
) -> Result<(), String> {
    ensure_can_install_app_update(updater_enabled, has_active_jobs())?;

    let updater = app
        .updater()
        .map_err(|e| format!("Failed to initialize app updater: {e}"))?;

    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Failed to check for app updates: {e}"))?
    else {
        return Err("No app update is currently available.".to_string());
    };

    ensure_can_install_app_update(updater_enabled, has_active_jobs())?;

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Failed to download or install app update: {e}"))?;

    ensure_can_install_app_update(updater_enabled, has_active_jobs())?;

    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_update_info_roundtrips_json() {
        let info = AppUpdateInfo {
            version: "3.1.0".to_string(),
            current_version: "3.0.0".to_string(),
            body: Some("Bug fixes".to_string()),
            date: Some("2026-12-19T12:00:00Z".to_string()),
        };
        let json = serde_json::to_string(&info).unwrap();
        let parsed: AppUpdateInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, info);
    }

    #[test]
    fn check_gating_respects_updater_enabled() {
        assert!(!should_check_app_update(false));
        assert!(should_check_app_update(true));
    }

    #[test]
    fn install_gating_rejects_disabled_or_active_jobs() {
        assert!(ensure_can_install_app_update(false, false).is_err());
        assert!(ensure_can_install_app_update(false, true).is_err());
        assert!(ensure_can_install_app_update(true, true).is_err());
        assert!(ensure_can_install_app_update(true, false).is_ok());
    }

    #[test]
    fn offline_and_missing_release_errors_return_none() {
        assert!(should_treat_check_error_as_offline(
            &tauri_plugin_updater::Error::ReleaseNotFound
        ));
        assert!(should_treat_check_error_as_offline(
            &tauri_plugin_updater::Error::Network("offline".to_string())
        ));
        assert!(!should_treat_check_error_as_offline(
            &tauri_plugin_updater::Error::EmptyEndpoints
        ));
        assert!(!should_treat_check_error_as_offline(
            &tauri_plugin_updater::Error::InvalidUpdaterFormat
        ));
    }
}
