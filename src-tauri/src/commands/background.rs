use std::path::PathBuf;

use crate::AppState;

/// Opens a file picker dialog for selecting a background image,
/// copies it to the data directory, and updates the setting.
#[tauri::command]
pub fn pick_background_image(state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();

    #[cfg(target_os = "windows")]
    let selected = {
        let result = std::thread::spawn(move || {
            let output = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $ofd = New-Object System.Windows.Forms.OpenFileDialog; $ofd.Title = '选择背景图片'; $ofd.Filter = '图片文件|*.jpg;*.jpeg;*.png;*.webp'; $ofd.Multiselect = $false; if ($ofd.ShowDialog() -eq 'OK') { $ofd.FileName } else { '' }",
                ])
                .output()
                .map_err(|e| e.to_string())?;
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() {
                Ok::<Option<String>, String>(None)
            } else {
                Ok(Some(path))
            }
        });
        match result.join() {
            Ok(Ok(path)) => path,
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err("文件选择器失败".to_string()),
        }
    };

    #[cfg(not(target_os = "windows"))]
    let selected: Option<String> = None;

    let src_path = match selected {
        Some(p) => PathBuf::from(p),
        None => return Ok(None), // user cancelled
    };

    // Determine actual format from file header to avoid MIME mismatch
    let ext = {
        let mut buf = [0u8; 8];
        if let Ok(mut f) = std::fs::File::open(&src_path) {
            let _ = std::io::Read::read_exact(&mut f, &mut buf);
        }
        if buf[..4] == [0x89, 0x50, 0x4E, 0x47] {
            "png"
        } else if buf[..3] == [0xFF, 0xD8, 0xFF] {
            "jpg"
        } else if buf[..4] == [0x52, 0x49, 0x46, 0x46] {
            "webp"
        } else {
            src_path.extension().and_then(|e| e.to_str()).unwrap_or("png")
        }
    };

    // Clean up old background files
    if let Ok(entries) = std::fs::read_dir(&data_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("background") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    // Timestamp-based filename ensures React re-renders on every change
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let filename = format!("background_{}.{}", ts, ext);
    let dst_path = data_dir.join(&filename);

    // Copy file
    std::fs::copy(&src_path, &dst_path)
        .map_err(|e| format!("复制图片失败: {}", e))?;

    // Update setting
    state
        .settings_repo
        .set_setting("background_image", &filename)?;

    Ok(Some(filename))
}

/// Removes the current background image file and clears the setting.
#[tauri::command]
pub fn remove_background_image(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let current = state.settings_repo.get("background_image")?;
    if let Some(filename) = current {
        if !filename.is_empty() {
            let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
            let path = data_dir.join(&filename);
            if path.exists() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    state.settings_repo.set_setting("background_image", "")?;
    Ok(())
}

/// Returns the full path to the current background image, or empty string if none.
#[tauri::command]
pub fn get_background_image_path(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let filename = state.settings_repo.get("background_image")?.unwrap_or_default();
    if filename.is_empty() {
        return Ok(String::new());
    }
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let path = data_dir.join(&filename);
    if path.exists() {
        Ok(path.to_string_lossy().to_string())
    } else {
        Ok(String::new())
    }
}
