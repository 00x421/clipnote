import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseClipboardEventsOptions {
  onNewEntry: (entry: ClipboardEntry) => void;
}

export function useClipboardEvents({ onNewEntry }: UseClipboardEventsOptions) {
  useEffect(() => {
    const unlisten = listen<{ content: string; content_type: string; source_app: string; preview: string }>(
      'clipboard-change', async (event) => {
        try {
          const id = await api.addClipboard(event.payload.content, event.payload.content_type, event.payload.source_app, event.payload.preview);
          onNewEntry({
            id,
            content: event.payload.content,
            content_type: event.payload.content_type,
            source_app: event.payload.source_app,
            timestamp: Date.now(),
            preview: event.payload.preview,
            content_hash: 0,
            tags: [],
            is_pinned: false,
            use_count: 1,
          });
          api.playSound().catch(() => {});
        } catch (error) {
          console.error('Failed to save clipboard:', error);
        }
      }
    );
    return () => { unlisten.then(fn => fn()); };
  }, [onNewEntry]);
}
