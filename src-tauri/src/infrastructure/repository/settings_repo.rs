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
        }
    }
}

pub struct SettingsRepo {
    db: Arc<Mutex<Connection>>,
}

impl SettingsRepo {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn get_settings(&self) -> Result<Settings, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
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
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let result = conn.query_row(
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
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}
