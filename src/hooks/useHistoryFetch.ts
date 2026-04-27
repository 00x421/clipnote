import { useCallback, useRef } from 'react';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseHistoryFetchOptions {
  setHistory: (items: ClipboardEntry[]) => void;
  appendHistory: (items: ClipboardEntry[]) => void;
  pageSize: number;
}

export function useHistoryFetch({ setHistory, appendHistory, pageSize }: UseHistoryFetchOptions) {
  const offsetRef = useRef(0);
  const hasMoreRef = useRef(true);
  const loadingRef = useRef(false);
  const fetchSeqRef = useRef(0);

  const fetchHistory = useCallback(async (reset = false) => {
    const seq = ++fetchSeqRef.current;
    if (reset) {
      offsetRef.current = 0;
      hasMoreRef.current = true;
    }

    const currentOffset = reset ? 0 : offsetRef.current;
    const data = await api.getHistory(pageSize + 1, currentOffset);

    if (seq !== fetchSeqRef.current) return;

    const hasMore = data.length > pageSize;
    const items = hasMore ? data.slice(0, pageSize) : data;

    if (reset) {
      setHistory(items);
    } else {
      appendHistory(items);
    }

    offsetRef.current = currentOffset + items.length;
    hasMoreRef.current = hasMore;
  }, [setHistory, appendHistory, pageSize]);

  const loadMore = useCallback(async () => {
    if (loadingRef.current || !hasMoreRef.current) return;
    loadingRef.current = true;
    try {
      await fetchHistory(false);
    } finally {
      loadingRef.current = false;
    }
  }, [fetchHistory]);

  return { fetchHistory, loadMore, hasMoreRef };
}
