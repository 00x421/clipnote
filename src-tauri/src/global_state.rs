use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;

/// Last foreground window handle that is NOT our own app
pub static LAST_ACTIVE_HWND: AtomicUsize = AtomicUsize::new(0);

/// Saved window geometry before entering snap mode: (x, y, width, height) in logical pixels
pub static PRE_SNAP_GEOMETRY: Mutex<Option<(f64, f64, f64, f64)>> = Mutex::new(None);
