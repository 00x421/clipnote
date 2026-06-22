import { useCallback, useRef } from 'react';
import type { ClipboardEntry } from '../types';
import type { AppAction } from '../store/AppContext';
import * as api from './useApi';

interface UseClipboardActionsParams {
  dispatch: React.Dispatch<AppAction>;
  showToast: (msg: string) => void;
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
    const entry = historyRef.current.find(e => e.id === id);
    if (entry) {
      dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: { ...entry, is_pinned: pinned } });
    }
  }, [dispatch]);

  const updateTags = useCallback(async (id: number, tags: string[]) => {
    await api.updateTags(id, tags);
    const entry = historyRef.current.find(e => e.id === id);
    if (entry) {
      dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: { ...entry, tags: [...tags] } });
    }
  }, [dispatch]);

  const snapPaste = useCallback(async (id: number, pinned: boolean) => {
    const d = await api.getClipboardDetail(id);
    await api.pasteContent(d.content, d.content_type, pinned, d.html_content);
    api.incrementUseCount(id).catch(e => console.warn('incrementUseCount failed:', e));
    bumpUseCount(historyRef, dispatch, id);
    api.playSound().catch(e => console.warn('playSound failed:', e));
  }, [dispatch, showToast]);

  const deleteItem = useCallback(async (id: number) => {
    await api.deleteClipboard(id);
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRY', payload: id });
  }, [dispatch, showToast]);

  const deleteSelected = useCallback(async (ids: number[]) => {
    if (ids.length === 0) return;
    await Promise.all(ids.map(id => api.deleteClipboard(id)));
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRIES', payload: ids });
    showToast(`已删除 ${ids.length} 条记录`);
  }, [dispatch, showToast]);

  const syncHistory = useCallback((history: ClipboardEntry[]) => {
    historyRef.current = history;
  }, []);

  return { copyItem, pasteItem, pasteItemPlain, openItem, togglePin, updateTags, snapPaste, deleteItem, deleteSelected, syncHistory };
}
