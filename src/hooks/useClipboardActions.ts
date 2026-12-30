// SPDX-License-Identifier: GPL-3.0-or-later
import { isSensitiveEntry } from '../utils/privacyMask';
import { useCallback, useRef, useMemo } from 'react';
import type { ClipboardEntry } from '../types';
import type { AppAction } from '../store/AppContext';
import * as api from './useApi';

interface UseClipboardActionsParams {
  dispatch: React.Dispatch<AppAction>;
  showToast: (msg: string, failed?: boolean) => void;
  windowPinned: boolean;
}

function bumpUseCount(historyRef: React.MutableRefObject<ClipboardEntry[]>, dispatch: React.Dispatch<AppAction>, id: number) {
  const entry = historyRef.current.find(e => e.id === id);
  if (entry) {
    dispatch({
      type: 'UPDATE_CLIPBOARD_ENTRY',
      payload: { ...entry, use_count: entry.use_count + 1 },
    });
  }
}

// The actions below are async and report failures through the app-error toast
// `safeInvoke` broadcasts, but most of the props they are handed to are typed
// `(…) => void` (keyboard, buttons, double-click) and called fire-and-forget.
// Passing a promise-returning function to those left an unhandled rejection on
// every failure. Convert it here, at the boundary, instead of at each call site.
export function fireAndForget<A extends unknown[]>(fn: (...args: A) => unknown): (...args: A) => void {
  return (...args: A) => {
    try {
      // Promise.resolve also covers handlers that answer synchronously.
      void Promise.resolve(fn(...args)).catch(e => console.warn('clipboard action failed:', e));
    } catch (e) {
      console.warn('clipboard action failed:', e);
    }
  };
}

export function useClipboardActions({ dispatch, showToast, windowPinned }: UseClipboardActionsParams) {
  const historyRef = useRef<ClipboardEntry[]>([]);

  const copyItem = useCallback(async (id: number) => {
    const d = await api.getClipboardDetail(id);
    if (d.content_type === 'image') {
      await api.setClipboardImage(d.content);
    } else if (d.content_type === 'files') {
      const paths = d.content.split('\n').map(s => s.trim()).filter(Boolean);
      await api.setClipboardFiles(paths);
    } else if (d.html_content) {
      await api.setClipboardHtml(d.html_content, d.content);
    } else {
      await api.setClipboardContent(d.content);
    }
    api.incrementUseCount(id).catch(e => console.warn('incrementUseCount failed:', e));
    bumpUseCount(historyRef, dispatch, id);
    showToast('已复制');
    api.playSound().catch(e => console.warn('playSound failed:', e));
  }, [showToast, dispatch]);

  const pasteItem = useCallback(async (id: number) => {
    const d = await api.getClipboardDetail(id);
    await api.pasteContent(d.content, d.content_type, windowPinned, d.html_content);
    api.incrementUseCount(id).catch(e => console.warn('incrementUseCount failed:', e));
    bumpUseCount(historyRef, dispatch, id);
    api.playSound().catch(e => console.warn('playSound failed:', e));
  }, [windowPinned, dispatch]);

  const pasteItemPlain = useCallback(async (id: number) => {
    const d = await api.getClipboardDetail(id);
    await api.pasteContent(d.content, d.content_type, windowPinned);
    api.incrementUseCount(id).catch(e => console.warn('incrementUseCount failed:', e));
    bumpUseCount(historyRef, dispatch, id);
    api.playSound().catch(e => console.warn('playSound failed:', e));
  }, [windowPinned, dispatch]);

  const openItem = useCallback(async (id: number) => {
    const d = await api.getClipboardDetail(id);
    await api.openContent(d.content, d.content_type);
  }, []);

  const togglePin = useCallback(async (id: number, pinned: boolean) => {
    await api.togglePin(id, pinned);
    showToast(pinned ? '已置顶' : '已取消置顶');
    const entry = historyRef.current.find(e => e.id === id);
    if (entry) {
      dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: { ...entry, is_pinned: pinned } });
    }
  }, [dispatch, showToast]);

  const updateTags = useCallback(async (id: number, tags: string[]) => {
    await api.updateTags(id, tags);
    const entry = historyRef.current.find(e => e.id === id);
    if (entry) {
      dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: { ...entry, tags: [...tags] } });
    }
  }, [dispatch]);

  // Resolves to whether the paste landed, so the snap panel can stay open when
  // it did not. Never rejects: the failure toast comes from safeInvoke.
  const snapPaste = useCallback(async (id: number, pinned: boolean, plain = false) => {
    try {
      const d = await api.getClipboardDetail(id);
      await api.pasteContent(d.content, d.content_type, pinned, plain ? undefined : d.html_content);
      api.incrementUseCount(id).catch(e => console.warn('incrementUseCount failed:', e));
      bumpUseCount(historyRef, dispatch, id);
      api.playSound().catch(e => console.warn('playSound failed:', e));
      return true;
    } catch (e) {
      console.warn('snapPaste failed:', e);
      return false;
    }
  }, [dispatch]);

  const deleteSelected = useCallback(async (rows: ClipboardEntry[], silent = false) => {
    const ids = rows.map(row => row.id);
    const pinnedIds = rows.filter(row => row.is_pinned).map(row => row.id);
    const confirmed = rows.filter(row => row.is_sensitive || isSensitiveEntry(row.tags)).map(row => row.id);
    try {
      const archived = await api.deleteClipboard(ids, confirmed, pinnedIds);
      dispatch({ type: 'DELETE_CLIPBOARD_ENTRIES', payload: ids });
      if (!silent && archived.length) {
        window.dispatchEvent(new CustomEvent('trash-undo', { detail: archived }));
      }
      return ids;
    } catch { return []; } // safeInvoke reports the failure.
  }, [dispatch]);

  const syncHistory = useCallback((history: ClipboardEntry[]) => {
    historyRef.current = history;
  }, []);

  return useMemo(() => ({
    copyItem, pasteItem, pasteItemPlain, openItem, togglePin, updateTags, snapPaste, deleteSelected, syncHistory,
  }), [copyItem, pasteItem, pasteItemPlain, openItem, togglePin, updateTags, snapPaste, deleteSelected, syncHistory]);
}
