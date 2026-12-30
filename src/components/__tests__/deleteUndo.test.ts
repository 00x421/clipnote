// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { DeleteUndo } from '../DeleteUndo';
import { restoreTrash } from '../../hooks/useApi';

vi.mock('../../hooks/useApi', () => ({ restoreTrash: vi.fn(async (ids: number[]) => ids.length) }));
let root: Root;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.useFakeTimers();
  root = createRoot(document.body.appendChild(document.createElement('div')));
  act(() => root.render(createElement(DeleteUndo)));
});
afterEach(() => {
  act(() => root.unmount());
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});
function deleted(...ids: number[]) {
  act(() => { window.dispatchEvent(new CustomEvent('trash-undo', { detail: ids })); });
}
function undo(target: HTMLElement) {
  target.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, ctrlKey: true, key: 'z' }));
}

it('merges deletes, restarts the deadline and leaves input undo alone', async () => {
  deleted(1);
  act(() => { vi.advanceTimersByTime(4100); });
  deleted(2, 3);
  act(() => { vi.advanceTimersByTime(1100); });
  expect(document.body.textContent).toContain('已删除 3 条');
  undo(document.body.appendChild(document.createElement('input')));
  expect(restoreTrash).not.toHaveBeenCalled();
  await act(async () => { undo(document.body); });
  expect(restoreTrash).toHaveBeenCalledExactlyOnceWith([1, 2, 3]);
  expect(document.querySelector('button')).toBeNull();
});

it('pauses while hovered and expires after five active seconds', () => {
  deleted(4);
  const bar = document.querySelector('[role=status]')!;
  act(() => { vi.advanceTimersByTime(3000); });
  act(() => { bar.dispatchEvent(new MouseEvent('mouseover', { bubbles: true })); });
  act(() => { vi.advanceTimersByTime(10000); });
  expect(document.body.contains(bar)).toBe(true);
  act(() => { bar.dispatchEvent(new MouseEvent('mouseout', { bubbles: true })); });
  act(() => { vi.advanceTimersByTime(2000); });
  expect(document.body.contains(bar)).toBe(false);
  undo(document.body);
  expect(restoreTrash).not.toHaveBeenCalled();
});
