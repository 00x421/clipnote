// SPDX-License-Identifier: GPL-3.0-or-later
/// Save clipboard RGBA bytes, returning `(path, visual_hash)`.
///
/// The buffer is taken by value so the `RgbaImage` owns it outright: hashing
/// and PNG encoding then share one image instead of each allocating a private
/// copy of the full RGBA frame (~33 MB for a 4K screenshot). Callers must
/// reuse the returned hash rather than recomputing it from the saved file —
/// that would re-read and fully re-decode the PNG for an identical value.
pub fn save_clipboard_image(
    rgba_bytes: Vec<u8>,
    width: usize,
    height: usize,
) -> Result<(String, u64), String> {
    let data_dir = crate::global_state::get_current_data_dir();
    let attachments_dir = data_dir.join("attachments");
    std::fs::create_dir_all(&attachments_dir).map_err(|e| e.to_string())?;

    let now = chrono::Local::now();
    let filename = format!("screenshot_{}_{}x{}.png", now.format("%Y%m%d_%H%M%S"), width, height);
    let filepath = attachments_dir.join(&filename);

    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba_bytes)
        .ok_or("Failed to create image from raw RGBA data")?;

    // Hash before saving so both steps share this one buffer.
    let visual_hash = visual_hash_of(&img);
    img.save(&filepath).map_err(|e| e.to_string())?;

    Ok((filepath.to_string_lossy().to_string(), visual_hash))
}

/// Perceptual hash used by the dedup path.
///
/// Byte-for-byte identical to the historical
/// `DynamicImage::resize_exact(32, 32, Nearest)` + `as_bytes()` computation
/// (`resize_exact` delegates to `imageops::resize` for `ImageRgba8`), so hashes
/// remain comparable with rows already stored in the database.
pub fn visual_hash_of(img: &image::RgbaImage) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let thumb = image::imageops::resize(img, 32, 32, image::imageops::FilterType::Nearest);
    let mut hasher = DefaultHasher::new();
    // `as_raw()` on an RGBA buffer is the same byte slice `DynamicImage::as_bytes()`
    // yields, so this stays comparable with previously stored hashes.
    thumb.as_raw().hash(&mut hasher);
    hasher.finish()
}

pub fn calc_visual_hash_from_bytes(bytes: &[u8]) -> u64 {
    if let Ok(img) = image::load_from_memory(bytes) {
        calc_visual_hash(&img)
    } else {
        calc_byte_hash(bytes)
    }
}

pub fn calc_visual_hash_from_path(path: &str) -> u64 {
    if let Ok(bytes) = std::fs::read(path) {
        calc_visual_hash_from_bytes(&bytes)
    } else {
        0
    }
}

fn calc_visual_hash(img: &image::DynamicImage) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let thumb = img.resize_exact(32, 32, image::imageops::FilterType::Nearest);
    let mut hasher = DefaultHasher::new();
    thumb.as_bytes().hash(&mut hasher);
    hasher.finish()
}

fn calc_byte_hash(bytes: &[u8]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

// ─── Source App Detection ──────────────────────────────────────────

#[cfg(target_os = "windows")]
pub fn get_source_app() -> String {
    let info = crate::services::window_tracker::get_source_app_info();
    if let Some(ref exe_path) = info.exe_path {
        cache_app_icon(exe_path, &info.app_name);
    }
    info.app_name
}

#[cfg(not(target_os = "windows"))]
pub fn get_source_app() -> String {
    "System".to_string()
}

pub fn get_icons_dir() -> std::path::PathBuf {
    crate::global_state::get_current_data_dir().join("icons")
}

// Serializes icon extraction + cache writes across threads. Without this,
// two concurrent `get_or_cache_icon_path` calls for the same `app_name`
// (e.g. the lazy-load effect firing while `addManual` also fires for the
// same app) could both pass the `icon_path.exists()` check, both run
// `extract_icon_from_exe`, and both `fs::write` to the same PNG path —
// racing on the file write and potentially leaving a truncated cache.
fn icon_write_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

pub fn cache_app_icon(exe_path: &str, app_name: &str) {
    let icons_dir = get_icons_dir();
    let _ = std::fs::create_dir_all(&icons_dir);
    let icon_path = icons_dir.join(format!("{}.png", app_name));
    if icon_path.exists() {
        return;
    }

    // Hold the lock across extraction + write so concurrent callers for the
    // same app serialize. Cheap path (icon already cached) short-circuits
    // above before acquiring the lock.
    let _guard = icon_write_lock().lock().ok();
    // Re-check inside the lock: another thread may have just written it.
    if icon_path.exists() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(png_bytes) = extract_icon_from_exe(exe_path) {
            let _ = std::fs::write(&icon_path, png_bytes);
        }
    }
}

/// Return the cached icon path for `app_name`, extracting it from `exe_path`
/// on first request. Returns None if extraction fails (or on non-Windows).
pub fn get_or_cache_icon_path(exe_path: &str, app_name: &str) -> Option<std::path::PathBuf> {
    let icons_dir = get_icons_dir();
    let icon_path = icons_dir.join(format!("{}.png", app_name));
    if !icon_path.exists() {
        cache_app_icon(exe_path, app_name);
    }
    if icon_path.exists() {
        Some(icon_path)
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn extract_icon_from_exe(exe_path: &str) -> Option<Vec<u8>> {
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL, HICON};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, BI_RGB, HGDIOBJ, RGBQUAD,
    };
    use windows::core::PCWSTR;

    const ICON_SIZE: i32 = 32;

    let path_wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();

    let mut large_icon = HICON::default();
    let mut small_icon = HICON::default();
    let count = unsafe {
        ExtractIconExW(
            PCWSTR(path_wide.as_ptr()),
            0,
            Some(&mut large_icon),
            Some(&mut small_icon),
            1,
        )
    };
    if count == 0 {
        return None;
    }

    let icon = if !small_icon.0.is_null() {
        if !large_icon.0.is_null() && large_icon.0 != small_icon.0 {
            unsafe { let _ = DestroyIcon(large_icon); }
        }
        small_icon
    } else if !large_icon.0.is_null() {
        large_icon
    } else {
        return None;
    };

    let result = (|| -> Option<Vec<u8>> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return None;
            }

            let bitmap_info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: ICON_SIZE,
                    biHeight: -ICON_SIZE,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                bmiColors: [RGBQUAD::default()],
            };

            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                None,
                &bitmap_info,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ).ok()?;

            if bits.is_null() {
                let _ = DeleteDC(dc);
                return None;
            }

            let old_bmp = SelectObject(dc, HGDIOBJ(bitmap.0));

            let pixel_len = (ICON_SIZE as usize) * (ICON_SIZE as usize) * 4;
            std::slice::from_raw_parts_mut(bits as *mut u8, pixel_len).fill(0);

            DrawIconEx(dc, 0, 0, icon, ICON_SIZE, ICON_SIZE, 0, None, DI_NORMAL).ok()?;

            let bgra = std::slice::from_raw_parts(bits as *const u8, pixel_len);
            let mut rgba = vec![0u8; pixel_len];
            for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }

            let _ = SelectObject(dc, old_bmp);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);

            let img = image::RgbaImage::from_raw(ICON_SIZE as u32, ICON_SIZE as u32, rgba)?;
            let mut png_bytes = Vec::new();
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            img.write_to(&mut cursor, image::ImageFormat::Png).ok()?;

            Some(png_bytes)
        }
    })();

    unsafe { let _ = DestroyIcon(icon); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dedup compares this hash between a freshly captured screenshot (hashed
    /// from the RGBA buffer) and rows already in the database (hashed from the
    /// saved file). If a PNG round trip changed the value, the same screenshot
    /// would be inserted a second time.
    #[test]
    fn visual_hash_survives_png_roundtrip() {
        let mut rgba = Vec::with_capacity(8 * 8 * 4);
        for y in 0..8u32 {
            for x in 0..8u32 {
                rgba.extend_from_slice(&[
                    (x * 30) as u8,
                    (y * 30) as u8,
                    ((x + y) * 15) as u8,
                    255,
                ]);
            }
        }

        let img = image::RgbaImage::from_raw(8, 8, rgba).unwrap();
        let from_buffer = visual_hash_of(&img);

        let mut png = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut png),
            image::ImageFormat::Png,
        )
        .unwrap();
        let decoded = image::load_from_memory(&png).unwrap();
        let from_file = calc_visual_hash(&decoded);

        assert_eq!(
            from_buffer, from_file,
            "hash must not depend on whether the bytes came from memory or a PNG"
        );
    }

    #[test]
    fn visual_hash_distinguishes_images() {
        let black = image::RgbaImage::from_raw(4, 4, vec![0u8; 4 * 4 * 4]).unwrap();
        let white = image::RgbaImage::from_raw(4, 4, vec![255u8; 4 * 4 * 4]).unwrap();
        assert_ne!(visual_hash_of(&black), visual_hash_of(&white));
    }
}
