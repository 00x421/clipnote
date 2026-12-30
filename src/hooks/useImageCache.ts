// SPDX-License-Identifier: GPL-3.0-or-later
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState, useSyncExternalStore } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import type { ClipboardEntry } from '../types';
import { imagePreview, setWebviewIdle } from './useApi';

interface Preview { blob: Blob; width: number; height: number }
interface Source { src: string; width?: number; height?: number }
const limit = 8 * 1024 * 1024;
const cache = new Map<string, Preview>();
let bytes = 0;
let idle = false;
const listeners = new Set<() => void>();
function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}
const getIdle = () => idle;

function setIdle(value: boolean) {
  if (idle === value) return;
  idle = value;
  if (idle) {
    cache.clear();
    bytes = 0;
  }
  for (const notify of listeners) notify();
  void setWebviewIdle(idle).catch(() => { /* optional on older runtimes */ });
}

export function usePreviewLifecycle(mode: string) {
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let generation = 0;
    // WebView2 can keep document.hidden false even after the HWND is hidden.
    // Verify once after the grace period, including on --minimized startup.
    function update() {
      clearTimeout(timer);
      const ticket = ++generation;
      if (!document.hidden && mode !== 'pill') setIdle(false);
      timer = setTimeout(async () => {
        const hidden = mode === 'pill' || document.hidden ||
          !await getCurrentWindow().isVisible().catch(() => true);
        if (ticket === generation) setIdle(hidden);
      }, 15000);
    }
    update();
    const subscriptions = [listen('main-hidden', () => { window.dispatchEvent(new Event('history-hidden')); update(); }), listen('show-main-window', update)];
    document.addEventListener('visibilitychange', update);
    return () => {
      ++generation;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', update);
      subscriptions.forEach(result => { void result.then(stop => stop()); });
    };
  }, [mode]);
}

function remember(key: string, preview: Preview) {
  if (preview.blob.size > limit) return;
  bytes += preview.blob.size;
  cache.set(key, preview);
  while (bytes > limit || cache.size > 64) {
    const oldest = cache.keys().next().value!;
    bytes -= cache.get(oldest)!.blob.size;
    cache.delete(oldest);
  }
}

type Receive = (preview?: Preview) => void;
interface Job { id: number; expanded: boolean; receivers: Set<Receive> }
const queue = new Map<string, Job>();
let busy = false;

// Keep only mounted rows in the queue while scrolling. Allow a single native
// decode at a time and serve explicit expansions before speculative previews.
async function pump() {
  if (busy || idle) return;
  busy = true;
  try {
    while (!idle && queue.size) {
      const [key, job] = [...queue].find(([, task]) => task.expanded) ?? queue.entries().next().value!;
      let preview: Preview | undefined;
      try {
        const data = await imagePreview(job.id, job.expanded);
        if (data.byteLength > 8) {
          const view = new DataView(data);
          preview = {
            width: view.getUint32(0, true), height: view.getUint32(4, true),
            blob: new Blob([new Uint8Array(data, 8)], { type: 'image/png' }),
          };
        }
      } catch { /* asset fallback */ }
      if (queue.get(key) !== job) continue;
      queue.delete(key);
      if (!idle && job.receivers.size) {
        if (preview) remember(key, preview);
        job.receivers.forEach(fn => fn(preview));
      }
    }
  } finally {
    busy = false;
  }
}

function request(key: string, id: number, expanded: boolean, receive: Receive) {
  const cached = cache.get(key);
  if (cached) {
    cache.delete(key);
    cache.set(key, cached);
    receive(cached);
    return;
  }
  let job = queue.get(key);
  if (!job) {
    job = { id, expanded, receivers: new Set() };
    queue.set(key, job);
  }
  job.receivers.add(receive);
  void pump();
  return () => {
    job.receivers.delete(receive);
    if (!job.receivers.size && queue.get(key) === job) queue.delete(key);
  };
}

export function useImageSource(entry: ClipboardEntry, enabled: boolean, expanded = false): Source | null {
  const sleeping = useSyncExternalStore(subscribe, getIdle);
  const path = enabled && !sleeping ? entry.content : '';
  const native = entry.content_type === 'image' && /\.png$/i.test(path) && !path.startsWith('data:');
  const key = native ? JSON.stringify([entry.id, entry.content_hash, path, expanded]) : '';
  const [source, setSource] = useState<(Source & { key: string }) | null>(null);
  useEffect(() => {
    if (!key) { setSource(null); return; }
    let url: string | undefined;
    const cancel = request(key, entry.id, expanded, preview => {
      if (!preview) { setSource({ key, src: convertFileSrc(path) }); return; }
      url = URL.createObjectURL(preview.blob);
      setSource({ key, src: url, width: preview.width, height: preview.height });
    });
    return () => {
      cancel?.();
      if (url) URL.revokeObjectURL(url);
    };
  }, [entry.id, key, path, expanded]);
  if (!path) return null;
  if (native) return source?.key === key ? source : null;
  return { src: path.startsWith('data:') ? path : convertFileSrc(path) };
}
