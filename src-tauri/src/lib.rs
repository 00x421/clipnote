use log::{info, error, LevelFilter};
use std::sync::{Arc, Mutex};

mod commands;
mod services;
mod global_state;
mod repository;

use crate::repository::clipboard_repo::ClipboardRepo;
use crate::repository::settings_repo::SettingsRepo;

pub use commands::*;
pub use services::*;

pub struct AppState {
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub clipboard_repo: ClipboardRepo,
    pub settings_repo: SettingsRepo,
}

fn setup_logging() {
    env_logger::Builder::new()
        .filter_level(LevelFilter::Info)
        .format_timestamp_millis()
        .init();
    info!("ClipNote starting...");
}

fn get_data_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote")
}

fn init_database() -> Result<rusqlite::Connection, String> {
    let data_dir = get_data_dir();
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

    let db_path = data_dir.join("clipnote.db");
    info!("Database path: {:?}", db_path);

    let conn = rusqlite::Connection::open(&db_path).map_err(|e| e.to_string())?;

    // 性能优化
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;"
    ).map_err(|e| e.to_string())?;

    // 创建表
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS clipboard_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            content_type TEXT NOT NULL DEFAULT 'text',
            source_app TEXT DEFAULT '',
            timestamp INTEGER NOT NULL,
            preview TEXT NOT NULL,
            content_hash INTEGER NOT NULL DEFAULT 0,
            tags TEXT NOT NULL DEFAULT '[]',
            is_pinned INTEGER NOT NULL DEFAULT 0,
            use_count INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS snippet_groups (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS snippets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            group_id INTEGER REFERENCES snippet_groups(id) ON DELETE CASCADE,
            content TEXT NOT NULL,
            title TEXT DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS file_groups (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS file_favorites (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            group_id INTEGER REFERENCES file_groups(id) ON DELETE CASCADE,
            path TEXT NOT NULL,
            name TEXT NOT NULL,
            is_folder INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_clipboard_timestamp ON clipboard_history(timestamp DESC);
        CREATE INDEX IF NOT EXISTS idx_clipboard_hash ON clipboard_history(content_hash);
        CREATE INDEX IF NOT EXISTS idx_clipboard_type ON clipboard_history(content_type);
        CREATE INDEX IF NOT EXISTS idx_clipboard_app ON clipboard_history(source_app);
        CREATE INDEX IF NOT EXISTS idx_snippets_group ON snippets(group_id);
        CREATE INDEX IF NOT EXISTS idx_files_group ON file_favorites(group_id);

        CREATE VIRTUAL TABLE IF NOT EXISTS clip_fts USING fts5(
            content, preview, tags,
            content='clipboard_history',
            content_rowid='id',
            tokenize='trigram'
        );

        CREATE TRIGGER IF NOT EXISTS clip_fts_insert AFTER INSERT ON clipboard_history BEGIN
            INSERT INTO clip_fts(rowid, content, preview, tags) VALUES (new.id, new.content, new.preview, new.tags);
        END;

        CREATE TRIGGER IF NOT EXISTS clip_fts_delete AFTER DELETE ON clipboard_history BEGIN
            INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags) VALUES('delete', old.id, old.content, old.preview, old.tags);
        END;

        CREATE TRIGGER IF NOT EXISTS clip_fts_update AFTER UPDATE ON clipboard_history BEGIN
            INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags) VALUES('delete', old.id, old.content, old.preview, old.tags);
            INSERT INTO clip_fts(rowid, content, preview, tags) VALUES (new.id, new.content, new.preview, new.tags);
        END;"
    ).map_err(|e| e.to_string())?;

    let _ = conn.execute("ALTER TABLE clipboard_history ADD COLUMN rich_content TEXT DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE clipboard_history ADD COLUMN is_sensitive INTEGER NOT NULL DEFAULT 0", []);

    conn.execute("INSERT INTO clip_fts(clip_fts) VALUES('rebuild')", []).map_err(|e| e.to_string())?;

    // 初始化默认设置
    let default_settings = vec![
        ("theme", "system"),
        ("hotkey", "Alt+C"),
        ("autostart", "true"),
        ("retention_days", "3"),
        ("max_history", "1000"),
        ("deduplicate", "true"),
    ];

    for (key, value) in default_settings {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            [key, value],
        ).map_err(|e| e.to_string())?;
    }

    info!("Database initialized successfully");
    Ok(conn)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    setup_logging();

    // 初始化数据库
    let db_conn = match init_database() {
        Ok(conn) => Arc::new(Mutex::new(conn)),
        Err(e) => {
            error!("Failed to initialize database: {}", e);
            panic!("Database initialization failed: {}", e);
        }
    };

    let app_state = AppState {
        db: db_conn.clone(),
        clipboard_repo: ClipboardRepo::new(db_conn.clone()),
        settings_repo: SettingsRepo::new(db_conn.clone()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_shell::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            // 剪贴板命令
            commands::clipboard::get_history,
            commands::clipboard::add_clipboard,
            commands::clipboard::delete_clipboard,
            commands::clipboard::clear_history,
            commands::clipboard::toggle_pin,
            commands::clipboard::search_history,
            commands::clipboard::update_tags,
            commands::clipboard::get_clipboard_detail,
            commands::clipboard::cleanup_expired,
            // 快捷短语命令
            commands::snippets::get_snippet_groups,
            commands::snippets::create_snippet_group,
            commands::snippets::delete_snippet_group,
            commands::snippets::rename_snippet_group,
            commands::snippets::get_snippets,
            commands::snippets::create_snippet,
            commands::snippets::update_snippet,
            commands::snippets::delete_snippet,
            // 文件收藏命令
            commands::files::get_file_groups,
            commands::files::create_file_group,
            commands::files::delete_file_group,
            commands::files::rename_file_group,
            commands::files::get_file_favorites,
            commands::files::add_file_favorite,
            commands::files::remove_file_favorite,
            // 设置命令
            commands::settings::get_settings,
            commands::settings::set_setting,
            // 系统命令
            commands::system::get_clipboard_content,
            commands::system::set_clipboard_content,
            commands::system::set_clipboard_image,
            commands::system::open_content,
            commands::system::open_file,
            commands::system::open_folder,
            commands::system::get_app_icon_path,
            commands::system::play_sound,
            commands::system::set_clipboard_html,
            // URL 预览命令
            commands::url_preview::fetch_url_metadata,
            // 粘贴命令
            commands::quick_panel::paste_content,
            commands::quick_panel::set_window_pinned,
        ])
        .setup(|app| {
            info!("ClipNote setup...");

            // 启动窗口追踪钩子
            #[cfg(target_os = "windows")]
            services::window_tracker::start_window_tracking();

            // 启动剪贴板监听
            let app_handle = app.handle().clone();
            services::clipboard_listener::start_listener(app_handle);

            // 创建系统托盘
            services::tray::create_tray(app)?;

            info!("ClipNote started successfully");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // 点击关闭按钮时隐藏窗口而不是退出
                window.hide().unwrap();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}