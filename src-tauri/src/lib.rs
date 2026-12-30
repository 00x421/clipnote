// SPDX-License-Identifier: GPL-3.0-or-later
use log::{info, error, LevelFilter};
use std::sync::{Arc, Mutex};
use tauri::Emitter;

mod commands;
mod domain;
mod global_state;
mod infrastructure;
mod services;

use crate::infrastructure::repository::clipboard_repo::ClipboardRepo;
use crate::infrastructure::repository::settings_repo::SettingsRepo;
use crate::infrastructure::repository::tag_repo::TagRepo;

pub use commands::backup;
pub use services::paste_queue;

pub struct AppState {
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub read_db: Arc<Mutex<rusqlite::Connection>>,
    pub data_dir: Arc<Mutex<std::path::PathBuf>>,
    pub clipboard_repo: ClipboardRepo,
    pub settings_repo: SettingsRepo,
    pub tag_repo: TagRepo,
}

fn setup_logging() {
    env_logger::Builder::new()
        .filter_level(LevelFilter::Info)
        .parse_default_env()
        .format_timestamp_millis()
        .init();
    info!("ClipNote starting...");
}

fn get_data_dir() -> std::path::PathBuf {
    let default_dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote");

    // Check for custom path redirect
    let redirect_file = default_dir.join("datapath.txt");
    if let Ok(content) = std::fs::read_to_string(&redirect_file) {
        let custom_path = content.trim();
        if !custom_path.is_empty() {
            let custom_dir = std::path::PathBuf::from(custom_path);
            if custom_dir.exists() {
                info!("Using custom data directory: {:?}", custom_dir);
                return custom_dir;
            }
        }
    }

    default_dir
}

fn init_database() -> Result<(rusqlite::Connection, rusqlite::Connection, std::path::PathBuf), String> {
    let data_dir = get_data_dir();
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

    // A restore renames the live database away before installing the new one; if
    // the process died in that window, put the newest copy back before opening a
    // (silently empty) new database.
    crate::services::backup::recover_missing_database(&data_dir)
        .map_err(|e| format!("恢复中断的数据库失败: {}", e))?;

    let db_path = data_dir.join("clipnote.db");
    info!("Database path: {:?}", db_path);

    let conn = rusqlite::Connection::open(&db_path).map_err(|e| e.to_string())?;
    services::backup_center::before_migration(&data_dir, &conn)?;

    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;",
    )
    .map_err(|e| e.to_string())?;

    let read_conn = crate::infrastructure::repository::migrations::open_history_reader(&conn, &db_path)
        .map_err(|e| format!("初始化数据库或打开读取连接失败: {}", e))?;

    info!("Database initialized successfully (read-write + read-only connections)");
    Ok((conn, read_conn, data_dir))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    setup_logging();

    // The autostart entry passes `--minimized`; remember it so the frontend can
    // keep the window hidden at login instead of stealing focus.
    let started_minimized = std::env::args().any(|arg| arg == "--minimized");
    if started_minimized {
        info!("Started with --minimized: the window stays in the tray");
    }
    global_state::set_started_minimized(started_minimized);

    let (db_conn, read_conn, data_dir) = match init_database() {
        Ok((write, read, dir)) => (Arc::new(Mutex::new(write)), Arc::new(Mutex::new(read)), Arc::new(Mutex::new(dir))),
        Err(e) => {
            error!("Failed to initialize database: {}", e);
            panic!("Database initialization failed: {}", e);
        }
    };

    // Initialize global data dir for use by pipeline/transform
    {
        let dir = data_dir.lock().expect("data_dir lock");
        crate::global_state::set_current_data_dir(&dir);
    }

    let tag_repo = TagRepo::new(db_conn.clone(), read_conn.clone());
    let app_state = AppState {
        db: db_conn.clone(),
        read_db: read_conn.clone(),
        data_dir,
        clipboard_repo: ClipboardRepo::new(db_conn.clone(), read_conn.clone(), tag_repo.clone()),
        settings_repo: SettingsRepo::new(db_conn.clone(), read_conn.clone()),
        tag_repo,
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin({
            use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
            // NOTE: do NOT use `.with_shortcuts()` here — it registers eagerly and
            // panics when Ctrl+` is taken by another program. Registration happens
            // in `setup` below with graceful degradation.
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    // Snap toggle: always ctrl+backquote
                    if shortcut.matches(Modifiers::CONTROL, Code::Backquote) {
                        let _ = app.emit("snap-toggle", ());
                        return;
                    }
                    // Window toggle: user-configured hotkey
                    commands::hotkey::check_window_shortcut(shortcut, app);
                })
                .build()
        })
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(app_state)
        .manage(services::paste_queue::PasteQueue(Mutex::new(
            services::paste_queue::PasteQueueState::default(),
        )))
        .invoke_handler(tauri::generate_handler![
            // Clipboard commands
            commands::clipboard::get_history,
            commands::clipboard::history_counts,
            commands::clipboard::delete_clipboard,
            commands::clipboard::list_trash,
            commands::clipboard::restore_trash,
            commands::clipboard::purge_trash,
            commands::clipboard::toggle_pin,
            commands::clipboard::search_history,
            commands::clipboard::update_tags,
            commands::clipboard::get_clipboard_detail,
            commands::preview::image_preview,
            commands::preview::ensure_image_viewer,
            commands::preview::preview_files,
            commands::preview::drag_paths,
            commands::preview::pin_picture,
            commands::preview::original_image,
            commands::preview::save_original_image,
            commands::preview::set_webview_idle,
            commands::clipboard::increment_use_count,
            commands::clipboard::cleanup_expired,
            commands::clipboard::ocr_extract_text,
            // Snippet commands
            commands::snippets::get_snippet_groups,
            commands::snippets::create_snippet_group,
            commands::snippets::delete_snippet_group,
            commands::snippets::rename_snippet_group,
            commands::snippets::reorder_snippet_groups,
            commands::snippets::get_snippets,
            commands::snippets::create_snippet,
            commands::snippets::update_snippet,
            commands::snippets::delete_snippet,
            // File commands
            commands::files::get_file_groups,
            commands::files::create_file_group,
            commands::files::delete_file_group,
            commands::files::rename_file_group,
            commands::files::get_file_favorites,
            commands::files::add_file_favorite,
            commands::files::remove_file_favorite,
            commands::files::pick_file_favorite,
            commands::files::reorder_file_groups,
            commands::files::reorder_file_favorites,
            // Settings commands
            commands::settings::get_settings,
            commands::settings::set_setting,
            commands::settings::get_privacy_category_ids,
            // System commands
            commands::system::get_clipboard_content,
            commands::system::set_clipboard_content,
            commands::system::set_clipboard_image,
            commands::system::open_content,
            commands::system::open_file,
            commands::system::open_folder,
            commands::system::get_app_icon_path,
            commands::system::play_sound,
            commands::system::set_clipboard_html,
            commands::system::set_clipboard_files,
            commands::system::prepare_drag_file,
            commands::system::started_minimized,
            // URL preview
            commands::url_preview::fetch_link_title,
            // Paste commands
            commands::quick_panel::paste_content,
            commands::quick_panel::set_window_pinned,
            // Tag commands
            commands::tag::get_all_tags,
            commands::tag::create_tag,
            commands::tag::rename_tag_globally,
            commands::tag::delete_tag_globally,
            commands::tag::set_tag_color,
            commands::tag::get_tag_colors,
            commands::tag::get_entries_by_tag,
            commands::tag::reorder_tags,
            // Paste queue commands
            services::paste_queue::get_paste_queue,
            services::paste_queue::set_paste_queue,
            services::paste_queue::paste_next_step,
            // Snap mode commands
            commands::snap::snap_enter,
            commands::snap::snap_reveal,
            commands::snap::snap_collapse,
            commands::snap::snap_restore,
            commands::snap::get_screen_info,
            commands::snap::snap_watch_start,
            commands::snap::snap_watch_stop,
            // Hotkey commands
            commands::hotkey::register_hotkey,
            commands::hotkey::test_hotkey_available,
            // Data path commands
            commands::data_path::get_data_path,
            commands::data_path::open_data_folder,
            commands::data_path::pick_data_folder,
            commands::data_path::change_data_path,
            commands::storage::get_storage_stats,
            commands::storage::clear_history,
            commands::storage::clear_trash,
            commands::storage::cleanup_orphan_attachments,
            commands::storage::clear_all_snippets,
            commands::storage::clear_all_file_favorites,
            commands::storage::cleanup_unused_tags,
            commands::storage::cleanup_old_backups,
            commands::storage::cleanup_cache,
            commands::storage::compact_database,
            // Background image commands
            commands::background::pick_background_image,
            commands::background::remove_background_image,
            commands::background::get_background_image_path,
            // Backup commands
            commands::backup::pick_backup_path,
            commands::backup::create_backup,
            commands::backup::pick_restore_file,
            commands::backup::restore_backup,
            commands::backup::list_local_snapshots,
            commands::backup::restore_from_snapshot,
            // WebDAV cloud backup commands
            commands::backup::webdav_test_connection,
            commands::backup::backup_status,
            commands::backup::backup_configure,
            commands::backup::backup_now,
            commands::backup::backup_cloud_points,
            commands::backup::backup_restore_point,
            commands::backup::webdav_get_remote_info,
            // Cloud sync commands
            commands::cloud_sync::cloud_sync_get_status,
            commands::cloud_sync::cloud_sync_test_connection,
            commands::cloud_sync::cloud_sync_enable,
            commands::cloud_sync::cloud_sync_disable,
            commands::cloud_sync::cloud_sync_trigger_now,
            // Live sync commands
            commands::live_sync::live_sync_get_config,
            commands::live_sync::live_sync_get_status,
            commands::live_sync::live_sync_connect,
            commands::live_sync::live_sync_disconnect,
            commands::live_sync::live_sync_forget,
            commands::live_sync::live_sync_test_connection,
            // Installed apps (for source-app blacklist picker)
            commands::installed_apps::list_installed_apps,
            commands::installed_apps::get_app_icon_paths,
        ])
        .setup(|app| {
            info!("ClipNote setup...");

            #[cfg(target_os = "windows")]
            services::window_tracker::start_window_tracking();

            let app_handle = app.handle().clone();

            // Load privacy/monitoring globals BEFORE starting the clipboard
            // listener, otherwise clipboard events arriving in the race window
            // between start_listener and set_* would be processed with empty
            // categories/patterns and bypass sensitive detection.
            {
                use tauri::Manager;
                let state = app.state::<AppState>();
                if let Ok(settings) = state.settings_repo.get_settings() {
                    services::clipboard_listener::set_listener_paused(!settings.clipboard_monitoring);
                    // Always populate global_state (even with "[]") so detectors
                    // never read None during early clipboard events.
                    global_state::set_custom_sensitive_patterns(&settings.custom_sensitive_patterns);
                    global_state::set_privacy_categories(&settings.privacy_categories);
                    global_state::set_excluded_apps(&settings.excluded_apps);
                    // `autostart` used to be stored and never applied, so existing
                    // installs have no Run entry: reconcile once at startup.
                    services::autostart::reconcile(&app_handle, settings.autostart);
                    // The live sync owns the change queue and its own cursor, so
                    // only one of the two transports may run (see
                    // `cloud_sync::start_sync_loop`, which guards the other side).
                    if services::live_sync::enabled_flag(&state.settings_repo) {
                        services::live_sync::start(app_handle.clone());
                    } else if settings.cloud_sync_enabled && !settings.webdav_url.is_empty() {
                        services::cloud_sync::start_sync_loop(app_handle.clone());
                    }
                }
            }

            services::clipboard_listener::start_listener(app_handle.clone());

            services::tray::create_tray(app)?;

            // Register saved hotkey
            commands::hotkey::init_hotkey(app.handle());

            // Register the snap hotkey (Ctrl+`). Degrade to a warning when
            // another program already holds it — startup must not fail here.
            {
                use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
                let registered: Result<(), String> = "ctrl+backquote"
                    .parse::<Shortcut>()
                    .map_err(|e| format!("invalid shortcut string: {}", e))
                    .and_then(|s| {
                        app.handle()
                            .global_shortcut()
                            .register(s)
                            .map_err(|e| e.to_string())
                    });
                match registered {
                    Ok(_) => info!("Snap hotkey Ctrl+` registered"),
                    Err(e) => {
                        error!("Snap hotkey Ctrl+` unavailable: {}. Snap toggle stays off; free the key or change it in Settings.", e);
                        let _ = app.emit("snap-hotkey-conflict", ());
                    }
                }
            }

            // Run sensitive alignment in background
            services::sensitive_align::spawn_sensitive_alignment(app_handle.clone());

            // Retention + attachment sweep on a timer, so neither depends on the
            // frontend happening to call cleanup_expired on its first paint.
            services::retention::start_retention_loop(app_handle.clone());
            services::backup_center::start(app_handle.clone());
            // Drag-out copies of inline images live in the shared temp dir; the
            // previous run's 600 s expiry tasks died with it.
            commands::preview::sweep_drag_temp(std::time::Duration::ZERO);
            info!("ClipNote started successfully");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let label = window.label().to_string();
                if label == "main" {
                    match window.hide() {
                        Ok(()) => { let _ = window.emit("main-hidden", ()); }
                        Err(e) => log::warn!("Failed to hide window: {}", e),
                    }
                    api.prevent_close();
                }
            }
            if let tauri::WindowEvent::Moved(_) = event {
                if window.label() == "main" {
                    use tauri::Manager;
                    services::top_snap::on_window_moved(window.app_handle().clone());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
