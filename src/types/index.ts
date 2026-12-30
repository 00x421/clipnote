// SPDX-License-Identifier: GPL-3.0-or-later
export interface ClipboardEntry {
  searchPattern?: RegExp;
  id: number;
  content: string;
  content_type: string;
  source_app: string;
  timestamp: number;
  preview: string;
  content_hash: number;
  tags: string[];
  is_pinned: boolean;
  use_count: number;
  is_external?: boolean;
  is_sensitive?: boolean;
  rich_content?: string;
  html_content?: string;
  link_title?: string;
  favicon_url?: string;
  created_at?: number;
}

export interface SnippetGroup {
  id: number;
  name: string;
  sort_order: number;
  created_at: number;
}

export interface Snippet {
  id: number;
  group_id: number;
  content: string;
  title: string;
  sort_order: number;
  created_at: number;
}

export interface FileGroup {
  id: number;
  name: string;
  sort_order: number;
  created_at: number;
}

export interface FileFavorite {
  id: number;
  group_id: number;
  path: string;
  name: string;
  is_folder: boolean;
  sort_order: number;
  created_at: number;
}

export interface Settings {
  theme: string;
  hotkey: string;
  autostart: boolean;
  retention_days: number;
  max_history: number;
  deduplicate: boolean;
  style: string;
  surface_opacity: number;
  privacy_categories: string;
  privacy_prefix_visible: number;
  privacy_suffix_visible: number;
  sequential_mode: boolean;
  clipboard_monitoring: boolean;
  snap_edge: string;
  custom_sensitive_patterns: string;
  background_image: string;
  background_opacity: number;
  webdav_url: string;
  webdav_username: string;
  webdav_password: string;
  cloud_sync_enabled: boolean;
  cloud_sync_interval: number;
  cloud_sync_full_interval: number;
  cloud_sync_images: boolean;
  cloud_sync_device_name: string;
  cloud_sync_folder: string;
  enable_top_snap: boolean;
  excluded_apps: string;
}

export type TabType = 'history' | 'trash' | 'snippets' | 'files' | 'tags' | 'settings';
export type WindowMode = 'normal' | 'snap' | 'pill';

export type SavedLinkMetadata = Required<Pick<ClipboardEntry, 'id' | 'link_title' | 'favicon_url'>>;
