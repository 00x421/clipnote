// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useRef, useEffect } from 'react';
import { currentMonitor, getCurrentWindow, type Monitor } from '@tauri-apps/api/window';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry } from '../utils/privacyMask';
import { ensureImageViewer, pinPicture } from './useApi';

export type PreviewRequest = { ids: number[]; images: number[]; index: number; dark: boolean; monitor: Monitor | null };
let channel: BroadcastChannel | undefined;
let pending: PreviewRequest | undefined;
let active = false;
// A BroadcastChannel message posted before the viewer has attached its
// listener is dropped. The request therefore stays in `pending` until the
// viewer acknowledges it with 'received', and every 'ready' (its listener is
// up) or new ensureImageViewer result re-posts whatever is still pending.
let allowed: number[] = [];
let timeout: number;
let sequence = 0;
export const viewerOpen = () => active;

function fail() {
  clearTimeout(timeout);
  pending = undefined;
  active = false;
  window.dispatchEvent(new CustomEvent('app-error', { detail: '无法打开图片预览' }));
}

async function open(ids: number[], images: number[], index: number) {
  const ticket = ++sequence;
  allowed = ids;
  active = true;
  clearTimeout(timeout);
  timeout = window.setTimeout(fail, 12000);
  try {
    channel ??= new BroadcastChannel('clipnote-image-viewer');
    // Keep `pending` until the viewer acknowledges it with 'received': posting
    // to a channel nobody listens on yet loses the message, and clearing it up
    // front lost a request whenever a second open() arrived while the window
    // was still loading.
    const deliver = () => {
      if (pending) channel!.postMessage(pending);
    };
    channel.onmessage = ({ data }) => {
      if (data === 'ready') deliver();
      if (data === 'received') { pending = undefined; clearTimeout(timeout); }
      if (active && allowed.includes(data?.paste)) {
        active = false;
        allowed = [];
        window.dispatchEvent(new CustomEvent('preview-paste', { detail: data.paste }));
      }
      if (data === 'failed') fail();
      if (data === 'closed') {
        active = false;
        allowed = [];
        pending = undefined;
        clearTimeout(timeout);
        void getCurrentWindow().setFocus();
      }
    };
    const monitor = await currentMonitor();
    if (ticket !== sequence) return;
    pending = { ids, images, index, monitor, dark: document.documentElement.classList.contains('dark') };
    await ensureImageViewer();
    if (ticket !== sequence) return;
    deliver();
  } catch {
    if (ticket === sequence) fail();
  }
}

// Keep row callbacks stable. Send only IDs, never history text or image bytes.
export function canPreview(item: ClipboardEntry) {
  return !(item.is_sensitive || isSensitiveEntry(item.tags)) ||
    !!document.querySelector('[data-preview-id="' + item.id + '"][data-revealed="true"]');
}

export function useImageViewer(items: ClipboardEntry[], selected?: number | null, enabled = true) {
  const latest = useRef(items);
  latest.current = items;
  const preview = useCallback((id: number, imagesOnly = false) => {
    const list = latest.current;
    const item = list.find(row => row.id === id);
    if (!item || (imagesOnly && item.content_type !== 'image')) return;
    if (!canPreview(item)) return;
    const rows = list.filter(row => (!imagesOnly || row.content_type === 'image') &&
      (row.id === id || (!row.is_sensitive && !isSensitiveEntry(row.tags))));
    const ids = rows.map(row => row.id);
    void open(ids, rows.filter(row => row.content_type === 'image').map(row => row.id), ids.indexOf(id));
  }, []);
  useEffect(() => {
    if (!enabled) return;
    const keys = (e: KeyboardEvent) => {
      const pin = e.ctrlKey && e.key.toLowerCase() === 't';
      if ((!pin && (e.key !== ' ' || e.ctrlKey)) || e.isComposing || e.repeat || e.defaultPrevented ||
        e.altKey || e.shiftKey || e.metaKey || viewerOpen()) return;
      const target = e.target instanceof HTMLElement ? e.target : document.body;
      if (target.isContentEditable || target.closest('button,input,textarea,select,a,dialog,[role="dialog"],[role="menu"],.group-editor-shade,.sidebar')) return;
      const id = selected ?? Number(target.closest<HTMLElement>('[data-preview-id]')?.dataset.previewId);
      const row = latest.current.find(item => item.id === id);
      if (!row || (pin && row.content_type !== 'image')) return;
      e.preventDefault();
      if (!canPreview(row)) {
        window.dispatchEvent(new CustomEvent('app-error', { detail: '请先显示敏感内容' }));
      } else if (pin) void pinPicture(row.id).catch(() => {});
      else preview(row.id);
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  }, [enabled, selected, preview]);
  return useCallback((id: number) => preview(id, true), [preview]);
}
