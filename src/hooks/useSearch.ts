import { useState, useEffect, useRef } from 'react';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseSearchOptions {
  searchQuery: string;
  contentType: string;
  sourceApp: string;
  enabled: boolean;
}

export function useSearch({ searchQuery, contentType, sourceApp, enabled }: UseSearchOptions) {
  const [results, setResults] = useState<ClipboardEntry[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const seqRef = useRef(0);

  useEffect(() => {
    if (!enabled) {
      setResults([]);
      return;
    }

    const q = searchQuery.trim();
    if (!q && !contentType && !sourceApp) {
      setResults([]);
      return;
    }

    const seq = ++seqRef.current;
    const timer = setTimeout(async () => {
      setIsSearching(true);
      try {
        if (q) {
          const data = await api.searchHistory(q, 200, contentType || undefined, sourceApp || undefined);
          if (seq === seqRef.current) setResults(data);
        } else {
          const data = await api.getHistory(200, 0, contentType || undefined, sourceApp || undefined, contentType === 'pinned' ? true : undefined);
          if (seq === seqRef.current) setResults(data);
        }
      } catch (e) {
        console.error('Search failed', e);
      } finally {
        if (seq === seqRef.current) setIsSearching(false);
      }
    }, 300);

    return () => clearTimeout(timer);
  }, [searchQuery, contentType, sourceApp, enabled]);

  return { results, isSearching };
}
