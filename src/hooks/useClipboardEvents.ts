// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import * as api from './useApi';
import type { ClipboardEntry, SavedLinkMetadata } from '../types';

interface UseClipboardEventsOptions {
  onNewEntry: (entry: ClipboardEntry) => void;
  onLinkMetadataUpdated?: (metadata: SavedLinkMetadata) => void;
  /** Remote changes landed: refetch without the sound or the focus steal. */
  onRemoteChange?: () => void;
}

export function useClipboardEvents({ onNewEntry, onLinkMetadataUpdated, onRemoteChange }: UseClipboardEventsOptions) {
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

    const unlistenProtection = listen('clipboard-protection-failed', () => {
      window.dispatchEvent(new CustomEvent('app-error', {
        detail: 'Windows 加密失败，本次敏感内容未保存到历史记录',
      }));
    });

    const unlistenLink = listen<SavedLinkMetadata>('link-metadata-updated', (event) => {
      onLinkMetadataUpdated?.(event.payload);
    });

    // The live sync emitted this: another device's change has been written into
    // the local database, so the list is stale. No sound and no focus: the user
    // did not copy anything here.
    const unlistenRemote = listen('history-changed', () => {
      onRemoteChange?.();
    });

    return () => {
      unlisten.then(fn => fn());
      unlistenProtection.then(fn => fn());
      unlistenLink.then(fn => fn());
      unlistenRemote.then(fn => fn());
    };
  }, [onNewEntry, onLinkMetadataUpdated, onRemoteChange]);
}
