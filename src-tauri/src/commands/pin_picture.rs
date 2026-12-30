// SPDX-License-Identifier: GPL-3.0-or-later
//! Temporary pictures own their pixels. No WebView, history reference or disk cache.
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
    sync::{Arc, Mutex},
};
use tauri_plugin_dialog::DialogExt;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static PINS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

pub fn show(app: tauri::AppHandle, image: image::RgbaImage) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("clipnote-pin".into())
        .spawn(move || {
            // All HWND and bitmap operations stay on their creating thread.
            unsafe { run(app, Arc::new(image), tx) };
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|_| "钉图窗口初始化失败".to_string())?
}

unsafe fn paint(
    hwnd: HWND,
    pixels: &image::RgbaImage,
    scale: f64,
    alpha: u8,
    center: POINT,
) -> bool {
    let w = (pixels.width() as f64 * scale).round().max(1.) as u32;
    let h = (pixels.height() as f64 * scale).round().max(1.) as u32;
    if u64::from(w) * u64::from(h) > 24_000_000 {
        return false;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w as i32;
    info.bmiHeader.biHeight = -(h as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut raw = null_mut();
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return false;
    }
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
    if bmp.is_null() {
        DeleteDC(dc);
        return false;
    }
    let old = SelectObject(dc, bmp);
    let scaled;
    let src = if pixels.dimensions() == (w, h) {
        pixels
    } else {
        scaled = image::imageops::resize(pixels, w, h, image::imageops::FilterType::Triangle);
        &scaled
    };
    let buf = std::slice::from_raw_parts_mut(raw as *mut u8, (w * h * 4) as usize);
    for (dest, p) in buf.chunks_exact_mut(4).zip(src.pixels()) {
        let [r, g, b, a] = p.0;
        let premul = |v: u8| ((v as u16 * a as u16) / 255) as u8;
        dest.copy_from_slice(&[premul(b), premul(g), premul(r), a.max(1)]);
    }
    let size = SIZE {
        cx: w as i32,
        cy: h as i32,
    };
    let pos = POINT {
        x: center.x - size.cx / 2,
        y: center.y - size.cy / 2,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let ok = UpdateLayeredWindow(
        hwnd,
        null_mut(),
        &pos,
        &size,
        dc,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    ) != 0;
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ok
}

unsafe fn menu(hwnd: HWND, top: bool) -> u32 {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    for (id, label) in [
        (1, "复制图片\tCtrl+C"),
        (2, "另存为\tCtrl+S"),
        (3, "原始尺寸\tCtrl+0"),
        (4, "透明度 100%"),
        (5, "透明度 75%"),
        (6, "透明度 50%"),
        (7, "始终置顶"),
        (8, "关闭\tEsc"),
        (9, "关闭全部钉图"),
    ] {
        let text: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
        AppendMenuW(
            menu,
            if id == 7 && top { MF_CHECKED } else { 0 },
            id,
            text.as_ptr(),
        );
    }
    let mut p = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let result = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null_mut(),
    );
    DestroyMenu(menu);
    result as u32
}

unsafe fn run(
    app: tauri::AppHandle,
    pixels: Arc<image::RgbaImage>,
    ready: std::sync::mpsc::Sender<Result<(), String>>,
) {
    let mut point = zeroed();
    GetCursorPos(&mut point);
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    );
    let r = monitor.rcWork;
    let mut scale = 1f64
        .min((r.right - r.left) as f64 * 0.65 / pixels.width() as f64)
        .min((r.bottom - r.top) as f64 * 0.65 / pixels.height() as f64);
    let center = POINT {
        x: (r.left + r.right) / 2,
        y: (r.top + r.bottom) / 2,
    };
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        windows_sys::w!("STATIC"),
        windows_sys::w!("ClipNote 贴图"),
        WS_POPUP | 0x100, /* SS_NOTIFY */
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        null_mut(),
        null_mut(),
    );
    if hwnd.is_null() || !paint(hwnd, &pixels, scale, 255, center) {
        if !hwnd.is_null() {
            DestroyWindow(hwnd);
        }
        let _ = ready.send(Err("创建贴图失败".into()));
        return;
    }
    if let Ok(mut pins) = PINS.lock() {
        pins.push(hwnd as isize);
    }
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(hwnd);
    let _ = ready.send(Ok(()));
    let mut alpha = 255u8;
    let mut top = true;
    let mut msg: MSG = zeroed();
    let mut last_click: Option<(u32, POINT)> = None;
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let command = match msg.message {
            WM_CLOSE | WM_LBUTTONDBLCLK => break,
            WM_LBUTTONDOWN => {
                if let Some((time, point)) = last_click {
                    if msg.time.wrapping_sub(time) <= GetDoubleClickTime()
                        && (point.x - msg.pt.x).abs() < 5
                        && (point.y - msg.pt.y).abs() < 5
                    {
                        break;
                    }
                }
                last_click = Some((msg.time, msg.pt));
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, msg.lParam);
                continue;
            }
            WM_RBUTTONUP => menu(hwnd, top),
            WM_MOUSEWHEEL => {
                if (msg.wParam >> 16) as i16 > 0 {
                    10
                } else {
                    11
                }
            }
            WM_KEYDOWN => match msg.wParam {
                27 => break,
                67 if ctrl => 1,
                83 if ctrl => 2,
                48 if ctrl => 3,
                _ => 0,
            },
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if IsWindow(hwnd) == 0 {
                    break;
                }
                continue;
            }
        };
        match command {
            1 => {
                if let Err(e) = super::system::copy_rgba(&pixels) {
                    log::warn!("Pin copy: {e}");
                }
            }
            2 => {
                let img = pixels.clone();
                app.dialog()
                    .file()
                    .set_file_name("ClipNote.png")
                    .add_filter("PNG", &["png"])
                    .save_file(move |dest| {
                        if let Some(path) = dest.and_then(|f| f.into_path().ok()) {
                            if let Err(e) = img.save_with_format(path, image::ImageFormat::Png) {
                                log::warn!("Pin save: {e}");
                            }
                        }
                    });
            }
            7 => {
                top = !top;
                SetWindowPos(
                    hwnd,
                    if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE,
                );
            }
            8 => break,
            9 => {
                if let Ok(pins) = PINS.lock() {
                    for &p in pins.iter() {
                        PostMessageW(p as HWND, WM_CLOSE, 0, 0);
                    }
                }
            }
            3..=6 | 10 | 11 => {
                let mut bounds = zeroed();
                GetWindowRect(hwnd, &mut bounds);
                let center = POINT {
                    x: (bounds.left + bounds.right) / 2,
                    y: (bounds.top + bounds.bottom) / 2,
                };
                let mut next = scale;
                match command {
                    3 => next = 1.,
                    4 => alpha = 255,
                    5 => alpha = 191,
                    6 => alpha = 128,
                    _ if ctrl => {
                        alpha = if command == 10 {
                            alpha.saturating_add(20)
                        } else {
                            alpha.saturating_sub(20).max(40)
                        }
                    }
                    _ => {
                        next =
                            (scale * if command == 10 { 1.12 } else { 1. / 1.12 }).clamp(0.01, 8.)
                    }
                }
                if paint(hwnd, &pixels, next, alpha, center) {
                    scale = next;
                }
            }
            _ => {}
        }
    }
    if let Ok(mut pins) = PINS.lock() {
        pins.retain(|&p| p != hwnd as isize);
    }
    DestroyWindow(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layered_pin_renders_and_resizes_offscreen() {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                windows_sys::w!("STATIC"),
                windows_sys::w!("pin-test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!hwnd.is_null());
            let image = image::RgbaImage::from_pixel(80, 40, image::Rgba([20, 30, 40, 180]));
            let center = POINT { x: 200, y: 100 };
            assert!(paint(hwnd, &image, 1., 255, center));
            assert!(paint(hwnd, &image, 0.5, 180, center));
            let mut r = zeroed();
            GetWindowRect(hwnd, &mut r);
            DestroyWindow(hwnd);
            assert_eq!((r.left, r.top, r.right, r.bottom), (180, 90, 220, 110));
        }
    }
}
