import { invoke } from '@tauri-apps/api/core';
import type { ClipboardEntry, ClipboardDetail, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings } from '../types';

export async function getHistory(limit = 100, offset = 0, contentType?: string, sourceApp?: string, pinnedOnly?: boolean): Promise<ClipboardEntry[]> {
  return invoke('get_history', { limit, offset, contentType, sourceApp, pinnedOnly });
}

export async function getClipboardDetail(id: number): Promise<ClipboardDetail> {
  return invoke('get_clipboard_detail', { id });
}

export async function addClipboard(content: string, contentType: string, sourceApp: string, preview: string): Promise<number> {
  return invoke('add_clipboard', {
    request: { content, content_type: contentType, source_app: sourceApp, preview }
  });
}

export async function deleteClipboard(id: number): Promise<void> {
  return invoke('delete_clipboard', { id });
}

export async function togglePin(id: number, pinned: boolean): Promise<void> {
  return invoke('toggle_pin', { id, pinned });
}

export async function searchHistory(query: string, limit = 50, contentType?: string, sourceApp?: string): Promise<ClipboardEntry[]> {
  return invoke('search_history', { query, limit, contentType, sourceApp });
}

export async function cleanupExpired(retentionDays: number): Promise<number> {
  return invoke('cleanup_expired', { retentionDays });
}

export async function updateTags(id: number, tags: string[]): Promise<void> {
  return invoke('update_tags', { id, tags });
}

export async function incrementUseCount(id: number): Promise<void> {
  return invoke('increment_use_count', { id });
}

// Tag management
export async function getAllTags(): Promise<Record<string, number>> {
  return invoke('get_all_tags');
}

export async function createTag(name: string): Promise<void> {
  return invoke('create_tag', { name });
}

export async function renameTagGlobally(oldName: string, newName: string): Promise<void> {
  return invoke('rename_tag_globally', { oldName, newName });
}

export async function deleteTagGlobally(name: string): Promise<void> {
  return invoke('delete_tag_globally', { name });
}

export async function setTagColor(name: string, color: string | null): Promise<void> {
  return invoke('set_tag_color', { name, color });
}

export async function getTagColors(): Promise<Record<string, string>> {
  return invoke('get_tag_colors');
}

export async function getEntriesByTag(tag: string): Promise<ClipboardEntry[]> {
  return invoke('get_entries_by_tag', { tag });
}

// Paste queue
export async function getPasteQueue(): Promise<number[]> {
  return invoke('get_paste_queue');
}

export async function setPasteQueue(itemIds: number[]): Promise<void> {
  return invoke('set_paste_queue', { itemIds });
}

export async function pasteNextStep(): Promise<void> {
  return invoke('paste_next_step');
}

// 快捷短语
export async function getSnippetGroups(): Promise<SnippetGroup[]> {
  return invoke('get_snippet_groups');
}

export async function createSnippetGroup(name: string): Promise<number> {
  return invoke('create_snippet_group', { name });
}

export async function deleteSnippetGroup(id: number): Promise<void> {
  return invoke('delete_snippet_group', { id });
}

export async function renameSnippetGroup(id: number, name: string): Promise<void> {
  return invoke('rename_snippet_group', { id, name });
}

export async function getSnippets(groupId?: number): Promise<Snippet[]> {
  return invoke('get_snippets', { groupId });
}

export async function createSnippet(groupId: number, content: string, title: string): Promise<number> {
  return invoke('create_snippet', { groupId, content, title });
}

export async function deleteSnippet(id: number): Promise<void> {
  return invoke('delete_snippet', { id });
}

// 文件收藏
export async function getFileGroups(): Promise<FileGroup[]> {
  return invoke('get_file_groups');
}

export async function createFileGroup(name: string): Promise<number> {
  return invoke('create_file_group', { name });
}

export async function deleteFileGroup(id: number): Promise<void> {
  return invoke('delete_file_group', { id });
}

export async function renameFileGroup(id: number, name: string): Promise<void> {
  return invoke('rename_file_group', { id, name });
}

export async function getFileFavorites(groupId?: number): Promise<FileFavorite[]> {
  return invoke('get_file_favorites', { groupId });
}

export async function addFileFavorite(groupId: number, path: string, name: string, isFolder: boolean): Promise<number> {
  return invoke('add_file_favorite', { groupId, path, name, isFolder });
}

export async function removeFileFavorite(id: number): Promise<void> {
  return invoke('remove_file_favorite', { id });
}

// 设置
export async function getSettings(): Promise<Settings> {
  return invoke('get_settings');
}

export async function setSetting(key: string, value: string): Promise<void> {
  return invoke('set_setting', { key, value });
}

// 系统
export async function setClipboardContent(content: string): Promise<void> {
  return invoke('set_clipboard_content', { content });
}

export async function setClipboardImage(dataUrl: string): Promise<void> {
  return invoke('set_clipboard_image', { dataUrl });
}

export async function openFile(path: string): Promise<void> {
  return invoke('open_file', { path });
}

export async function openContent(content: string, contentType: string): Promise<void> {
  return invoke('open_content', { content, contentType });
}

export async function getAppIconPath(appName: string): Promise<string | null> {
  return invoke('get_app_icon_path', { appName });
}

// 统一粘贴：写入剪贴板 + 恢复前台窗口 + 模拟 Ctrl+V
export async function pasteContent(content: string, contentType: string, pinned: boolean): Promise<void> {
  return invoke('paste_content', { content, contentType, pinned });
}

// 设置窗口置顶模式（always_on_top + WS_EX_NOACTIVATE）
export async function setWindowPinned(pinned: boolean): Promise<void> {
  return invoke('set_window_pinned', { pinned });
}

export async function playSound(): Promise<void> {
  return invoke('play_sound');
}

// 贴靠模式
export async function snapEnter(): Promise<void> {
  return invoke('snap_enter');
}

export async function snapCollapse(): Promise<void> {
  return invoke('snap_collapse');
}

export async function snapRestore(): Promise<void> {
  return invoke('snap_restore');
}

export async function getScreenInfo(): Promise<{ width: number; height: number }> {
  return invoke('get_screen_info');
}

// 快捷键
export async function registerHotkey(hotkey: string): Promise<void> {
  return invoke('register_hotkey', { hotkey });
}

export async function testHotkeyAvailable(hotkey: string): Promise<boolean> {
  return invoke('test_hotkey_available', { hotkey });
}
