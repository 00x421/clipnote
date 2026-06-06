import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import * as api from './useApi';
import type { ClipboardEntry } from '../types';

interface UseClipboardEventsOptions {
  onNewEntry: (entry: ClipboardEntry) => void;
  onLinkMetadataUpdated?: (id: number) => void;
}

export function useClipboardEvents({ onNewEntry, onLinkMetadataUpdated }: UseClipboardEventsOptions) {
  useEffect(() => {
    const unlisten = listen<{ id: number; content: string; content_type: string; source_app: string; preview: string }>(
      'clipboard-change', async (event) => {
        try {
          const entry = await api.getClipboardDetail(event.payload.id);
          onNewEntry(entry);
          api.playSound().catch(e => console.warn('playSound:', e));
        } catch (error) {
          console.error('Failed to save clipboard:', error);
        }
      }
    );

    const unlistenLink = listen<number>('link-metadata-updated', async (event) => {
      onLinkMetadataUpdated?.(event.payload);
    });

    return () => {
      unlisten.then(fn => fn());
      unlistenLink.then(fn => fn());
    };
  }, [onNewEntry, onLinkMetadataUpdated]);
}
