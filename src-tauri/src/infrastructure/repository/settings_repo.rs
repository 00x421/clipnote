// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

fn default_background_opacity() -> i32 {
    100
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub hotkey: String,
    pub autostart: bool,
    pub retention_days: i32,
    pub max_history: i32,
    pub deduplicate: bool,
    pub style: String,
    pub surface_opacity: i32,
    pub privacy_categories: String,
    pub privacy_prefix_visible: i32,
    pub privacy_suffix_visible: i32,
    pub sequential_mode: bool,
    pub clipboard_monitoring: bool,
    pub snap_edge: String,
    #[serde(default)]
    pub custom_sensitive_patterns: String,
    #[serde(default)]
    pub background_image: String,
    #[serde(default = "default_background_opacity")]
    pub background_opacity: i32,
    #[serde(default)]
    pub webdav_url: String,
    #[serde(default)]
    pub webdav_username: String,
    #[serde(default)]
    pub webdav_password: String,
    #[serde(default)]
    pub cloud_sync_enabled: bool,
    #[serde(default = "default_sync_interval")]
    pub cloud_sync_interval: i32,
    #[serde(default = "default_sync_full_interval")]
    pub cloud_sync_full_interval: i32,
    #[serde(default = "default_true")]
    pub cloud_sync_images: bool,
    #[serde(default)]
    pub cloud_sync_device_name: String,
    #[serde(default = "default_sync_folder")]
    pub cloud_sync_folder: String,
    #[serde(default = "default_true")]
    pub enable_top_snap: bool,
    #[serde(default)]
    pub excluded_apps: String,
}

fn default_true() -> bool { true }
fn default_sync_interval() -> i32 { 120 }
fn default_sync_full_interval() -> i32 { 3600 }
fn default_sync_folder() -> String { "clipnote_sync".to_string() }

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            hotkey: "Alt+C".to_string(),
            autostart: true,
            retention_days: 0,
            max_history: 1000,
            deduplicate: true,
            style: "mica".to_string(),
            surface_opacity: 100,
            privacy_categories: "[]".to_string(),
            privacy_prefix_visible: 3,
            privacy_suffix_visible: 3,
            sequential_mode: false,
            clipboard_monitoring: true,
            snap_edge: "right".to_string(),
            custom_sensitive_patterns: "[]".to_string(),
            background_image: String::new(),
            background_opacity: 100,
            webdav_url: String::new(),
            webdav_username: String::new(),
            webdav_password: String::new(),
            cloud_sync_enabled: false,
            cloud_sync_interval: 120,
            cloud_sync_full_interval: 3600,
            cloud_sync_images: true,
            cloud_sync_device_name: String::new(),
            cloud_sync_folder: default_sync_folder(),
            enable_top_snap: true,
            excluded_apps: "[]".to_string(),
        }
    }
}

pub struct SettingsRepo {
    db: Arc<Mutex<Connection>>,
    read_db: Arc<Mutex<Connection>>,
}

impl SettingsRepo {
    pub fn new(db: Arc<Mutex<Connection>>, read_db: Arc<Mutex<Connection>>) -> Self {
        Self { db, read_db }
    }

    pub fn get_settings(&self) -> Result<Settings, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        let mut settings = Settings::default();
        let mut stmt = conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            let (key, value) = row;
            match key.as_str() {
                "theme" => settings.theme = value,
                "hotkey" => settings.hotkey = value,
                "autostart" => settings.autostart = value == "true",
                "retention_days" => settings.retention_days = value.parse().unwrap_or(0),
                "max_history" => settings.max_history = value.parse().unwrap_or(1000),
                "deduplicate" => settings.deduplicate = value == "true",
                "style" => settings.style = value,
                "surface_opacity" => settings.surface_opacity = value.parse().unwrap_or(50),
                "privacy_categories" => settings.privacy_categories = value,
                "privacy_prefix_visible" => settings.privacy_prefix_visible = value.parse().unwrap_or(3),
                "privacy_suffix_visible" => settings.privacy_suffix_visible = value.parse().unwrap_or(3),
                "sequential_mode" => settings.sequential_mode = value == "true",
                "clipboard_monitoring" => settings.clipboard_monitoring = value == "true",
                // The bottom edge was removed: it shares the taskbar, which makes
                // it hard to press against. Normalise on read so an install that
                // still stores "bottom" falls back instead of rendering a panel
                // at an edge no geometry branch handles any more.
                "snap_edge" => {
                    settings.snap_edge = if ["right", "top"].contains(&value.as_str()) {
                        value
                    } else {
                        "right".to_string()
                    }
                }
                "background_image" => settings.background_image = value,
                "background_opacity" => settings.background_opacity = value.parse().unwrap_or(100),
                "webdav_url" => settings.webdav_url = value,
                "webdav_username" => settings.webdav_username = value,
                "webdav_password" => settings.webdav_password = value,
                "cloud_sync_enabled" => settings.cloud_sync_enabled = value == "true",
                "cloud_sync_interval" => settings.cloud_sync_interval = value.parse().unwrap_or(120),
                "cloud_sync_full_interval" => settings.cloud_sync_full_interval = value.parse().unwrap_or(3600),
                "cloud_sync_images" => settings.cloud_sync_images = value != "false",
                "cloud_sync_device_name" => settings.cloud_sync_device_name = value,
                "cloud_sync_folder" => settings.cloud_sync_folder = value,
                "enable_top_snap" => settings.enable_top_snap = value == "true",
                "excluded_apps" => settings.excluded_apps = value,
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, String> {
        let result = self.read_db.lock().map_err(|e| e.to_string())?.query_row(
            "SELECT value FROM settings WHERE key = ?",
            [key],
            |row| row.get(0),
        );
        match result {
            Ok(value) => Ok(Some(value)),
            Err(_) => Ok(None),
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        validate_setting(key, value)?;
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Write an internal bookkeeping key (process state such as
    /// `db.sensitive_alignment_done`). These keys are deliberately NOT in
    /// `VALID_KEYS`, so they cannot be written from the frontend through the
    /// `set_setting` command; only backend code may persist them here.
    pub fn set_internal(&self, key: &str, value: &str) -> Result<(), String> {
        self.set_internal_batch(&[(key, value)])
    }

    pub fn set_internal_batch(&self, entries: &[(&str, &str)]) -> Result<(), String> {
        let mut conn = self.db.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for &(key, value) in entries {
            if !key.starts_with("db.") {
                return Err(format!("internal setting keys must start with 'db.': {}", key));
            }
            tx.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            ).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }
}

const VALID_KEYS: &[&str] = &[
    "theme",
    "hotkey",
    "autostart",
    "retention_days",
    "max_history",
    "deduplicate",
    "style",
    "surface_opacity",
    "privacy_prefix_visible",
    "privacy_suffix_visible",
    "privacy_categories",
    "sequential_mode",
    "clipboard_monitoring",
    "snap_edge",
    "custom_sensitive_patterns",
    "background_image",
    "background_opacity",
    "webdav_url",
    "webdav_username",
    "webdav_password",
    "cloud_sync_enabled",
    "cloud_sync_interval",
    "cloud_sync_full_interval",
    "cloud_sync_images",
    "cloud_sync_device_name",
    "cloud_sync_folder",
    "enable_top_snap",
    "excluded_apps",
];

fn validate_setting(key: &str, value: &str) -> Result<(), String> {
    if !VALID_KEYS.contains(&key) {
        return Err(format!("Unknown setting key: {}", key));
    }
    match key {
        "theme" if !["system", "light", "dark"].contains(&value) => {
            return Err("theme must be system, light, or dark".into());
        }
        "style" if !["mica", "acrylic"].contains(&value) => {
            return Err("style must be mica or acrylic".into());
        }
        "retention_days" => {
            let v: i32 = value.parse().map_err(|_| "retention_days must be a number")?;
            // 0 = 永久保留（cleanup_expired 跳过清理；UI 提供 "永久" 按钮）
            if v < 0 || v > 365 {
                return Err("retention_days must be between 0 and 365 (0 = 永久保留)".into());
            }
        }
        "max_history" => {
            let v: i32 = value.parse().map_err(|_| "max_history must be a number")?;
            if v < 100 || v > 10000 {
                return Err("max_history must be between 100 and 10000".into());
            }
        }
        "surface_opacity" => {
            let v: i32 = value.parse().map_err(|_| "surface_opacity must be a number")?;
            if v < 20 || v > 200 {
                return Err("surface_opacity must be between 20 and 200".into());
            }
        }
        "privacy_prefix_visible" | "privacy_suffix_visible" => {
            let v: i32 = value
                .parse()
                .map_err(|_| format!("{} must be a number", key))?;
            if v < 1 || v > 20 {
                return Err(format!("{} must be between 1 and 20", key));
            }
        }
        "autostart" | "deduplicate" | "sequential_mode" | "clipboard_monitoring"
        | "cloud_sync_enabled" | "cloud_sync_images" | "enable_top_snap" => {
            if value != "true" && value != "false" {
                return Err(format!("{} must be true or false", key));
            }
        }
        "privacy_categories" => {
            let cats: Vec<String> = serde_json::from_str(value)
                .map_err(|_| "privacy_categories must be a JSON array of strings")?;
            if cats.len() > 20 {
                return Err("privacy_categories 不能超过 20 个".into());
            }
            for c in &cats {
                if !crate::services::sensitive_detector::is_valid_category(c) {
                    return Err(format!("未知类别 ID: {}", c));
                }
            }
        }
        "snap_edge" if !["right", "top"].contains(&value) => {
            return Err("snap_edge must be right or top".into());
        }
        "background_opacity" => {
            let v: i32 = value.parse().map_err(|_| "background_opacity must be a number")?;
            if v < 0 || v > 100 {
                return Err("background_opacity must be between 0 and 100".into());
            }
        }
        "custom_sensitive_patterns" => {
            let patterns: Vec<String> = serde_json::from_str(value)
                .map_err(|_| "custom_sensitive_patterns must be a JSON array of strings")?;
            if patterns.len() > 20 {
                return Err("最多支持 20 条自定义规则".into());
            }
            for p in &patterns {
                if p.len() > 200 {
                    return Err("每条规则不能超过 200 字符".into());
                }
                regex::Regex::new(p)
                    .map_err(|e| format!("无效正则 '{}': {}", p, e))?;
            }
        }
        "webdav_url" => {
            if !value.is_empty() && !value.starts_with("http://") && !value.starts_with("https://") {
                return Err("webdav_url 必须以 http:// 或 https:// 开头".into());
            }
        }
        "webdav_username" | "webdav_password" => {
            if value.len() > 200 {
                return Err(format!("{} 不能超过 200 字符", key));
            }
        }
        "cloud_sync_interval" => {
            let v: i32 = value.parse().map_err(|_| "cloud_sync_interval must be a number")?;
            if v < 30 || v > 3600 {
                return Err("cloud_sync_interval must be between 30 and 3600".into());
            }
        }
        "cloud_sync_full_interval" => {
            let v: i32 = value.parse().map_err(|_| "cloud_sync_full_interval must be a number")?;
            if v < 600 || v > 86400 {
                return Err("cloud_sync_full_interval must be between 600 and 86400".into());
            }
        }
        "cloud_sync_device_name" => {
            if value.len() > 50 {
                return Err("设备名称不能超过 50 字符".into());
            }
        }
        "cloud_sync_folder" => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err("同步目录名不能为空".into());
            }
            if trimmed.contains('/') || trimmed.contains('\\') {
                return Err("同步目录名不能包含 / 或 \\".into());
            }
        }
        "excluded_apps" => {
            let apps: Vec<String> = serde_json::from_str(value)
                .map_err(|_| "excluded_apps must be a JSON array of strings")?;
            if apps.len() > 200 {
                return Err("excluded_apps 不能超过 200 个".into());
            }
            for a in &apps {
                if a.len() > 200 {
                    return Err("每个应用名不能超过 200 字符".into());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_theme_valid() {
        assert!(validate_setting("theme", "system").is_ok());
        assert!(validate_setting("theme", "light").is_ok());
        assert!(validate_setting("theme", "dark").is_ok());
    }

    #[test]
    fn validate_theme_invalid() {
        assert!(validate_setting("theme", "neon").is_err());
    }

    #[test]
    fn validate_style_valid() {
        assert!(validate_setting("style", "mica").is_ok());
        assert!(validate_setting("style", "acrylic").is_ok());
    }

    #[test]
    fn validate_retention_days_bounds() {
        // 0 = 永久保留（与 cleanup_expired 的 <=0 守卫 + UI "永久" 按钮一致）
        assert!(validate_setting("retention_days", "0").is_ok());
        assert!(validate_setting("retention_days", "-1").is_err());
        assert!(validate_setting("retention_days", "1").is_ok());
        assert!(validate_setting("retention_days", "365").is_ok());
        assert!(validate_setting("retention_days", "366").is_err());
    }

    #[test]
    fn validate_max_history_bounds() {
        assert!(validate_setting("max_history", "99").is_err());
        assert!(validate_setting("max_history", "100").is_ok());
        assert!(validate_setting("max_history", "10000").is_ok());
        assert!(validate_setting("max_history", "10001").is_err());
    }

    #[test]
    fn validate_boolean_settings() {
        for key in &["autostart", "deduplicate", "clipboard_monitoring"] {
            assert!(validate_setting(key, "true").is_ok());
            assert!(validate_setting(key, "false").is_ok());
            assert!(validate_setting(key, "yes").is_err());
        }
    }

    #[test]
    fn removed_privacy_keys_no_longer_valid() {
        // The legacy keys privacy_protection and privacy_mask_email_domain
        // should be rejected now that the chip-based category model replaced
        // them — if a remote or stale client tries to write them, we want
        // validate_setting to refuse.
        assert!(validate_setting("privacy_protection", "true").is_err());
        assert!(validate_setting("privacy_mask_email_domain", "true").is_err());
    }

    #[test]
    fn validate_snap_edge() {
        assert!(validate_setting("snap_edge", "right").is_ok());
        // The bottom edge was removed — it shares the taskbar.
        assert!(validate_setting("snap_edge", "bottom").is_err());
        assert!(validate_setting("snap_edge", "top").is_ok());
        assert!(validate_setting("snap_edge", "left").is_err());
    }

    #[test]
    fn validate_unknown_key() {
        assert!(validate_setting("nonexistent", "value").is_err());
    }

    #[test]
    fn validate_surface_opacity_bounds() {
        assert!(validate_setting("surface_opacity", "19").is_err());
        assert!(validate_setting("surface_opacity", "20").is_ok());
        assert!(validate_setting("surface_opacity", "200").is_ok());
        assert!(validate_setting("surface_opacity", "201").is_err());
    }

    #[test]
    fn validate_privacy_visible_bounds() {
        assert!(validate_setting("privacy_prefix_visible", "0").is_err());
        assert!(validate_setting("privacy_prefix_visible", "1").is_ok());
        assert!(validate_setting("privacy_prefix_visible", "20").is_ok());
        assert!(validate_setting("privacy_prefix_visible", "21").is_err());
    }

    // ── DB round-trip tests ──

    fn setup() -> SettingsRepo {
        let conn = Connection::open_in_memory().unwrap();
        super::super::migrations::run_migrations(&conn).unwrap();
        super::super::migrations::seed_default_settings(&conn).unwrap();
        let db = Arc::new(Mutex::new(conn));

        SettingsRepo::new(db.clone(), db)
    }

    #[test]
    fn get_settings_returns_seeded_defaults() {
        let repo = setup();
        let settings = repo.get_settings().unwrap();
        assert_eq!(settings.theme, "system");
        assert_eq!(settings.hotkey, "Alt+C");
        assert!(settings.autostart);
        assert_eq!(settings.retention_days, 0);
        assert_eq!(settings.max_history, 1000);
    }

    #[test]
    fn set_and_get_setting() {
        let repo = setup();
        repo.set_setting("theme", "dark").unwrap();
        let val = repo.get("theme").unwrap();
        assert_eq!(val, Some("dark".to_string()));
    }

    #[test]
    fn set_setting_updates_get_settings() {
        let repo = setup();
        repo.set_setting("retention_days", "7").unwrap();
        repo.set_setting("theme", "light").unwrap();
        let settings = repo.get_settings().unwrap();
        assert_eq!(settings.retention_days, 7);
        assert_eq!(settings.theme, "light");
    }

    #[test]
    fn get_nonexistent_returns_none() {
        let repo = setup();
        assert_eq!(repo.get("nonexistent_key").unwrap(), None);
    }

    #[test]
    fn set_internal_only_accepts_db_prefixed_keys() {
        let repo = setup();
        assert!(repo
            .set_internal("db.sensitive_alignment_done", "true")
            .is_ok());
        assert_eq!(
            repo.get("db.sensitive_alignment_done").unwrap(),
            Some("true".to_string())
        );
        // Non-internal keys must go through the whitelisted set_setting.
        assert!(repo.set_internal_batch(&[("db.test_url", "new"), ("theme", "dark")]).is_err());
        assert_eq!(repo.get("db.test_url").unwrap(), None);
        assert!(repo.set_internal("theme", "dark").is_err());
        // And the user-facing whitelist keeps rejecting internal keys, so the
        // frontend `set_setting` command cannot touch them.
        assert!(validate_setting("db.sensitive_alignment_done", "true").is_err());
    }

    #[test]
    fn get_settings_falls_back_to_zero_on_corrupt_retention_days() {
        let repo = setup();
        // Inject a non-numeric value directly bypassing validate_setting
        repo.db.lock().unwrap().execute(
            "UPDATE settings SET value = 'not_a_number' WHERE key = 'retention_days'",
            [],
        ).unwrap();
        let settings = repo.get_settings().unwrap();
        // Corrupt value must fall back to 0 (safe default = 永久保留),
        // NOT to 3 (which would trigger cleanup_expired data loss).
        assert_eq!(settings.retention_days, 0);
    }
}
