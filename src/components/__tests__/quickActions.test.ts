// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useImageViewer, viewerOpen } from '../../hooks/useImageViewer';
import { ensureImageViewer, pinPicture, dragPaths } from '../../hooks/useApi';
import { startDrag } from '@crabnebula/tauri-plugin-drag';
import { fileGesture } from '../../utils/nativeDrag';
import type { ClipboardEntry } from '../../types';

const sent = vi.fn();
let message: (e: { data: unknown }) => void;
vi.mock('../../hooks/useApi', () => ({
  ensureImageViewer: vi.fn(async () => true),
  pinPicture: vi.fn(async () => {}),
  dragPaths: vi.fn(async () => ['a.png', 'b.png']),
  previewFiles: vi.fn(),
}));
vi.mock('@crabnebula/tauri-plugin-drag', () => ({ startDrag: vi.fn(async () => {}) }));
vi.mock('@tauri-apps/api/window', () => ({
  currentMonitor: async () => null,
  getCurrentWindow: () => ({ setFocus: vi.fn() }),
}));
const rows = [1,2,3,4].map(id => ({
  id, content_type: id === 1 ? 'text' : 'image', tags: id === 4 ? ['password'] : [], is_sensitive: id === 3,
} as ClipboardEntry));
function Fixture({ id }: { id: number }) {
  useImageViewer(rows, id);
  return createElement('input');
}
function key(target: HTMLElement, key: string, options: KeyboardEventInit = {}) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options });
  target.dispatchEvent(event);
  return event.defaultPrevented;
}
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('BroadcastChannel', class {
    postMessage = sent;
    set onmessage(fn: typeof message) { message = fn; }
  });
  root = createRoot(document.body.appendChild(document.createElement('div')));
});
afterEach(() => {
  if (viewerOpen()) message({ data: 'closed' });
  act(() => root.unmount());
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

it('reserves input, IME and repeat keys, then previews only unmasked records', async () => {
  act(() => root.render(createElement(Fixture, { id: 1 })));
  expect(key(document.querySelector('input')!, ' ')).toBe(false);
  expect(key(document.body, ' ', { isComposing: true })).toBe(false);
  expect(key(document.body, ' ', { repeat: true })).toBe(false);
  expect(ensureImageViewer).not.toHaveBeenCalled();
  await act(async () => { expect(key(document.body, ' ')).toBe(true); });
  expect(sent).toHaveBeenCalledWith(expect.objectContaining({ ids: [1,2], images: [2], index: 0 }));
});

it('only pins an explicitly visible image', () => {
  for (const id of [1,3,4,2]) {
    act(() => root.render(createElement(Fixture, { id })));
    key(document.body, 't', { ctrlKey: true });
  }
  expect(pinPicture).toHaveBeenCalledExactlyOnceWith(2);
});

it('starts one native copy after six pixels and preserves a short click', async () => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    fillRect: vi.fn(), fillText: vi.fn(),
  } as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue('data:image/png;base64,test');
  const el = document.createElement('div');
  el.setPointerCapture = vi.fn();
  fileGesture({ pointerType: 'mouse', pointerId: 5, currentTarget: el, target: el,
    button: 0, clientX: 0, clientY: 0, stopPropagation: vi.fn() } as unknown as React.PointerEvent<HTMLElement>, () => [2,3]);
  function move(x: number) {
    el.dispatchEvent(Object.assign(new MouseEvent('pointermove', {clientX: x}), {pointerId: 5}));
  }
  move(5);
  expect(dragPaths).not.toHaveBeenCalled();
  move(6);
  move(8);
  await Promise.resolve();
  expect(dragPaths).toHaveBeenCalledExactlyOnceWith([2,3]);
  expect(startDrag).toHaveBeenCalledWith(expect.objectContaining({ item: ['a.png','b.png'], mode: 'copy' }));
});
