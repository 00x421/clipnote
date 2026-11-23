import { useEffect, useCallback } from 'react';
import { useAppState } from '../store/AppContext';
import * as api from './useApi';
import { useClipboardEvents } from './useClipboardEvents';
import { useThemeApply } from './useThemeApply';
import { useHistoryFetch } from './useHistoryFetch';
import type { ClipboardEntry } from '../types';

export function useDataLayer() {
  const { state, dispatch } = useAppState();

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity);

  const setHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const appendHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'APPEND_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const { fetchHistory, loadMore } = useHistoryFetch({ setHistory, appendHistory, pageSize: 50 });

  useEffect(() => {
    const loadData = async () => {
      try {
        const [groups, snippets, fileGroups, fileFavorites, settings] = await Promise.all([
          api.getSnippetGroups(),
          api.getSnippets(),
          api.getFileGroups(),
          api.getFileFavorites(),
          api.getSettings(),
          fetchHistory(true),
        ]);
        dispatch({ type: 'SET_SNIPPET_GROUPS', payload: groups });
        dispatch({ type: 'SET_SNIPPETS', payload: snippets });
        dispatch({ type: 'SET_FILE_GROUPS', payload: fileGroups });
        dispatch({ type: 'SET_FILE_FAVORITES', payload: fileFavorites });
        dispatch({ type: 'SET_SETTINGS', payload: settings });
        api.cleanupExpired(settings.retention_days).catch(e => console.warn('cleanup expired:', e));
      } catch (error) {
        console.error('Failed to load data:', error);
      } finally {
        dispatch({ type: 'SET_LOADING', payload: false });
      }
    };
    loadData();
  }, [dispatch, fetchHistory]);

  const handleNewEntry = useCallback((entry: ClipboardEntry) => {
    dispatch({ type: 'ADD_CLIPBOARD_ENTRY', payload: entry });
  }, [dispatch]);

  // A remote change rewrote rows behind our back: refetch the first page rather
  // than guessing which entry changed. Deliberately silent.
  const handleRemoteChange = useCallback(() => {
    fetchHistory(true).catch(e => console.warn('refresh after remote change:', e));
  }, [fetchHistory]);

  const handleLinkMetadataUpdated = useCallback(async (id: number) => {
    try {
      const entries = await api.getHistory(100, 0);
      const updated = entries.find(e => e.id === id);
      if (updated) {
        dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: updated });
      }
    } catch (e) { console.warn('Failed to refresh link metadata:', e); }
  }, [dispatch]);

  useClipboardEvents({ onNewEntry: handleNewEntry, onLinkMetadataUpdated: handleLinkMetadataUpdated, onRemoteChange: handleRemoteChange });

  return { loadMore };
}
