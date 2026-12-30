// SPDX-License-Identifier: GPL-3.0-or-later
import type { SavedLinkMetadata } from '../types';
import React, { createContext, useContext, useReducer, ReactNode } from 'react';
import type { ClipboardEntry, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings, TabType, WindowMode } from '../types';

interface AppState {
  activeTab: TabType;
  historyRevision: number;
  clipboardHistory: ClipboardEntry[];
  snippetGroups: SnippetGroup[];
  snippets: Snippet[];
  fileGroups: FileGroup[];
  fileFavorites: FileFavorite[];
  settings: Settings;
  searchQuery: string;
  sourceAppFilter: string;
  contentTypeFilter: string;
  isLoading: boolean;
  windowMode: WindowMode;
  sidebarCollapsed: { snippets: boolean; files: boolean; tags: boolean };
}

export type AppAction =
  | { type: 'SET_TAB'; payload: TabType }
  | { type: 'SET_CLIPBOARD_HISTORY'; payload: ClipboardEntry[] }
  | { type: 'ADD_CLIPBOARD_ENTRY'; payload: ClipboardEntry }
  | { type: 'APPEND_CLIPBOARD_HISTORY'; payload: ClipboardEntry[] }
  | { type: 'DELETE_CLIPBOARD_ENTRY'; payload: number }
  | { type: 'DELETE_CLIPBOARD_ENTRIES'; payload: number[] }
  | { type: 'SET_SNIPPET_GROUPS'; payload: SnippetGroup[] }
  | { type: 'SET_SNIPPETS'; payload: Snippet[] }
  | { type: 'SET_FILE_GROUPS'; payload: FileGroup[] }
  | { type: 'SET_FILE_FAVORITES'; payload: FileFavorite[] }
  | { type: 'SET_SETTINGS'; payload: Settings }
  | { type: 'SET_SEARCH_QUERY'; payload: string }
  | { type: 'SET_SOURCE_APP_FILTER'; payload: string }
  | { type: 'SET_CONTENT_TYPE_FILTER'; payload: string }
  | { type: 'SET_LOADING'; payload: boolean }
  | { type: 'UPDATE_LINK_METADATA'; payload: SavedLinkMetadata }
  | { type: 'UPDATE_CLIPBOARD_ENTRY'; payload: ClipboardEntry }
  | { type: 'SET_WINDOW_MODE'; payload: WindowMode }
  | { type: 'SET_SIDEBAR_COLLAPSED'; payload: { key: 'snippets' | 'files' | 'tags'; value: boolean } }
  | { type: 'SET_SETTING'; payload: { key: string; value: string } };

export const initialState: AppState = {
  activeTab: 'history',
  historyRevision: 0,
  clipboardHistory: [],
  snippetGroups: [],
  snippets: [],
  fileGroups: [],
  fileFavorites: [],
  settings: {
    theme: 'system',
    hotkey: 'Alt+C',
    autostart: true,
    retention_days: 0,
    max_history: 1000,
    deduplicate: true,
    style: 'mica',
    surface_opacity: 100,
    privacy_categories: '[]',
    privacy_prefix_visible: 3,
    privacy_suffix_visible: 3,
    sequential_mode: false,
    clipboard_monitoring: true,
    snap_edge: 'right',
    custom_sensitive_patterns: '[]',
    background_image: '',
    background_opacity: 100,
    webdav_url: '',
    webdav_username: '',
    webdav_password: '',
    cloud_sync_enabled: false,
    cloud_sync_interval: 120,
    cloud_sync_full_interval: 3600,
    cloud_sync_images: true,
    cloud_sync_device_name: '',
    cloud_sync_folder: 'clipnote_sync',
    enable_top_snap: true,
    excluded_apps: '[]',
  },
  searchQuery: '',
  sourceAppFilter: '',
  contentTypeFilter: '',
  isLoading: true,
  windowMode: 'normal',
  sidebarCollapsed: { snippets: false, files: false, tags: false },
};

export function appReducer(state: AppState, action: AppAction): AppState {
  const next = reduceState(state, action);
  if (next.clipboardHistory === state.clipboardHistory ||
      action.type === 'APPEND_CLIPBOARD_HISTORY' || action.type === 'UPDATE_LINK_METADATA') return next;
  return { ...next, historyRevision: state.historyRevision + 1 };
}

function reduceState(state: AppState, action: AppAction): AppState {
  switch (action.type) {
    case 'SET_TAB':
      return { ...state, activeTab: action.payload };
    case 'SET_CLIPBOARD_HISTORY':
      return { ...state, clipboardHistory: action.payload };
    case 'ADD_CLIPBOARD_ENTRY':
      return {
        ...state,
        clipboardHistory: [action.payload, ...state.clipboardHistory.filter(e => e.id !== action.payload.id)]
      };
    case 'APPEND_CLIPBOARD_HISTORY': {
      const existingIds = new Set(state.clipboardHistory.map(e => e.id));
      const newItems = action.payload.filter(e => !existingIds.has(e.id));
      return { ...state, clipboardHistory: [...state.clipboardHistory, ...newItems] };
    }
    case 'DELETE_CLIPBOARD_ENTRY':
      return {
        ...state,
        clipboardHistory: state.clipboardHistory.filter(e => e.id !== action.payload),
      };
    case 'DELETE_CLIPBOARD_ENTRIES': {
      const deleteSet = new Set(action.payload);
      return {
        ...state,
        clipboardHistory: state.clipboardHistory.filter(e => !deleteSet.has(e.id)),
      };
    }
    case 'SET_SNIPPET_GROUPS':
      return { ...state, snippetGroups: action.payload };
    case 'SET_SNIPPETS':
      return { ...state, snippets: action.payload };
    case 'SET_FILE_GROUPS':
      return { ...state, fileGroups: action.payload };
    case 'SET_FILE_FAVORITES':
      return { ...state, fileFavorites: action.payload };
    case 'SET_SETTINGS':
      return { ...state, settings: action.payload };
    case 'SET_SEARCH_QUERY':
      return { ...state, searchQuery: action.payload };
    case 'SET_SOURCE_APP_FILTER':
      return { ...state, sourceAppFilter: action.payload };
    case 'SET_CONTENT_TYPE_FILTER':
      return { ...state, contentTypeFilter: action.payload };
    case 'SET_LOADING':
      return { ...state, isLoading: action.payload };
    case 'UPDATE_LINK_METADATA': {
      const { id, link_title, favicon_url } = action.payload;
      const index = state.clipboardHistory.findIndex(entry => entry.id === id);
      if (index < 0) return state;
      const history = state.clipboardHistory.slice();
      history[index] = { ...history[index], link_title, favicon_url };
      return { ...state, clipboardHistory: history };
    }
    case 'UPDATE_CLIPBOARD_ENTRY':
      return {
        ...state,
        clipboardHistory: state.clipboardHistory.map(e =>
          e.id === action.payload.id ? action.payload : e
        ),
      };
    case 'SET_WINDOW_MODE':
      return { ...state, windowMode: action.payload };
    case 'SET_SIDEBAR_COLLAPSED':
      return { ...state, sidebarCollapsed: { ...state.sidebarCollapsed, [action.payload.key]: action.payload.value } };
    case 'SET_SETTING': {
      const { key, value } = action.payload;
      const boolKeys = new Set(['autostart', 'deduplicate', 'sequential_mode', 'clipboard_monitoring', 'cloud_sync_enabled', 'cloud_sync_images', 'enable_top_snap']);
      const numKeys = new Set(['retention_days', 'max_history', 'surface_opacity', 'privacy_prefix_visible', 'privacy_suffix_visible', 'background_opacity', 'cloud_sync_interval', 'cloud_sync_full_interval']);
      const jsonKeys = new Set(['custom_sensitive_patterns', 'privacy_categories']);
      let parsed: string | number | boolean = value;
      if (boolKeys.has(key)) parsed = value === 'true';
      else if (numKeys.has(key)) parsed = Number(value) || 0;
      else if (jsonKeys.has(key)) parsed = value;
      return { ...state, settings: { ...state.settings, [key]: parsed } };
    }
    default:
      return state;
  }
}

const AppContext = createContext<{
  state: AppState;
  dispatch: React.Dispatch<AppAction>;
} | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(appReducer, initialState);

  return (
    <AppContext.Provider value={{ state, dispatch }}>
      {children}
    </AppContext.Provider>
  );
}

export function useAppState() {
  const context = useContext(AppContext);
  if (!context) {
    throw new Error('useAppState must be used within AppProvider');
  }
  return context;
}
