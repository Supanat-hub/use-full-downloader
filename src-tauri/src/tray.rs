use crate::commands::AppState;
use crate::config::CloseBehavior;
use crate::queue::QueueScheduler;
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, CloseRequestApi, Emitter, Manager, Runtime, Window};
use tauri_plugin_notification::NotificationExt;

pub const TRAY_ICON_ID: &str = "main-tray";
pub const MENU_SHOW_ID: &str = "show_window";
pub const MENU_QUIT_ID: &str = "quit_app";
pub const MENU_SHOW_LABEL: &str = "แสดงหน้าต่าง";
pub const MENU_QUIT_LABEL: &str = "ออกจากโปรแกรม";
pub const CLOSE_CONFIRM_REQUESTED_EVENT: &str = "close-confirm-requested";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    HideToTray,
    AskConfirm,
    AllowClose,
    CancelAndQuit,
}

/// Decides how to respond to a `CloseRequested` event given active jobs and user preference.
pub fn handle_close_decision(
    is_quitting: bool,
    has_active_jobs: bool,
    behavior: CloseBehavior,
) -> CloseDecision {
    if is_quitting || !QueueScheduler::should_hide_on_close(has_active_jobs) {
        return CloseDecision::AllowClose;
    }
    match behavior {
        CloseBehavior::HideToTray => CloseDecision::HideToTray,
        CloseBehavior::Ask => CloseDecision::AskConfirm,
        CloseBehavior::Quit => CloseDecision::CancelAndQuit,
    }
}

/// Formats the system tray tooltip text based on active job count.
pub fn format_tray_tooltip(active_count: usize) -> String {
    if active_count == 0 {
        "use-full-downloader".to_string()
    } else {
        format!("use-full-downloader — กำลังดาวน์โหลด {active_count} งาน")
    }
}

/// Updates the live system tray icon tooltip text.
pub fn update_tray_tooltip<R: Runtime>(app: &AppHandle<R>, active_count: usize) {
    if let Some(tray) = app.tray_by_id(TRAY_ICON_ID) {
        let _ = tray.set_tooltip(Some(format_tray_tooltip(active_count)));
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
        .tooltip(format_tray_tooltip(0))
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
    let behavior = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .close_behavior;

    match handle_close_decision(is_quitting, has_active_jobs, behavior) {
        CloseDecision::HideToTray => {
            api.prevent_close();
            let _ = window.hide();
            if !state.notified_tray_hide.swap(true, Ordering::SeqCst) {
                let _ = window
                    .app_handle()
                    .notification()
                    .builder()
                    .title("use-full-downloader ทำงานต่อในพื้นหลัง")
                    .body("คลิกที่ไอคอน System Tray เพื่อเปิดหน้าต่างกลับมา")
                    .show();
            }
        }
        CloseDecision::AskConfirm => {
            api.prevent_close();
            let _ = window.emit(CLOSE_CONFIRM_REQUESTED_EVENT, ());
        }
        CloseDecision::CancelAndQuit => {
            api.prevent_close();
            let app_handle = window.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app_handle.state::<AppState>();
                if state.is_quitting.swap(true, Ordering::SeqCst) {
                    return;
                }
                state.scheduler.cancel_all_and_wait().await;
                app_handle.exit(0);
            });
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
    fn close_decision_respects_all_behaviors_and_active_state() {
        assert_eq!(
            handle_close_decision(false, true, CloseBehavior::HideToTray),
            CloseDecision::HideToTray
        );
        assert_eq!(
            handle_close_decision(false, true, CloseBehavior::Ask),
            CloseDecision::AskConfirm
        );
        assert_eq!(
            handle_close_decision(false, true, CloseBehavior::Quit),
            CloseDecision::CancelAndQuit
        );
        assert_eq!(
            handle_close_decision(false, false, CloseBehavior::HideToTray),
            CloseDecision::AllowClose
        );
        assert_eq!(
            handle_close_decision(false, false, CloseBehavior::Ask),
            CloseDecision::AllowClose
        );
        assert_eq!(
            handle_close_decision(true, true, CloseBehavior::Ask),
            CloseDecision::AllowClose
        );
        assert_eq!(
            handle_close_decision(true, true, CloseBehavior::Quit),
            CloseDecision::AllowClose
        );
    }

    #[test]
    fn format_tray_tooltip_shows_active_count_when_nonzero() {
        assert_eq!(format_tray_tooltip(0), "use-full-downloader");
        assert_eq!(
            format_tray_tooltip(3),
            "use-full-downloader — กำลังดาวน์โหลด 3 งาน"
        );
    }

    #[test]
    fn tray_menu_uses_expected_thai_labels() {
        assert_eq!(MENU_SHOW_LABEL, "แสดงหน้าต่าง");
        assert_eq!(MENU_QUIT_LABEL, "ออกจากโปรแกรม");
    }
}
