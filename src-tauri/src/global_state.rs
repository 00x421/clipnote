use std::sync::atomic::AtomicUsize;

/// Last foreground window handle that is NOT our own app
pub static LAST_ACTIVE_HWND: AtomicUsize = AtomicUsize::new(0);
