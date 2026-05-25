import { useCallback, useRef } from 'react';
import type { ClipboardEntry } from '../types';
import * as api from './useApi';

interface UseClipboardActionsParams {
  dispatch: React.Dispatch<any>;
  showToast: (msg: string) => void;
  windowPinned: boolean;
}

function bumpUseCount(historyRef: React.MutableRefObject<ClipboardEntry[]>, dispatch: React.Dispatch<any>, id: number) {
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
    try {
      const d = await api.getClipboardDetail(id);
      if (d.content_type === 'image') {
        await api.setClipboardImage(d.content);
      } else {
        await api.setClipboardContent(d.content);
      }
      api.incrementUseCount(id).catch(() => {});
      bumpUseCount(historyRef, dispatch, id);
      showToast('已复制');
      api.playSound().catch(() => {});
    } catch (e) {
      console.error('复制失败:', e);
      showToast('复制失败');
    }
  }, [showToast, dispatch]);

  const pasteItem = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      await api.pasteContent(d.content, d.content_type, windowPinned);
      api.incrementUseCount(id).catch(() => {});
      bumpUseCount(historyRef, dispatch, id);
      api.playSound().catch(() => {});
    } catch (e) {
      console.error('粘贴失败:', e);
      showToast('粘贴失败');
    }
  }, [windowPinned, dispatch, showToast]);

  const openItem = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      await api.openContent(d.content, d.content_type);
    } catch (e) {
      console.error('打开失败:', e);
      showToast('打开失败');
    }
  }, [showToast]);

  const togglePin = useCallback(async (id: number, pinned: boolean) => {
    await api.togglePin(id, pinned);
    dispatch({
      type: 'SET_CLIPBOARD_HISTORY',
      payload: historyRef.current.map(e => e.id === id ? { ...e, is_pinned: pinned } : e),
    });
  }, [dispatch]);

  const updateTags = useCallback(async (id: number, tags: string[]) => {
    await api.updateTags(id, tags);
    dispatch({
      type: 'SET_CLIPBOARD_HISTORY',
      payload: historyRef.current.map(e => e.id === id ? { ...e, tags: [...tags] } : e),
    });
  }, [dispatch]);

  const snapCopy = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      if (d.content_type === 'image') await api.setClipboardImage(d.content);
      else await api.setClipboardContent(d.content);
      api.incrementUseCount(id).catch(() => {});
      bumpUseCount(historyRef, dispatch, id);
      showToast('已复制');
      api.playSound().catch(() => {});
    } catch (e) {
      console.error('复制失败:', e);
      showToast('复制失败');
    }
  }, [showToast, dispatch]);

  const snapPaste = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      await api.pasteContent(d.content, d.content_type, false);
      api.incrementUseCount(id).catch(() => {});
      bumpUseCount(historyRef, dispatch, id);
      api.playSound().catch(() => {});
    } catch (e) {
      console.error('粘贴失败:', e);
      showToast('粘贴失败');
    }
  }, [dispatch, showToast]);

  const deleteItem = useCallback(async (id: number) => {
    await api.deleteClipboard(id);
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRY', payload: id });
  }, [dispatch]);

  const deleteSelected = useCallback(async (ids: number[]) => {
    if (ids.length === 0) return;
    await Promise.all(ids.map(id => api.deleteClipboard(id)));
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRIES', payload: ids });
    showToast(`已删除 ${ids.length} 条记录`);
  }, [dispatch, showToast]);

  const syncHistory = useCallback((history: ClipboardEntry[]) => {
    historyRef.current = history;
  }, []);

  return { copyItem, pasteItem, openItem, togglePin, updateTags, snapCopy, snapPaste, deleteItem, deleteSelected, syncHistory };
}
