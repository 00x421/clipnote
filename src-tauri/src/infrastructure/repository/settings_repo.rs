use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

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
    pub privacy_protection: bool,
    pub privacy_prefix_visible: i32,
    pub privacy_suffix_visible: i32,
    pub privacy_mask_email_domain: bool,
    pub sequential_mode: bool,
    pub clipboard_monitoring: bool,
    pub snap_edge: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            hotkey: "Alt+C".to_string(),
            autostart: true,
            retention_days: 3,
            max_history: 1000,
            deduplicate: true,
            style: "mica".to_string(),
            surface_opacity: 100,
            privacy_protection: false,
            privacy_prefix_visible: 3,
            privacy_suffix_visible: 3,
            privacy_mask_email_domain: false,
            sequential_mode: false,
            clipboard_monitoring: true,
            snap_edge: "right".to_string(),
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
                "retention_days" => settings.retention_days = value.parse().unwrap_or(3),
                "max_history" => settings.max_history = value.parse().unwrap_or(1000),
                "deduplicate" => settings.deduplicate = value == "true",
                "style" => settings.style = value,
                "surface_opacity" => settings.surface_opacity = value.parse().unwrap_or(50),
                "privacy_protection" => settings.privacy_protection = value == "true",
                "privacy_prefix_visible" => settings.privacy_prefix_visible = value.parse().unwrap_or(3),
                "privacy_suffix_visible" => settings.privacy_suffix_visible = value.parse().unwrap_or(3),
                "privacy_mask_email_domain" => settings.privacy_mask_email_domain = value == "true",
                "sequential_mode" => settings.sequential_mode = value == "true",
                "clipboard_monitoring" => settings.clipboard_monitoring = value == "true",
                "snap_edge" => settings.snap_edge = value,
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
    "privacy_protection",
    "privacy_prefix_visible",
    "privacy_suffix_visible",
    "privacy_mask_email_domain",
    "sequential_mode",
    "clipboard_monitoring",
    "snap_edge",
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
            if v < 1 || v > 365 {
                return Err("retention_days must be between 1 and 365".into());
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
        "autostart" | "deduplicate" | "privacy_protection" | "privacy_mask_email_domain"
        | "sequential_mode" | "clipboard_monitoring" => {
            if value != "true" && value != "false" {
                return Err(format!("{} must be true or false", key));
            }
        }
        "snap_edge" if !["right", "bottom", "top"].contains(&value) => {
            return Err("snap_edge must be right, bottom, or top".into());
        }
        _ => {}
    }
    Ok(())
}
