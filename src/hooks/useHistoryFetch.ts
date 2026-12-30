// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useRef, useEffect, useState } from 'react';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseHistoryFetchOptions {
  setHistory: (items: ClipboardEntry[]) => void;
  appendHistory: (items: ClipboardEntry[]) => void;
  pageSize: number;
  loadedCount: number;
  type?: string;
  app?: string;
}

export function useHistoryFetch({ setHistory, appendHistory, pageSize, loadedCount, type, app }: UseHistoryFetchOptions) {
  const count = useRef(loadedCount);
  count.current = loadedCount;
  const hasMoreRef = useRef(true);
  const loadingRef = useRef(false);
  const fetchSeqRef = useRef(0);

  const fetchHistory = useCallback(async (reset = false, limit = pageSize) => {
    const seq = ++fetchSeqRef.current;
    const offset = reset ? 0 : count.current;
    loadingRef.current = true;
    try {
      const data = await api.getHistory(limit + 1, offset,
        type && type !== 'pinned' ? type : undefined, app || undefined, type === 'pinned');
      if (seq !== fetchSeqRef.current) return;
      hasMoreRef.current = data.length > limit;
      const items = data.slice(0, limit);
      if (reset) setHistory(items);
      else appendHistory(items);
    } finally {
      if (seq === fetchSeqRef.current) loadingRef.current = false;
    }
  }, [setHistory, appendHistory, pageSize, type, app]);

  const loadMore = useCallback(async () => {
    if (loadingRef.current || !hasMoreRef.current) return;
    await fetchHistory(false).catch(() => { /* useApi reports errors */ });
  }, [fetchHistory]);

  const invalidate = useCallback(() => {
    ++fetchSeqRef.current;
    loadingRef.current = false;
  }, []);
  return { fetchHistory, loadMore, hasMoreRef, invalidate };
}

// Filtered pages have their own cursor so switching back to All or opening
// the snap panel cannot expose a partial, filtered copy of the main history.
export function useFilteredHistory(type: string, app: string, enabled: boolean, revision: number) {
  const key = enabled ? JSON.stringify([type, app]) : '';
  const [page, setPage] = useState({ key: '', rows: [] as ClipboardEntry[] });
  const [failed, setFailed] = useState('');
  const [attempt, setAttempt] = useState(0);
  const replace = useCallback((rows: ClipboardEntry[]) => setPage({ key, rows }), [key]);
  const append = useCallback((items: ClipboardEntry[]) => setPage(prev => {
    if (prev.key !== key) return prev;
    const ids = new Set(prev.rows.map(r => r.id));
    return { key, rows: [...prev.rows, ...items.filter(r => !ids.has(r.id))] };
  }), [key]);
  const { fetchHistory, loadMore, invalidate } = useHistoryFetch({
    setHistory: replace, appendHistory: append, pageSize: 50, loadedCount: page.rows.length, type, app,
  });
  const current = useRef(page);
  current.current = page;
  useEffect(() => {
    if (!key) {
      // Leaving a filter drops its cached rows: keeping them made a later
      // re-entry show stale rows as if fresh, hiding the loading state and the
      // retry button when the refetch failed.
      setPage(prev => prev.key ? { key: '', rows: [] } : prev);
      return;
    }
    let cancelled = false;
    setFailed('');
    const old = current.current;
    const limit = old.key === key ? Math.max(50, old.rows.length) : 50;
    void fetchHistory(true, limit).catch(() => { if (!cancelled) setFailed(key); });
    return () => { cancelled = true; invalidate(); };
  }, [key, revision, attempt, fetchHistory, invalidate]);
  return {
    rows: page.key === key ? page.rows : [],
    loadMore,
    loading: page.key !== key && failed !== key,
    retry: failed === key ? () => setAttempt(n => n + 1) : undefined,
  };
}
