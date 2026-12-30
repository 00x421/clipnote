// SPDX-License-Identifier: GPL-3.0-or-later
import { invoke } from '@tauri-apps/api/core';
import type { ClipboardEntry, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings } from '../types';

const CMD_LABELS: Record<string, string> = {
  get_history: '加载历史',
  history_counts: '统计历史',
  get_clipboard_detail: '获取详情',
  list_trash: '读取回收站',
  restore_trash: '恢复记录',
  purge_trash: '永久删除',
  delete_clipboard: '删除',
  toggle_pin: '置顶',
  search_history: '搜索',
  update_tags: '更新标签',
  increment_use_count: '更新',
  set_clipboard_content: '写入剪贴板',
  set_clipboard_image: '写入剪贴板',
  paste_content: '粘贴',
  set_setting: '保存设置',
  get_settings: '加载设置',
  open_content: '打开',
  open_file: '打开文件',
  play_sound: '播放音效',
  get_snippet_groups: '加载分组',
  create_snippet_group: '创建分组',
  delete_snippet_group: '删除分组',
  rename_snippet_group: '重命名分组',
  get_snippets: '加载片段',
  create_snippet: '创建片段',
  delete_snippet: '删除片段',
  get_file_groups: '加载文件分组',
  create_file_group: '创建文件分组',
  delete_file_group: '删除文件分组',
  rename_file_group: '重命名文件分组',
  get_file_favorites: '加载收藏',
  add_file_favorite: '添加收藏',
  remove_file_favorite: '移除收藏',
  snap_enter: '进入贴靠',
  snap_collapse: '折叠',
  snap_restore: '恢复窗口',
  snap_reveal: '显示贴靠面板',
  snap_watch_start: '启动边缘监听',
  snap_watch_stop: '停止边缘监听',
  register_hotkey: '注册快捷键',
  get_all_tags: '加载标签',
  create_tag: '创建标签',
  rename_tag_globally: '重命名标签',
  delete_tag_globally: '删除标签',
  cleanup_expired: '清理过期',
  pick_backup_path: '选择备份路径',
  create_backup: '创建备份',
  pick_restore_file: '选择备份文件',
  restore_backup: '恢复备份',
  webdav_test_connection: '测试连接',
  backup_status: '读取备份状态',
  backup_configure: '设置自动备份',
  backup_now: '创建保护备份',
  backup_cloud_points: '读取云端版本',
  backup_restore_point: '恢复备份',
  webdav_get_remote_info: '获取云端信息',
  cloud_sync_get_status: '获取同步状态',
  cloud_sync_test_connection: '测试连接',
  cloud_sync_enable: '启用同步',
  cloud_sync_disable: '关闭同步',
  cloud_sync_trigger_now: '立即同步',
  list_local_snapshots: '获取本地快照',
  restore_from_snapshot: '从快照恢复',
};

function formatError(e: unknown, cmd: string): string {
  const raw = e instanceof Error ? e.message : typeof e === 'string' ? e : String(e);
  const label = CMD_LABELS[cmd];
  if (label) return `${label}失败`;
  return raw;
}

async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    const msg = formatError(e, cmd);
    window.dispatchEvent(new CustomEvent('app-error', { detail: msg }));
    throw e;
  }
}

export type HistoryCount = [type: string, app: string, count: number, pinned: number];
export function historyCounts(): Promise<HistoryCount[]> {
  return safeInvoke('history_counts', {});
}

export async function getHistory(limit = 100, offset = 0, contentType?: string, sourceApp?: string, pinnedOnly?: boolean): Promise<ClipboardEntry[]> {
  return safeInvoke('get_history', { limit, offset, contentType, sourceApp, pinnedOnly });
}

// Optional optimizations. A missing preview falls back to the asset protocol.
export function imagePreview(id: number, expanded: boolean, trash = false): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('image_preview', { id, expanded, trash });
}

export function setWebviewIdle(idle: boolean): Promise<void> {
  return invoke<void>('set_webview_idle', { idle });
}

export async function getClipboardDetail(id: number): Promise<ClipboardEntry> {
  return safeInvoke('get_clipboard_detail', { id });
}

export interface TrashItem {
  id: number;
  deleted_at: number;
  content_type: string;
  preview: string;
  source_app: string;
  is_pinned: boolean;
}

export const deleteClipboard = (ids: number[], confirmed: number[], pinnedIds: number[]) =>
  safeInvoke<number[]>('delete_clipboard', { ids, confirmed, pinnedIds });
export const listTrash = () => safeInvoke<TrashItem[]>('list_trash', {});
export const purgeTrash = (ids: number[]) => safeInvoke<void>('purge_trash', { ids });
export async function restoreTrash(ids: number[]) {
  const count = await safeInvoke<number>('restore_trash', { ids });
  if (count) window.dispatchEvent(new Event('trash-restored'));
  return count;
}


export async function togglePin(id: number, pinned: boolean): Promise<void> {
  return safeInvoke('toggle_pin', { id, pinned });
}

export async function searchHistory(query: string, limit = 50, contentType?: string, sourceApp?: string): Promise<ClipboardEntry[]> {
  return safeInvoke('search_history', { query, limit, contentType, sourceApp });
}

export async function cleanupExpired(retentionDays: number): Promise<number> {
  return safeInvoke('cleanup_expired', { retentionDays });
}

export async function updateTags(id: number, tags: string[]): Promise<void> {
  return safeInvoke('update_tags', { id, tags });
}

export async function incrementUseCount(id: number): Promise<void> {
  return safeInvoke('increment_use_count', { id });
}

// Tag management
export async function getAllTags(): Promise<Array<[string, number]>> {
  return safeInvoke('get_all_tags');
}

export async function createTag(name: string): Promise<void> {
  return safeInvoke('create_tag', { name });
}

export async function renameTagGlobally(oldName: string, newName: string): Promise<void> {
  return safeInvoke('rename_tag_globally', { oldName, newName });
}

export async function deleteTagGlobally(name: string): Promise<void> {
  return safeInvoke('delete_tag_globally', { name });
}

export async function setTagColor(name: string, color: string | null): Promise<void> {
  return safeInvoke('set_tag_color', { name, color });
}

export async function getTagColors(): Promise<Record<string, string>> {
  return safeInvoke('get_tag_colors');
}

export async function getEntriesByTag(tag: string): Promise<ClipboardEntry[]> {
  return safeInvoke('get_entries_by_tag', { tag });
}

export async function reorderTags(names: string[]): Promise<void> {
  return safeInvoke('reorder_tags', { names });
}

// Paste queue
export async function getPasteQueue(): Promise<number[]> {
  return safeInvoke('get_paste_queue');
}

export async function setPasteQueue(itemIds: number[]): Promise<void> {
  return safeInvoke('set_paste_queue', { itemIds });
}

export async function pasteNextStep(): Promise<void> {
  return safeInvoke('paste_next_step');
}

// 快捷短语
export async function getSnippetGroups(): Promise<SnippetGroup[]> {
  return safeInvoke('get_snippet_groups');
}

export async function createSnippetGroup(name: string): Promise<number> {
  return safeInvoke('create_snippet_group', { name });
}

export async function deleteSnippetGroup(id: number): Promise<void> {
  return safeInvoke('delete_snippet_group', { id });
}

export async function reorderSnippetGroups(ids: number[]): Promise<void> {
  return safeInvoke('reorder_snippet_groups', { ids });
}

export async function renameSnippetGroup(id: number, name: string): Promise<void> {
  return safeInvoke('rename_snippet_group', { id, name });
}

export async function getSnippets(groupId?: number): Promise<Snippet[]> {
  return safeInvoke('get_snippets', { groupId });
}

export async function createSnippet(groupId: number, content: string, title: string): Promise<number> {
  return safeInvoke('create_snippet', { groupId, content, title });
}

export async function updateSnippet(id: number, content: string, title: string): Promise<void> {
  return safeInvoke('update_snippet', { id, content, title });
}

export async function deleteSnippet(id: number): Promise<void> {
  return safeInvoke('delete_snippet', { id });
}

// 文件收藏
export async function getFileGroups(): Promise<FileGroup[]> {
  return safeInvoke('get_file_groups');
}

export async function createFileGroup(name: string): Promise<number> {
  return safeInvoke('create_file_group', { name });
}

export async function deleteFileGroup(id: number): Promise<void> {
  return safeInvoke('delete_file_group', { id });
}

export async function renameFileGroup(id: number, name: string): Promise<void> {
  return safeInvoke('rename_file_group', { id, name });
}

export async function getFileFavorites(groupId?: number): Promise<FileFavorite[]> {
  return safeInvoke('get_file_favorites', { groupId });
}

export async function addFileFavorite(groupId: number, path: string, name: string, isFolder: boolean): Promise<number> {
  return safeInvoke('add_file_favorite', { groupId, path, name, isFolder });
}

export async function removeFileFavorite(id: number): Promise<void> {
  return safeInvoke('remove_file_favorite', { id });
}

export async function pickFileFavorite(isFolder: boolean): Promise<string | null> {
  return safeInvoke('pick_file_favorite', { isFolder });
}

export async function reorderFileGroups(ids: number[]): Promise<void> {
  return safeInvoke('reorder_file_groups', { ids });
}

export async function reorderFileFavorites(ids: number[]): Promise<void> {
  return safeInvoke('reorder_file_favorites', { ids });
}

// 设置
export async function getSettings(): Promise<Settings> {
  return safeInvoke('get_settings');
}

export async function setSetting(key: string, value: string): Promise<void> {
  return safeInvoke('set_setting', { key, value });
}

export async function getPrivacyCategoryIds(): Promise<string[]> {
  return safeInvoke('get_privacy_category_ids');
}

// 系统
export async function setClipboardContent(content: string): Promise<void> {
  return safeInvoke('set_clipboard_content', { content });
}

export async function setClipboardImage(dataUrl: string): Promise<void> {
  return safeInvoke('set_clipboard_image', { dataUrl });
}

// 写入富文本：CF_HTML + CF_UNICODETEXT 同时设置，粘贴到 Word/富文本框时保留格式
export async function setClipboardHtml(html: string, text: string): Promise<void> {
  return safeInvoke('set_clipboard_html', { html, text });
}

// 写入多文件路径（CF_HDROP），粘贴到资源管理器时作为文件粘贴
CMD_LABELS['set_clipboard_files'] = '写入文件列表';
export async function setClipboardFiles(paths: string[]): Promise<void> {
  return safeInvoke('set_clipboard_files', { paths });
}

export async function openFile(path: string): Promise<void> {
  return safeInvoke('open_file', { path });
}

export async function openContent(content: string, contentType: string): Promise<void> {
  return safeInvoke('open_content', { content, contentType });
}

export async function getAppIconPath(appName: string): Promise<string | null> {
  return safeInvoke('get_app_icon_path', { appName });
}

// 统一粘贴：写入剪贴板 + 恢复前台窗口 + 模拟 Ctrl+V
export async function pasteContent(content: string, contentType: string, pinned: boolean, htmlContent?: string): Promise<void> {
  return safeInvoke('paste_content', { content, contentType, pinned, htmlContent });
}

// 设置窗口置顶模式（always_on_top + WS_EX_NOACTIVATE）
export async function setWindowPinned(pinned: boolean): Promise<void> {
  return safeInvoke('set_window_pinned', { pinned });
}

export async function playSound(): Promise<void> {
  return safeInvoke('play_sound');
}

// 贴靠模式
export async function snapEnter(edge: string = 'right'): Promise<void> {
  return safeInvoke('snap_enter', { edge });
}

export async function snapCollapse(edge: string = 'right'): Promise<void> {
  return safeInvoke('snap_collapse', { edge });
}

export async function snapRestore(): Promise<void> {
  return safeInvoke('snap_restore');
}

/** Lift the reveal gate once the panel has painted a full frame. */
export async function snapReveal(): Promise<void> {
  return safeInvoke('snap_reveal');
}

export async function getScreenInfo(): Promise<{ width: number; height: number }> {
  return safeInvoke('get_screen_info');
}

export async function snapWatchStart(edge: string = 'right'): Promise<void> {
  return safeInvoke('snap_watch_start', { edge });
}

export async function snapWatchStop(): Promise<void> {
  return safeInvoke('snap_watch_stop');
}

// 快捷键
export async function registerHotkey(hotkey: string): Promise<void> {
  return safeInvoke('register_hotkey', { hotkey });
}

export async function testHotkeyAvailable(hotkey: string): Promise<boolean> {
  return safeInvoke('test_hotkey_available', { hotkey });
}

// 数据管理
export async function getDataPath(): Promise<string> {
  return safeInvoke('get_data_path');
}

export async function pickDataFolder(): Promise<string | null> {
  return safeInvoke('pick_data_folder');
}

export async function changeDataPath(newPath: string): Promise<string> {
  return safeInvoke('change_data_path', { newPath });
}

export async function openDataFolder(): Promise<void> {
  return safeInvoke('open_data_folder');
}

// 背景图
export async function pickBackgroundImage(): Promise<string | null> {
  return safeInvoke('pick_background_image');
}

export async function removeBackgroundImage(): Promise<void> {
  return safeInvoke('remove_background_image');
}

export async function getBackgroundImagePath(): Promise<string> {
  return safeInvoke('get_background_image_path');
}

// 备份/恢复
export async function pickBackupPath(): Promise<string | null> {
  return safeInvoke('pick_backup_path');
}

export async function createBackup(toPath: string): Promise<void> {
  return safeInvoke('create_backup', { toPath });
}

export async function pickRestoreFile(): Promise<string | null> {
  return safeInvoke('pick_restore_file');
}

export async function restoreBackup(fromPath: string): Promise<void> {
  return safeInvoke('restore_backup', { fromPath });
}

// 本地快照（VACUUM INTO 自动创建）
export interface SnapshotInfo {
  path: string;
  size: number;
  modified_at: number;
  entry_count: number;
}

export async function listLocalSnapshots(): Promise<SnapshotInfo[]> {
  return safeInvoke('list_local_snapshots');
}

export async function restoreFromSnapshot(path: string): Promise<void> {
  return safeInvoke('restore_from_snapshot', { path });
}

// WebDAV 云备份
export async function webdavTestConnection(): Promise<void> {
  return safeInvoke('webdav_test_connection');
}

export type BackupKind = 'manual' | 'auto' | 'upgrade' | 'restore' | 'daily' | 'cloud' | 'legacy';
export interface BackupPoint { name: string; time: number; kind: BackupKind; size: number }
export interface BackupStatus {
  local: boolean; cloud: boolean; lastUpload: number; error: string; points: BackupPoint[];
}

export const backupStatus = () => safeInvoke<BackupStatus>('backup_status');
export const configureBackup = (local: boolean, cloud: boolean, password?: string) =>
  safeInvoke<void>('backup_configure', { local, cloud, password });
export const backupNow = (kind: 'manual' | 'upgrade' | 'cloud', password = '') =>
  safeInvoke<void>('backup_now', { kind, password });
export const cloudPoints = () => safeInvoke<BackupPoint[]>('backup_cloud_points');
export const restorePoint = (name: string, cloud: boolean, password: string) =>
  safeInvoke<void>('backup_restore_point', { name, cloud, password });

export async function webdavGetRemoteInfo(): Promise<{ size: number | null; last_modified: string | null } | null> {
  return safeInvoke('webdav_get_remote_info');
}

// Cloud sync
export interface SyncStatus {
  enabled: boolean;
  device_id: string;
  device_name: string;
  last_sync_ts: number;
  last_full_sync_ts: number;
  is_syncing: boolean;
  error: string | null;
  entries_synced: number;
  remote_device_count: number;
  pending_uploads: number;
  days_since_sync: number | null;
  failed_queue_size: number;
}

export async function cloudSyncGetStatus(): Promise<SyncStatus> {
  return safeInvoke('cloud_sync_get_status');
}

export async function cloudSyncTestConnection(): Promise<void> {
  return safeInvoke('cloud_sync_test_connection');
}

export async function cloudSyncEnable(): Promise<void> {
  return safeInvoke('cloud_sync_enable');
}

export async function cloudSyncDisable(): Promise<void> {
  return safeInvoke('cloud_sync_disable');
}

export async function cloudSyncTriggerNow(): Promise<void> {
  return safeInvoke('cloud_sync_trigger_now');
}

// Live sync
CMD_LABELS['live_sync_get_config'] = '读取实时同步配置';
CMD_LABELS['live_sync_get_status'] = '获取实时同步状态';
CMD_LABELS['live_sync_connect'] = '连接同步服务器';
CMD_LABELS['live_sync_disconnect'] = '断开同步服务器';
CMD_LABELS['live_sync_forget'] = '清除同步配置';
CMD_LABELS['live_sync_test_connection'] = '测试同步服务器';

/** The address and the fact that a key is stored — never the key itself. */
export interface LiveSyncConfig {
  url: string;
  has_key: boolean;
  enabled: boolean;
}

/** One peer, as the server last reported it. */
export interface LiveSyncDevice {
  name: string;
  online: boolean;
  last_seen_at: number;
}

export interface LiveSyncStatus {
  enabled: boolean;
  configured: boolean;
  url: string;
  /** `unconfigured` | `connecting` | `connected` | `retrying` | `idle`. */
  state: string;
  last_sync_ts: number;
  pending: number;
  server_id: string;
  cursor: number | null;
  other_devices: LiveSyncDevice[];
  error: string | null;
}

export async function liveSyncGetConfig(): Promise<LiveSyncConfig> {
  return safeInvoke('live_sync_get_config');
}

export async function liveSyncGetStatus(): Promise<LiveSyncStatus> {
  return safeInvoke('live_sync_get_status');
}

/** Resolves with the server version. An empty key keeps the stored one. */
export async function liveSyncConnect(url: string, key?: string): Promise<string> {
  return safeInvoke('live_sync_connect', { url, key: key ?? null });
}

export async function liveSyncDisconnect(): Promise<void> {
  return safeInvoke('live_sync_disconnect');
}

export async function liveSyncForget(): Promise<void> {
  return safeInvoke('live_sync_forget');
}

export async function liveSyncTestConnection(url: string, key?: string): Promise<string> {
  return safeInvoke('live_sync_test_connection', { url, key: key ?? null });
}

// OCR
CMD_LABELS['ocr_extract_text'] = '识别文字';
export async function ocrExtractText(id: number): Promise<string> {
  return safeInvoke('ocr_extract_text', { id });
}

// 拖拽导出
CMD_LABELS['prepare_drag_file'] = '准备拖拽文件';
export async function prepareDragFile(content: string, ext: string): Promise<string> {
  return safeInvoke('prepare_drag_file', { content, ext });
}

// 已安装应用列表（用于排除应用选择）
CMD_LABELS['list_installed_apps'] = '加载应用列表';
export interface InstalledApp {
  name: string;
  exe_name: string;
  exe_path: string | null;
}
export async function listInstalledApps(): Promise<InstalledApp[]> {
  return safeInvoke('list_installed_apps');
}

export interface IconRequest {
  app_name: string;
  exe_path: string;
}
export async function getAppIconPaths(items: IconRequest[]): Promise<Array<string | null>> {
  return safeInvoke('get_app_icon_paths', { items });
}

/// True when the app was launched by its autostart entry (`--minimized`), so the
/// window must stay in the tray instead of taking focus at login.
export async function startedMinimized(): Promise<boolean> {
  return safeInvoke('started_minimized');
}

export const ensureImageViewer = () => invoke<boolean>('ensure_image_viewer');
export const originalImage = (id: number) => invoke<string>('original_image', { id });
export const saveOriginalImage = (id: number) => invoke<boolean>('save_original_image', { id });

export type FileInfo = { path: string; size: number | null; modified: number | null; folder: boolean };
export const previewFiles = (paths: string[]) => safeInvoke<FileInfo[]>('preview_files', { paths });
export const dragPaths = (ids: number[]) => safeInvoke<string[]>('drag_paths', { ids });
export const pinPicture = (id: number) => safeInvoke<void>('pin_picture', { id });

// 存储占用与清理（数据管理）
export interface StorageStats {
  data_dir: string;
  total_bytes: number;
  db_bytes: number;
  history: {
    total: number; pinned: number; unpinned: number; sensitive: number;
    sensitive_unpinned: number; sensitive_30d: number; sensitive_90d: number;
    older_30d: number; older_90d: number;
  };
  trash: { total: number };
  attachments: { files: number; bytes: number; orphan_files: number; orphan_bytes: number };
  snippets: { total: number; groups: number };
  files: { total: number; groups: number };
  tags: { total: number; unused: number };
  backups: {
    files: number; bytes: number; oldest_ms: number;
    keep3_files: number; keep3_bytes: number;
    days7_files: number; days7_bytes: number;
    snapshots: number; snapshot_bytes: number;
  };
  cache: { icon_files: number; icon_bytes: number; icon_unused: number; icon_unused_bytes: number; log_bytes: number };
  sync: { outbox: number; applied: number; tombstones: number };
}
export interface CleanupOutcome { removed: number; freed_bytes: number }
export interface CompactOutcome { before_bytes: number; after_bytes: number }

CMD_LABELS['get_storage_stats'] = '读取存储占用';
CMD_LABELS['clear_history'] = '清理历史';
CMD_LABELS['clear_trash'] = '清空回收站';
CMD_LABELS['cleanup_orphan_attachments'] = '清理无引用附件';
CMD_LABELS['clear_all_snippets'] = '清空短语';
CMD_LABELS['clear_all_file_favorites'] = '清空收藏';
CMD_LABELS['cleanup_unused_tags'] = '清理未使用标签';
CMD_LABELS['cleanup_old_backups'] = '清理旧备份';
CMD_LABELS['cleanup_cache'] = '清理缓存';
CMD_LABELS['compact_database'] = '压缩数据库';

// Anything that removed history, snippets or favourites refreshes the lists
// that hold those rows in React state (see useDataLayer / useSearch).
const notifyCleaned = () => window.dispatchEvent(new Event('storage-cleaned'));

export const getStorageStats = () => safeInvoke<StorageStats>('get_storage_stats');

/** Delete unpinned entries older than `days` days; `null` = every unpinned entry. */
export async function clearHistory(days: number | null): Promise<number> {
  const removed = await safeInvoke<number>('clear_history', { days });
  if (removed > 0) notifyCleaned();
  return removed;
}

export async function clearTrash(): Promise<number> {
  const removed = await safeInvoke<number>('clear_trash');
  if (removed > 0) notifyCleaned();
  return removed;
}

export const cleanupOrphanAttachments = () =>
  safeInvoke<number>('cleanup_orphan_attachments');

export async function clearAllSnippets(): Promise<number> {
  const removed = await safeInvoke<number>('clear_all_snippets');
  if (removed > 0) notifyCleaned();
  return removed;
}

export async function clearAllFileFavorites(): Promise<number> {
  const removed = await safeInvoke<number>('clear_all_file_favorites');
  if (removed > 0) notifyCleaned();
  return removed;
}

export async function cleanupUnusedTags(): Promise<number> {
  const removed = await safeInvoke<number>('cleanup_unused_tags');
  if (removed > 0) notifyCleaned();
  return removed;
}

export const cleanupOldBackups = (mode: 'keep3' | 'days7') =>
  safeInvoke<CleanupOutcome>('cleanup_old_backups', { mode });
export const cleanupCache = () => safeInvoke<CleanupOutcome>('cleanup_cache');
export const compactDatabase = () => safeInvoke<CompactOutcome>('compact_database');
