// SPDX-License-Identifier: GPL-3.0-or-later
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Clone)]
pub struct InstalledApp {
    pub name: String,
    pub exe_name: String,
    pub exe_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IconRequest {
    pub app_name: String,
    pub exe_path: String,
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use std::collections::BTreeSet;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Once;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

    // STGM_READ = 0x00000000 (read-only access mode for IPersistFile::Load).
    const STGM_READ: u32 = 0;

    static COM_INIT: Once = Once::new();
    static mut COM_OK: bool = false;

    /// Ensure COM is initialized on this thread exactly once. Subsequent calls
    /// are no-ops; we don't uninitialize because the runtime lives for the
    /// process lifetime.
    fn ensure_com() -> bool {
        unsafe {
            COM_INIT.call_once(|| {
                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                COM_OK = hr.is_ok() || hr == windows::Win32::Foundation::S_FALSE;
            });
            COM_OK
        }
    }

    /// Resolve a .lnk shortcut to its target path via IShellLinkW + IPersistFile.
    /// Returns None if resolution fails for any reason (corrupt shortcut, COM
    /// unavailable, target missing, etc.).
    fn resolve_lnk_target(lnk_path: &Path) -> Option<String> {
        if !ensure_com() {
            return None;
        }
        unsafe {
            let shell_link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist_file: windows::Win32::System::Com::IPersistFile = shell_link.cast().ok()?;

            let wide: Vec<u16> = lnk_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            persist_file.Load(PCWSTR(wide.as_ptr()), STGM(STGM_READ)).ok()?;

            let mut buf = [0u16; 1024];
            let mut find_data = WIN32_FIND_DATAW::default();
            shell_link
                .GetPath(&mut buf, &mut find_data, SLGP_RAWPATH.0 as u32)
                .ok()?;

            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            if len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    fn walk_lnks(dir: &Path, out: &mut Vec<(String, Option<String>)>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_lnks(&path, out);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("lnk") {
                continue;
            }
            let target = resolve_lnk_target(&path);
            let exe_path = match target.as_deref() {
                Some(p) if Path::new(p).extension().and_then(|e| e.to_str()) == Some("exe") => p,
                _ => continue,
            };
            let exe_name = Path::new(exe_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if exe_name.is_empty() {
                continue;
            }
            out.push((exe_name, Some(exe_path.to_string())));
        }
    }

    pub fn list() -> Vec<InstalledApp> {
        let mut raw: Vec<(String, Option<String>)> = Vec::new();

        let user_start = dirs::data_dir().map(|d| {
            d.join("Microsoft").join("Windows").join("Start Menu").join("Programs")
        });
        let common_start = std::env::var_os("ProgramData").map(|p| {
            PathBuf::from(p)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        });

        for dir in user_start.iter().chain(common_start.iter()) {
            walk_lnks(dir, &mut raw);
        }

        // Dedupe by exe_name (first occurrence wins; case-insensitive key).
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut apps: Vec<InstalledApp> = Vec::with_capacity(raw.len());
        for (exe_name, exe_path) in raw {
            let lower = exe_name.to_ascii_lowercase();
            if !seen.insert(lower) {
                continue;
            }
            let name = exe_name.clone();
            apps.push(InstalledApp { name, exe_name, exe_path });
        }
        apps.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
        apps
    }
}

#[cfg(not(target_os = "windows"))]
mod stub_impl {
    use super::*;
    pub fn list() -> Vec<InstalledApp> {
        Vec::new()
    }
}

#[tauri::command]
pub fn list_installed_apps() -> Result<Vec<InstalledApp>, String> {
    #[cfg(target_os = "windows")]
    let apps = windows_impl::list();
    #[cfg(not(target_os = "windows"))]
    let apps = stub_impl::list();
    Ok(apps)
}

/// Resolve icon paths for a batch of apps. Icons are extracted from each
/// exe on first request and cached as PNGs in the icons dir; subsequent
/// calls are cheap stat checks.
///
/// Runs on a blocking thread so the main thread doesn't stall while
/// walking 50+ exes through ExtractIconExW.
#[tauri::command]
pub async fn get_app_icon_paths(items: Vec<IconRequest>) -> Result<Vec<Option<String>>, String> {
    tokio::task::spawn_blocking(move || {
        let out: Vec<Option<String>> = items
            .into_iter()
            .map(|req| {
                crate::services::pipeline::image::get_or_cache_icon_path(&req.exe_path, &req.app_name)
                    .map(|p| p.to_string_lossy().to_string())
            })
            .collect();
        out
    })
    .await
    .map_err(|e| e.to_string())
}
