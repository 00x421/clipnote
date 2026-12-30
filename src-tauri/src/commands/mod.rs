// SPDX-License-Identifier: GPL-3.0-or-later
pub mod clipboard;
pub mod snippets;
pub mod files;
pub mod settings;
pub mod system;
pub mod url_preview;
pub mod quick_panel;
pub mod tag;
pub mod snap;
pub mod hotkey;
pub mod data_path;
pub mod background;
pub mod backup;
pub mod cloud_sync;
pub mod installed_apps;
pub mod live_sync;
pub mod storage;

pub mod preview;

#[cfg(windows)]
mod pin_picture;
