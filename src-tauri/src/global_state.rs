use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;

/// Last foreground window handle that is NOT our own app
pub static LAST_ACTIVE_HWND: AtomicUsize = AtomicUsize::new(0);

/// Saved window geometry before entering snap mode: (x, y, width, height) in logical pixels
pub static PRE_SNAP_GEOMETRY: Mutex<Option<(f64, f64, f64, f64)>> = Mutex::new(None);

/// Current data directory, initialized at startup and updated on migration.
pub static DATA_DIR: Mutex<Option<String>> = Mutex::new(None);

/// Returns the current data directory path, falling back to the default.
pub fn get_current_data_dir() -> std::path::PathBuf {
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(ref dir) = *guard {
            return std::path::PathBuf::from(dir);
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote")
}

/// Updates the global data directory (called during migration).
pub fn set_current_data_dir(path: &std::path::Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_string_lossy().to_string());
    }
}

/// Cached custom sensitive detection patterns (JSON string).
pub static CUSTOM_SENSITIVE_PATTERNS: Mutex<Option<String>> = Mutex::new(None);

/// Returns cached custom sensitive patterns as a Vec<String>.
pub fn get_custom_sensitive_patterns() -> Vec<String> {
    if let Ok(guard) = CUSTOM_SENSITIVE_PATTERNS.lock() {
        if let Some(ref json) = *guard {
            if let Ok(patterns) = serde_json::from_str::<Vec<String>>(json) {
                return patterns;
            }
        }
    }
    Vec::new()
}

/// Updates the cached custom sensitive patterns.
pub fn set_custom_sensitive_patterns(json: &str) {
    if let Ok(mut guard) = CUSTOM_SENSITIVE_PATTERNS.lock() {
        *guard = Some(json.to_string());
    }
}

/// Cached enabled privacy categories (JSON array of category IDs).
pub static PRIVACY_CATEGORIES: Mutex<Option<String>> = Mutex::new(None);

/// Returns cached privacy categories as a Vec<String>.
pub fn get_privacy_categories() -> Vec<String> {
    if let Ok(guard) = PRIVACY_CATEGORIES.lock() {
        if let Some(ref json) = *guard {
            if let Ok(cats) = serde_json::from_str::<Vec<String>>(json) {
                return cats;
            }
        }
    }
    Vec::new()
}

/// Updates the cached privacy categories.
pub fn set_privacy_categories(json: &str) {
    if let Ok(mut guard) = PRIVACY_CATEGORIES.lock() {
        *guard = Some(json.to_string());
    }
}
