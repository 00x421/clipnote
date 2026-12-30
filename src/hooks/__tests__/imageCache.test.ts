// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ClipboardEntry } from '../../types';
import { useImageSource, usePreviewLifecycle } from '../useImageCache';
import { imagePreview, setWebviewIdle } from '../useApi';

const events = new Map<string, () => void>();
const visible = vi.fn(async () => true);
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ isVisible: visible }) }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, fn: () => void) => {
    events.set(name, fn);
    return () => { if (events.get(name) === fn) events.delete(name); };
  },
}));
vi.mock('../useApi', () => ({
  imagePreview: vi.fn(),
  setWebviewIdle: vi.fn(async () => {}),
}));
vi.mock('@tauri-apps/api/core', () => ({ convertFileSrc: (path: string) => 'asset:' + path }));
const create = vi.fn(() => 'blob:preview');
const revoke = vi.fn();
const entry = (id: number) => ({
  id, content: id + '.png', content_type: 'image', content_hash: id,
} as ClipboardEntry);
function buffer() {
  const result = new ArrayBuffer(10);
  const header = new DataView(result);
  header.setUint32(0, 7680, true);
  header.setUint32(4, 4320, true);
  return result;
}
function ImageView({ id, expanded = false }: { id: number; expanded?: boolean }) {
  const data = useImageSource(entry(id), true, expanded);
  return createElement('span', null, data && [data.src, data.width, data.height].join('/'));
}
function Lifecycle({ collapsed }: { collapsed: boolean }) {
  usePreviewLifecycle(collapsed ? 'pill' : 'normal');
  return createElement(ImageView, { id: 100 });
}
let host: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('URL', { createObjectURL: create, revokeObjectURL: revoke });
  vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  vi.mocked(imagePreview).mockResolvedValue(buffer());
  host = document.createElement('div');
  root = createRoot(host);
});
afterEach(() => {
  act(() => root.unmount());
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it('shares native reads and revokes URLs separately while preserving original dimensions', async () => {
  await act(async () => root.render([1, 2].map(key => createElement(ImageView, { id: 1, key }))));
  expect(imagePreview).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('blob:preview/7680/4320');
  await act(async () => root.render(createElement(ImageView, { id: 1, expanded: true })));
  expect(revoke).toHaveBeenCalledTimes(2);
  expect(imagePreview).toHaveBeenLastCalledWith(1, true);
});

it('drops queued work and ignores late results after a row disappears', async () => {
  let resolve!: (data: ArrayBuffer) => void;
  vi.mocked(imagePreview).mockReturnValueOnce(new Promise(done => { resolve = done; }));
  await act(async () => root.render([10, 11].map(id => createElement(ImageView, { id, key: id }))));
  await act(async () => root.render(null));
  await act(async () => resolve(buffer()));
  expect(imagePreview).toHaveBeenCalledTimes(1);
  expect(create).not.toHaveBeenCalled();
});

it('skips short collapses, releases cached images when idle and reloads on return', async () => {
  const render = (collapsed: boolean) => act(async () => root.render(createElement(Lifecycle, { collapsed })));
  await render(false);
  await render(true);
  await act(async () => vi.advanceTimersByTimeAsync(5000));
  await render(false);
  expect(setWebviewIdle).not.toHaveBeenCalled();
  await render(true);
  await act(async () => vi.advanceTimersByTimeAsync(15000));
  expect(setWebviewIdle).toHaveBeenCalledWith(true);
  expect(host.textContent).toBe('');
  expect(revoke).toHaveBeenCalled();
  await render(false);
  expect(setWebviewIdle).toHaveBeenLastCalledWith(false);
  expect(imagePreview).toHaveBeenCalledTimes(2);
});

it('falls back to the asset protocol for unsupported PNG variants', async () => {
  vi.mocked(imagePreview).mockResolvedValueOnce(new ArrayBuffer(0));
  await act(async () => root.render(createElement(ImageView, { id: 88 })));
  expect(host.textContent).toContain('asset:88.png');
});

it('handles native tray hiding when document visibility stays unchanged', async () => {
  await act(async () => root.render(createElement(Lifecycle, { collapsed: false })));
  await act(async () => vi.advanceTimersByTimeAsync(16000));
  expect(setWebviewIdle).not.toHaveBeenCalled();
  visible.mockResolvedValueOnce(false);
  events.get('main-hidden')!();
  await act(async () => vi.advanceTimersByTimeAsync(15000));
  expect(setWebviewIdle).toHaveBeenCalledWith(true);
  await act(async () => events.get('show-main-window')!());
  expect(setWebviewIdle).toHaveBeenLastCalledWith(false);
});
