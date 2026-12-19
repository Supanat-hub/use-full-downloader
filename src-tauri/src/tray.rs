use crate::commands::AppState;
use crate::queue::QueueScheduler;
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, CloseRequestApi, Manager, Runtime, Window};

pub const TRAY_ICON_ID: &str = "main-tray";
pub const MENU_SHOW_ID: &str = "show_window";
pub const MENU_QUIT_ID: &str = "quit_app";
pub const MENU_SHOW_LABEL: &str = "แสดงหน้าต่าง";
pub const MENU_QUIT_LABEL: &str = "ออกจากโปรแกรม";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    HideToTray,
    AllowClose,
}

/// Decides whether a `CloseRequested` event should hide to the system tray or allow exiting.
pub fn handle_close_decision(is_quitting: bool, has_active_jobs: bool) -> CloseDecision {
    if is_quitting {
        return CloseDecision::AllowClose;
    }
    if QueueScheduler::should_hide_on_close(has_active_jobs) {
        CloseDecision::HideToTray
    } else {
        CloseDecision::AllowClose
    }
}

/// Restores, unminimizes, shows, and focuses the main application window.
pub fn restore_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Builds and registers the system tray icon and Thai context menu.
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, MENU_SHOW_ID, MENU_SHOW_LABEL, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, MENU_QUIT_LABEL, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ICON_ID)
        .tooltip("use-full-downloader")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_SHOW_ID => restore_main_window(app),
            MENU_QUIT_ID => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    if state.is_quitting.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    state.scheduler.cancel_all_and_wait().await;
                    app_handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                restore_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// Handles `WindowEvent::CloseRequested` for the main window.
pub fn handle_window_close_requested<R: Runtime>(window: &Window<R>, api: &CloseRequestApi) {
    let state = window.state::<AppState>();
    let is_quitting = state.is_quitting.load(Ordering::SeqCst);
    let has_active_jobs = state.scheduler.has_active_jobs();

    match handle_close_decision(is_quitting, has_active_jobs) {
        CloseDecision::HideToTray => {
            api.prevent_close();
            let _ = window.hide();
        }
        CloseDecision::AllowClose => {
            if !is_quitting {
                state.is_quitting.store(true, Ordering::SeqCst);
                window.app_handle().exit(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_decision_hides_only_when_active_and_not_quitting() {
        assert_eq!(handle_close_decision(false, true), CloseDecision::HideToTray);
        assert_eq!(handle_close_decision(false, false), CloseDecision::AllowClose);
        assert_eq!(handle_close_decision(true, true), CloseDecision::AllowClose);
        assert_eq!(handle_close_decision(true, false), CloseDecision::AllowClose);
    }

    #[test]
    fn tray_menu_uses_expected_thai_labels() {
        assert_eq!(MENU_SHOW_LABEL, "แสดงหน้าต่าง");
        assert_eq!(MENU_QUIT_LABEL, "ออกจากโปรแกรม");
    }
}
