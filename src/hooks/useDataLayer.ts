// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useCallback, useState } from 'react';
import { useAppState } from '../store/AppContext';
import * as api from './useApi';
import { useClipboardEvents } from './useClipboardEvents';
import { useThemeApply } from './useThemeApply';
import { useHistoryFetch } from './useHistoryFetch';
import type { ClipboardEntry, SavedLinkMetadata } from '../types';

export function useDataLayer() {
  const { state, dispatch } = useAppState();

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity, !state.isLoading);

  const setHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const appendHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'APPEND_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const { fetchHistory, loadMore } = useHistoryFetch({ setHistory, appendHistory, pageSize: 50, loadedCount: state.clipboardHistory.length });

  // Don't mount an empty library while it loads: empty groups create a default group.
  const [libraries, setLibraries] = useState({ snippets: 'loading', files: 'loading' });
  const loadLibrary = useCallback(async (tab: 'files' | 'snippets') => {
    setLibraries(prev => ({ ...prev, [tab]: 'loading' }));
    try {
      if (tab === 'snippets') {
        const [groups, snippets] = await Promise.all([api.getSnippetGroups(), api.getSnippets()]);
        dispatch({ type: 'SET_SNIPPET_GROUPS', payload: groups });
        dispatch({ type: 'SET_SNIPPETS', payload: snippets });
      } else {
        const [groups, files] = await Promise.all([api.getFileGroups(), api.getFileFavorites()]);
        dispatch({ type: 'SET_FILE_GROUPS', payload: groups });
        dispatch({ type: 'SET_FILE_FAVORITES', payload: files });
      }
      setLibraries(prev => ({ ...prev, [tab]: 'ready' }));
    } catch {
      setLibraries(prev => ({ ...prev, [tab]: 'error' }));
    }
  }, [dispatch]);

  useEffect(() => {
    let cancelled = false;
    let background: number | undefined;
    async function loadData() {
      const [settings] = await Promise.allSettled([api.getSettings(), fetchHistory(true)]);
      if (cancelled) return;
      if (settings.status === 'fulfilled') {
        dispatch({ type: 'SET_SETTINGS', payload: settings.value });
      }
      dispatch({ type: 'SET_LOADING', payload: false });
      // Let the first history commit paint before dispatching secondary IPC.
      background = window.requestIdleCallback(() => {
        if (cancelled) return;
        void loadLibrary('snippets');
        void loadLibrary('files');
        if (settings.status === 'fulfilled') {
          api.cleanupExpired(settings.value.retention_days).catch(e => console.warn('cleanup expired:', e));
        }
      }, { timeout: 500 });
    }
    void loadData();
    return () => {
      cancelled = true;
      if (background !== undefined) window.cancelIdleCallback(background);
    };
  }, [dispatch, fetchHistory, loadLibrary]);

  const handleNewEntry = useCallback((entry: ClipboardEntry) => {
    dispatch({ type: 'ADD_CLIPBOARD_ENTRY', payload: entry });
  }, [dispatch]);

  // A remote change rewrote rows behind our back: refetch the first page rather
  // than guessing which entry changed. Deliberately silent.
  const handleRemoteChange = useCallback(() => {
    fetchHistory(true).catch(e => console.warn('refresh after remote change:', e));
  }, [fetchHistory]);

  // The storage panel in the settings tab deletes history rows, snippets and
  // file favourites behind these lists' back: silently refetch the first page
  // (as for a restored delete) and reload both libraries so neither tab keeps
  // rendering rows that no longer exist.
  const handleStorageCleaned = useCallback(() => {
    fetchHistory(true).catch(e => console.warn('refresh after storage cleanup:', e));
    void loadLibrary('snippets');
    void loadLibrary('files');
  }, [fetchHistory, loadLibrary]);

  useEffect(() => {
    window.addEventListener('trash-restored', handleRemoteChange);
    window.addEventListener('storage-cleaned', handleStorageCleaned);
    return () => {
      window.removeEventListener('trash-restored', handleRemoteChange);
      window.removeEventListener('storage-cleaned', handleStorageCleaned);
    };
  }, [handleRemoteChange, handleStorageCleaned]);

  const handleLinkMetadataUpdated = useCallback((metadata: SavedLinkMetadata) => {
    dispatch({ type: 'UPDATE_LINK_METADATA', payload: metadata });
  }, [dispatch]);

  useClipboardEvents({ onNewEntry: handleNewEntry, onLinkMetadataUpdated: handleLinkMetadataUpdated, onRemoteChange: handleRemoteChange });

  const tab = state.activeTab;
  const libraryStatus = tab === 'files' || tab === 'snippets' ? libraries[tab] : 'ready';
  const retryLibrary = () => {
    if (tab === 'files' || tab === 'snippets') void loadLibrary(tab);
  };
  return { loadMore, libraryStatus, retryLibrary };
}
