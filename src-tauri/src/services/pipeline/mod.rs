pub mod discovery;
pub mod transform;
pub mod validation;
pub mod persistence;
pub mod distribution;
pub mod content_detect;
pub mod html;
pub mod image;

use log::{info, error};
use tauri::AppHandle;

/// Echo prevention: stores the content hash of the last content ClipNote wrote to clipboard.
/// The validation stage checks this to skip re-capturing our own writes.
static LAST_WRITTEN_HASH: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Record a hash that we wrote (call before writing to clipboard).
pub fn mark_written_hash(hash: i64) {
    LAST_WRITTEN_HASH.store(hash, std::sync::atomic::Ordering::SeqCst);
}

/// Check if the given hash matches our last write (echo prevention).
pub fn is_echo(hash: i64) -> bool {
    let last = LAST_WRITTEN_HASH.load(std::sync::atomic::Ordering::SeqCst);
    last != 0 && last == hash
}

/// Raw clipboard content discovered from the OS.
pub enum RawClipboardContent {
    Text(String),
    Image { rgba: Vec<u8>, width: usize, height: usize },
    Files(Vec<String>),
    #[allow(dead_code)]
    Empty,
}

/// Content after transformation (type detected, source identified, HTML cleaned).
pub struct TransformedContent {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub html_content: Option<String>,
    pub is_sensitive: bool,
    pub content_hash: i64,
    // For image entries, the saved file path
    #[allow(dead_code)]
    pub image_path: Option<String>,
}

/// Main pipeline entry point. Called by clipboard_listener when OS clipboard changes.
pub fn process_clipboard_change(app: &AppHandle) {
    // Stage 1: Discovery — extract raw content from clipboard
    let raw = match discovery::discover() {
        Some(r) => r,
        None => return,
    };

    // Stage 2: Transform — detect type, identify source, clean HTML
    let transformed = match transform::transform(raw) {
        Some(t) => t,
        None => return,
    };

    // Stage 3: Validation — deduplicate, echo prevention
    let validated = match validation::validate(&transformed) {
        Some(v) => v,
        None => {
            info!("Clipboard entry skipped (duplicate or echo)");
            return;
        }
    };

    // Stage 4: Persistence — save to database
    let persisted = match persistence::persist(app, &validated) {
        Some(p) => p,
        None => {
            error!("Failed to persist clipboard entry");
            return;
        }
    };

    // Stage 5: Distribution — notify frontend
    distribution::distribute(app, &persisted);
}
