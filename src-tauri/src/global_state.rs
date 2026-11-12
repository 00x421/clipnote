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

/// Cached excluded source apps (JSON array of exe-name strings) for the
/// clipboard-monitoring blacklist. The validation stage reads this hot path
/// on every clipboard change, so we cache it in memory rather than querying
/// the DB each time.
pub static EXCLUDED_APPS: Mutex<Option<String>> = Mutex::new(None);

/// Returns cached excluded apps as a Vec<String> (lower-cased for case-insensitive
/// comparison against source_app).
pub fn get_excluded_apps() -> Vec<String> {
    if let Ok(guard) = EXCLUDED_APPS.lock() {
        if let Some(ref json) = *guard {
            if let Ok(apps) = serde_json::from_str::<Vec<String>>(json) {
                return apps.into_iter().map(|s| s.to_ascii_lowercase()).collect();
            }
        }
    }
    Vec::new()
}

/// Updates the cached excluded apps.
pub fn set_excluded_apps(json: &str) {
    if let Ok(mut guard) = EXCLUDED_APPS.lock() {
        *guard = Some(json.to_string());
    }
}

/// True while a restore is swapping `clipnote.db` and the two connections hold
/// in-memory placeholders.
///
/// Background maintenance must stand down meanwhile: the placeholder has no
/// rows, so a sweep would classify every attachment as an orphan and a snapshot
/// would capture an empty database that a later restore could install.
pub static RESTORE_IN_PROGRESS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn is_restore_in_progress() -> bool {
    RESTORE_IN_PROGRESS.load(std::sync::atomic::Ordering::SeqCst)
}

/// RAII flag: set on construction, cleared on drop, so every early return in a
/// restore path (including `?`) restores the normal state.
pub struct RestoreGuard;

impl RestoreGuard {
    pub fn new() -> Self {
        RESTORE_IN_PROGRESS.store(true, std::sync::atomic::Ordering::SeqCst);
        RestoreGuard
    }
}

impl Drop for RestoreGuard {
    fn drop(&mut self) {
        RESTORE_IN_PROGRESS.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// True when this process was launched with `--minimized` (the autostart entry
/// passes it). The frontend then leaves the window hidden in the tray instead of
/// popping up over whatever the user is doing at login.
static STARTED_MINIMIZED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn is_started_minimized() -> bool {
    STARTED_MINIMIZED.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn set_started_minimized(value: bool) {
    STARTED_MINIMIZED.store(value, std::sync::atomic::Ordering::SeqCst);
}

/// True while the main window is a snap panel (`snap` or `pill` mode).
///
/// `top_snap` reads this to stand down. The dock feature slides the SAME
/// window, and the panel's own `set_size`/`set_position` emit `Moved` events
/// whose debounced `try_dock` would otherwise read a panel parked at the top
/// edge as a drag-to-dock (the top panel's `rect.top` is always above the dock
/// threshold), slide it off screen and then fight the panel over the window.
/// `snap_collapse` keeps this set: `pill` is still snap mode.
static SNAP_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn is_snap_active() -> bool {
    SNAP_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn set_snap_active(value: bool) {
    SNAP_ACTIVE.store(value, std::sync::atomic::Ordering::SeqCst);
}
