// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useMemo, useCallback } from 'react';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseSearchOptions {
  searchQuery: string;
  contentType: string;
  sourceApp: string;
  enabled: boolean;
}

export function useSearch({ searchQuery, contentType, sourceApp, enabled }: UseSearchOptions) {
  // A request identity also distinguishes A → B → A while the first A is in flight.
  const query = searchQuery.trim();
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const refresh = () => setAttempt(n => n + 1);
    window.addEventListener('trash-restored', refresh);
    // Storage cleanup deletes rows the current search results may still hold.
    window.addEventListener('storage-cleaned', refresh);
    return () => {
      window.removeEventListener('trash-restored', refresh);
      window.removeEventListener('storage-cleaned', refresh);
    };
  }, []);
  const request = useMemo(() => enabled && query ? { query, contentType, sourceApp } : null,
    [enabled, query, contentType, sourceApp, attempt]);
  const [completed, setCompleted] = useState<{
    request: NonNullable<typeof request>;
    rows: ClipboardEntry[];
    failed?: boolean;
  } | null>(null);

  useEffect(() => {
    if (!request) {
      setCompleted(null);
      return;
    }
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const rows = await api.searchHistory(request.query, 200,
          request.contentType || undefined, request.sourceApp || undefined);
        if (cancelled) return;
        const phrase = /^"(.+)"$/s.exec(request.query);
        const words = request.query.split(/\s+/);
        const terms = phrase ? [phrase[1]] : words.length > 16 ? [request.query] : words;
        const escaped = terms.map(t => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
        const searchPattern = request.query.length <= 1024 ? new RegExp('(' + escaped.join('|') + ')', 'iu') : undefined;
        setCompleted({ request, rows: rows.map(row => row.is_sensitive ? row : { ...row, searchPattern }) });
      } catch {
        // safeInvoke already reports the failure.
        if (!cancelled) setCompleted({ request, rows: [], failed: true });
      }
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [request]);

  const updateResults = useCallback((update: (rows: ClipboardEntry[]) => ClipboardEntry[]) => {
    setCompleted(prev => prev && prev.request === request ? { ...prev, rows: update(prev.rows) } : prev);
  }, [request]);

  return {
    results: completed?.request === request ? completed.rows : EMPTY,
    isSearching: !!request && completed?.request !== request,
    retrySearch: completed?.request === request && completed.failed ? () => setAttempt(n => n + 1) : undefined,
    updateResults,
  };
}

const EMPTY: ClipboardEntry[] = [];
