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
          onNewEntry({
            id: entry.id,
            content: entry.content,
            content_type: entry.content_type,
            source_app: entry.source_app,
            timestamp: entry.timestamp,
            preview: entry.preview,
            content_hash: entry.content_hash,
            tags: entry.tags,
            is_pinned: entry.is_pinned,
            use_count: entry.use_count,
            is_external: entry.is_external,
            rich_content: entry.rich_content,
            is_sensitive: entry.is_sensitive,
            html_content: entry.html_content,
            link_title: entry.link_title,
            favicon_url: entry.favicon_url,
          });
          api.playSound().catch(() => {});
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
