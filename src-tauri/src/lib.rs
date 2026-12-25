pub mod app_updater;
pub mod commands;
pub mod config;
pub mod queue;
pub mod thumbnail;
pub mod tools;
pub mod tray;
pub mod ytdlp;

use crate::commands::{AppState, QUEUE_JOB_UPDATED_EVENT};
use crate::config::{default_config_path, load_config};
use crate::queue::job::JobStatus;
use crate::queue::{EmitFn, QueueScheduler};
use crate::thumbnail::{default_cache_dir, ThumbnailCache, DEFAULT_MAX_CACHE_BYTES};
use crate::tools::manifest::{load_manifest, managed_bin_dir};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::restore_main_window(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let updater_enabled = app.config().plugins.0.contains_key("updater");
            if updater_enabled {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }

            let config_path = default_config_path();
            let loaded_cfg = load_config(&config_path);
            let max_concurrent = loaded_cfg.max_concurrent;
            let config = Arc::new(Mutex::new(loaded_cfg));

            let bin_dir = managed_bin_dir();
            let manifest = Mutex::new(load_manifest(&bin_dir));

            let cache_dir = default_cache_dir().unwrap_or_else(|| {
                app.path()
                    .app_cache_dir()
                    .unwrap_or_else(|_| PathBuf::from("cache"))
                    .join("thumbs")
            });
            let thumb_cache = ThumbnailCache::new(cache_dir, DEFAULT_MAX_CACHE_BYTES);

            let app_handle = app.handle().clone();
            let emit_fn: EmitFn = Arc::new(move |job| {
                let is_done = job.status == JobStatus::Done;
                let done_title = is_done.then(|| job.title.clone());
                let _ = app_handle.emit(QUEUE_JOB_UPDATED_EVENT, job);

                if let Some(state) = app_handle.try_state::<AppState>() {
                    tray::update_tray_tooltip(&app_handle, state.scheduler.active_job_count());

                    if let Some(title) = done_title {
                        let notify_enabled = state
                            .config
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .notify_on_complete;
                        if notify_enabled {
                            let window_hidden_or_unfocused = app_handle
                                .get_webview_window("main")
                                .is_none_or(|w| {
                                    !w.is_visible().unwrap_or(true)
                                        || !w.is_focused().unwrap_or(false)
                                });
                            if window_hidden_or_unfocused {
                                let _ = app_handle
                                    .notification()
                                    .builder()
                                    .title("ดาวน์โหลดเสร็จแล้ว")
                                    .body(&title)
                                    .show();
                            }
                        }
                    }
                }
            });
            let resolver = commands::make_ytdlp_resolver(Arc::clone(&config), bin_dir.clone());
            let scheduler = QueueScheduler::new_with_resolver(max_concurrent, emit_fn, resolver);

            let http_client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()?;

            app.manage(AppState {
                config_path,
                config,
                bin_dir,
                manifest,
                scheduler,
                thumb_cache,
                http_client,
                updater_enabled,
                is_quitting: AtomicBool::new(false),
                notified_tray_hide: AtomicBool::new(false),
                active_fetch_cancel: Arc::new(Mutex::new(None)),
                fetch_seq: AtomicU64::new(0),
                tool_update_lock: tokio::sync::Mutex::new(()),
            });

            tray::setup_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                tray::handle_window_close_requested(window, api);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::scan_tools,
            commands::check_tool_updates,
            commands::install_or_update_tool,
            commands::rollback_tool,
            commands::fetch_media,
            commands::cancel_fetch,
            commands::test_cookies,
            commands::get_thumbnail,
            commands::enqueue_download,
            commands::list_jobs,
            commands::cancel_job,
            commands::remove_job,
            commands::clear_finished,
            commands::retry_with_ytdlp_update,
            commands::open_output_file,
            commands::reveal_in_explorer,
            commands::hide_to_tray,
            commands::quit_app,
            commands::check_app_update,
            commands::install_app_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
