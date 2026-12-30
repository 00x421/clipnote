// SPDX-License-Identifier: GPL-3.0-or-later
use log::{error, info, warn};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::AppHandle;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, RegisterClassW,
    GetWindowLongPtrW, SetWindowLongPtrW, GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CLIPBOARDUPDATE, WM_QUIT, WNDCLASSW,
};
#[cfg(target_os = "windows")]
use windows::core::PCWSTR;

/// Re-export icons dir path for use by commands/system.rs.
pub fn get_icons_dir() -> std::path::PathBuf {
    crate::services::pipeline::transform::get_icons_dir()
}

/// Re-export hash functions used by clipboard_repo.
#[allow(dead_code)]
pub fn calc_visual_hash_from_bytes(bytes: &[u8]) -> u64 {
    crate::services::pipeline::transform::calc_visual_hash_from_bytes(bytes)
}

pub fn calc_visual_hash_from_path(path: &str) -> u64 {
    crate::services::pipeline::transform::calc_visual_hash_from_path(path)
}

static LISTENER_RUNNING: AtomicBool = AtomicBool::new(false);
static LISTENER_PAUSED: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "windows")]
static LISTENER_HWND: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Bounded channel feeding the single clipboard-processing worker.
///
/// Why a dedicated worker thread (instead of spawning a thread per event, or
/// using `tauri::async_runtime::spawn_blocking`):
///   - The Win32 clipboard API (`OpenClipboard`, used by `discovery` and
///     `html` stages) is not re-entrant — two concurrent workers would race
///     on clipboard open/close. A single worker guarantees FIFO serialization.
///   - `spawn_blocking` uses the Tokio blocking pool (up to 512 threads),
///     which provides no ordering or serialization guarantee.
///   - A bounded `sync_channel` provides backpressure: if the user pastes
///     faster than the pipeline can process, the queue fills (capacity 16)
///     and further events are dropped with a warning instead of piling up
///     unbounded memory.
///
/// Stored in a `Mutex<Option<...>>` (not `OnceLock`) so the listener can be
/// stopped and restarted: `stop_listener` swaps in `None`, dropping the sender
/// so the worker's `recv()` returns `Disconnected` and the thread exits.
static CLIPBOARD_QUEUE: Mutex<Option<SyncSender<AppHandle>>> = Mutex::new(None);

/// Queue capacity. Small on purpose — clipboard bursts beyond this are
/// almost always duplicates (the pipeline dedups anyway), so dropping is safe.
const QUEUE_CAPACITY: usize = 16;

fn send_to_worker(app: AppHandle) {
    if let Ok(guard) = CLIPBOARD_QUEUE.lock() {
        if let Some(tx) = guard.as_ref() {
            // try_send is non-blocking: the WndProc runs on the Win32 message
            // pump and must never block. A full queue means the worker is still
            // draining a burst — drop this event rather than stalling the pump.
            if let Err(mpsc::TrySendError::Full(_)) = tx.try_send(app) {
                warn!("Clipboard queue full — event dropped (worker backlog)");
            }
        }
    }
}

pub fn set_listener_paused(paused: bool) {
    LISTENER_PAUSED.store(paused, Ordering::SeqCst);
}

#[allow(dead_code)]
pub fn is_listener_paused() -> bool {
    LISTENER_PAUSED.load(Ordering::SeqCst)
}

pub fn start_listener(app: AppHandle) {
    if LISTENER_RUNNING.swap(true, Ordering::SeqCst) {
        info!("Clipboard listener already running");
        return;
    }

    info!("Starting clipboard listener...");

    let app_clone = app.clone();
    thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            start_win32_listener(app_clone);
        }

        #[cfg(not(target_os = "windows"))]
        {
            start_polling_listener(app_clone);
        }
    });
}

// ─── Windows Event-Driven Listener ─────────────────────────────────

#[cfg(target_os = "windows")]
fn start_win32_listener(app: AppHandle) {
    // Spawn a single dedicated worker BEFORE registering the format listener,
    // so the first clipboard event always has a consumer waiting.
    //
    // The worker drains the queue serially: each item runs the full pipeline
    // (discovery → transform → validation → persistence → distribution) on
    // THIS thread, off the Win32 message pump. Serialization is required
    // because `OpenClipboard` (used in discovery/html stages) is not
    // re-entrant — see CLIPBOARD_QUEUE docs above.
    let (tx, rx) = mpsc::sync_channel::<AppHandle>(QUEUE_CAPACITY);
    // Replace any previous sender (e.g. listener restarted after stop).
    // Dropping the old sender signals its worker to exit via Disconnected.
    if let Ok(mut guard) = CLIPBOARD_QUEUE.lock() {
        *guard = Some(tx);
    }

    thread::spawn(move || {
        info!("Clipboard pipeline worker started");
        loop {
            // recv_timeout lets the worker wake periodically to re-check its
            // own liveness; a plain recv() would block indefinitely if the
            // sender is held by a still-alive message thread during shutdown.
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(handle) => {
                    // catch_unwind so a panic in one pipeline run can't kill
                    // the worker. This relies on the release profile keeping
                    // unwinding (no `panic = "abort"` in Cargo.toml).
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        crate::services::pipeline::process_clipboard_change(&handle);
                    }));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !LISTENER_RUNNING.load(Ordering::SeqCst) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    // Sender dropped (stop_listener) — drain remaining items
                    // then exit.
                    while let Ok(handle) = rx.try_recv() {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            crate::services::pipeline::process_clipboard_change(&handle);
                        }));
                    }
                    break;
                }
            }
        }
        info!("Clipboard pipeline worker stopped");
    });

    let instance = unsafe {
        windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap()
    };
    let class_name: Vec<u16> = "ClipNoteClipboardListener\0"
        .encode_utf16()
        .collect();

    let wnd_class = WNDCLASSW {
        lpfnWndProc: Some(clipboard_wnd_proc),
        hInstance: HINSTANCE(instance.0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };

    unsafe { RegisterClassW(&wnd_class) };

    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(std::ptr::null()),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(HINSTANCE(instance.0)),
            None,
        )
    } {
        Ok(h) => h,
        Err(e) => {
            error!("Failed to create clipboard listener window: {:?}", e);
            LISTENER_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
    };

    // Store HWND immediately so stop_listener can post WM_QUIT even during setup
    LISTENER_HWND.store(hwnd.0 as *mut std::ffi::c_void, Ordering::SeqCst);

    // Store AppHandle in window user data using Arc
    let app_ptr = Arc::into_raw(Arc::new(app));
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize) };

    if let Err(e) = unsafe { AddClipboardFormatListener(hwnd) } {
        error!("Failed to add clipboard format listener: {:?}", e);
        unsafe { let _ = Arc::from_raw(app_ptr); }
        LISTENER_HWND.store(std::ptr::null_mut(), Ordering::SeqCst);
        LISTENER_RUNNING.store(false, Ordering::SeqCst);
        return;
    }

    info!("Win32 event-driven clipboard listener started");

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&msg) };
    }

    unsafe { let _ = RemoveClipboardFormatListener(hwnd); }
    unsafe { let _ = Arc::from_raw(app_ptr); }
    LISTENER_HWND.store(std::ptr::null_mut(), Ordering::SeqCst);
    LISTENER_RUNNING.store(false, Ordering::SeqCst);
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn clipboard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            if LISTENER_PAUSED.load(Ordering::SeqCst) {
                return LRESULT(0);
            }
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if ptr != 0 {
                // Clone the AppHandle out of the Arc-backed user data and hand
                // it to the worker queue. This must not block — the message
                // pump would stall. send_to_worker uses try_send and drops
                // the event if the queue is full.
                let arc = Arc::from_raw(ptr as *const AppHandle);
                let handle = (*arc).clone();
                let _ = Arc::into_raw(arc);
                send_to_worker(handle);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ─── Fallback Polling Listener (non-Windows) ──────────────────────

#[cfg(not(target_os = "windows"))]
fn start_polling_listener(app: AppHandle) {
    use arboard::Clipboard;
    use crate::services::pipeline::{RawClipboardContent, process_clipboard_change};

    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to initialize clipboard: {}", e);
            LISTENER_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
    };

    let mut last_text: Option<String> = None;
    let mut last_image_hash: Option<u64> = None;

    while LISTENER_RUNNING.load(Ordering::SeqCst) {
        if let Ok(image) = clipboard.get_image() {
            // Simple hash for polling dedup
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            image.bytes.hash(&mut hasher);
            let hash = hasher.finish();

            let is_new = match &last_image_hash {
                Some(h) => *h != hash,
                None => true,
            };
            if is_new {
                last_image_hash = Some(hash);
                last_text = None;
                // Directly call pipeline for consistency
                process_clipboard_change(&app);
            }
        } else if let Ok(content) = clipboard.get_text() {
            let content = content.trim().to_string();
            if !content.is_empty() {
                let is_new = match &last_text {
                    Some(last) => *last != content,
                    None => true,
                };
                if is_new {
                    last_text = Some(content);
                    last_image_hash = None;
                    process_clipboard_change(&app);
                }
            }
        }
        thread::sleep(Duration::from_millis(500));
    }

    LISTENER_RUNNING.store(false, Ordering::SeqCst);
}

#[allow(dead_code)]
pub fn stop_listener() {
    LISTENER_RUNNING.store(false, Ordering::SeqCst);

    // Drop the sender so the worker's recv() returns Disconnected and the
    // thread drains + exits. Done before posting WM_QUIT so both halves
    // (message thread + worker) wind down together.
    if let Ok(mut guard) = CLIPBOARD_QUEUE.lock() {
        *guard = None;
    }

    #[cfg(target_os = "windows")]
    {
        let ptr = LISTENER_HWND.load(Ordering::SeqCst);
        if !ptr.is_null() {
            let hwnd = HWND(ptr as *mut _);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}
