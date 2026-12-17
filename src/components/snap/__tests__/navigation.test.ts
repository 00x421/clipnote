// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import SnapPanel from '../../SnapPanel';
import { useHistoryView } from '../../../hooks/useHistoryView';
import * as api from '../../../hooks/useApi';
import type { ClipboardEntry } from '../../../types';

vi.mock('../../AppIcon', () => ({ default: () => null }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ hide: vi.fn() }) }));
const historyState = {
  activeTab: 'history', windowMode: 'normal', searchQuery: '',
  contentTypeFilter: '', sourceAppFilter: '', clipboardHistory: [] as ClipboardEntry[],
};
vi.mock('../../../store/AppContext', () => ({ useAppState: () => ({ state: historyState }) }));

let root: Root;
const paste = vi.fn();
const copy = vi.fn();
const remove = vi.fn();
const collapse = vi.fn();
const entry = (id: number, pinned = false): ClipboardEntry => ({
  id, content: String(id), preview: String(id), content_type: 'text',
  source_app: 'fixture', timestamp: id, content_hash: id, tags: [], is_pinned: pinned, use_count: 0,
});

function render(items: ClipboardEntry[], collapsed = false, edge: 'top' | 'right' = 'top') {
  act(() => root.render(createElement(SnapPanel, {
    items, edge, collapsed, onPaste: paste, onDelete: remove, onCollapse: collapse,
    onCopy: copy, onTogglePin: vi.fn(), onExitSnap: vi.fn(),
  })));
}

function key(key: string, target: EventTarget = document.body, options: KeyboardEventInit = {}) {
  act(() => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options }));
  });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} unobserve() {} });
  HTMLElement.prototype.scrollIntoView = vi.fn();
  root = createRoot(document.body.appendChild(document.createElement('div')));
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  act(() => root.unmount());
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it('bounds the horizontal strip and renders the last record after a long scroll', () => {
  render(Array.from({ length: 10000 }, (_, index) => entry(index + 1, index === 0)));
  const strip = document.querySelector<HTMLElement>('.snap-h-list')!;
  expect(strip.querySelectorAll('.snap-card').length).toBeLessThan(20);
  act(() => {
    strip.scrollLeft = 228 * 9999;
    strip.dispatchEvent(new Event('scroll'));
  });
  expect(strip.querySelector('[data-snap-card-id="10000"]')).not.toBeNull();
  expect(strip.querySelector('[data-snap-card-id="1"]')).toBeNull();
});

it('distinguishes failed searches from empty results and retries the same query', async () => {
  vi.useFakeTimers();
  const search = vi.spyOn(api, 'searchHistory')
    .mockRejectedValueOnce(new Error('fixture'))
    .mockResolvedValueOnce([entry(42)]);
  render([]);
  expect(document.body.textContent).toContain('还没有剪贴板记录');
  const input = document.querySelector<HTMLInputElement>('.snap-search-input')!;
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'test');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  expect(document.body.textContent).toContain('正在搜索');
  await act(async () => vi.advanceTimersByTimeAsync(300).then(() => {}));
  const retry = document.querySelector<HTMLButtonElement>('.search-retry')!;
  expect(retry.textContent).toContain('重试');
  act(() => retry.click());
  await act(async () => vi.advanceTimersByTimeAsync(300).then(() => {}));
  expect(search).toHaveBeenCalledTimes(2);
  expect(search.mock.calls[1]).toEqual(search.mock.calls[0]);
  expect(document.querySelector('[data-snap-card-id="42"]')).not.toBeNull();
  key('Escape', input);
  expect(input.value).toBe('');
  expect(collapse).not.toHaveBeenCalled();
  key('Escape', input);
  expect(collapse).toHaveBeenCalledOnce();
});

it.each([['top', 'ArrowRight'], ['right', 'ArrowDown']] as const)(
  '%s follows displayed pins and keeps the same id after an insertion',
  async (edge, next) => {
    render([entry(1), entry(2, true)], false, edge);
    key(next);
    render([entry(3, true), entry(1), entry(2, true)], false, edge);
    key('Enter');
    expect(paste).toHaveBeenCalledExactlyOnceWith(2, false);
    const confirm = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValueOnce(true);
    key('Delete');
    expect(remove).not.toHaveBeenCalled();
    key('Delete', document.body, { repeat: true });
    expect(confirm).toHaveBeenCalledTimes(1);
    await act(async () => { key('Delete'); });
    confirm.mockRestore();
    expect(remove).toHaveBeenCalledExactlyOnceWith(2);
  },
);

it('card Enter pastes once, nested controls and held keys never paste', () => {
  render([entry(1), entry(2)]);
  key('ArrowRight');
  const card = document.querySelector<HTMLElement>('[data-snap-card-id="2"]')!;
  act(() => card.focus());
  key('Enter', card);
  key('Enter', card, { repeat: true });
  key('Enter', card.querySelector('button')!);
  expect(paste).toHaveBeenCalledExactlyOnceWith(2, false);
});

it('empty results still allow search and Escape, collapsed panel ignores shortcuts', () => {
  render([]);
  key('ArrowLeft');
  key('/');
  expect(document.activeElement).toBe(document.querySelector('.snap-search-input'));
  key('Escape', document.activeElement!);
  expect(collapse).toHaveBeenCalledOnce();
  render([entry(1, true)], true);
  key('1', document.body, { altKey: true });
  expect(paste).not.toHaveBeenCalled();
});

it('keeps keyboard selection on the same history record and isolates menu and IME keys', async () => {
  historyState.windowMode = 'normal';
  historyState.clipboardHistory = [entry(4), entry(5)];
  const unused = vi.fn(async () => {});
  const batch = vi.fn(async (ids: number[]) => ids.slice(1));
  let view!: ReturnType<typeof useHistoryView>;
  function History() {
    view = useHistoryView({
      windowPinned: false,
      actions: {
        pasteItem: paste, copyItem: unused, deleteItem: remove, deleteSelected: batch,
        togglePin: unused, updateTags: unused, openItem: unused,
      },
    });
    return null;
  }
  act(() => root.render(createElement(History)));
  key('ArrowDown');
  expect([...view.selectedIds]).toEqual([5]);
  historyState.clipboardHistory = [entry(3, true), entry(4), entry(5)];
  act(() => root.render(createElement(History)));
  key('Enter');
  expect(paste).toHaveBeenCalledExactlyOnceWith(5);
  key('Delete', document.body, { isComposing: true });
  key('Delete', document.body, { repeat: true });
  act(() => view.handleContextMenu(new MouseEvent('contextmenu') as unknown as React.MouseEvent, 5));
  key('Delete');
  expect(remove).not.toHaveBeenCalled();
  act(() => view.closeContextMenu());
  key('a', document.body, { ctrlKey: true });
  const confirm = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValueOnce(true);
  key('Delete');
  expect(batch).not.toHaveBeenCalled();
  expect(confirm).toHaveBeenCalledWith(expect.stringContaining('1 条置顶'));
  await act(async () => { key('Delete'); });
  expect([...view.selectedIds]).toEqual([3]);
});

it('hands the pinned shortcut from history to snap without invoking both handlers', () => {
  const mainPaste = vi.fn(async (_id: number) => {});
  const unused = vi.fn(async () => {});
  historyState.clipboardHistory = [entry(9, true)];
  function Window() {
    useHistoryView({
      windowPinned: false,
      actions: {
        pasteItem: mainPaste, copyItem: unused, deleteItem: unused, deleteSelected: async ids => ids,
        togglePin: unused, updateTags: unused, openItem: unused,
      },
    });
    return historyState.windowMode === 'normal' ? null : createElement(SnapPanel, {
      items: historyState.clipboardHistory, collapsed: false, edge: 'top',
      onPaste: paste, onCopy: unused, onTogglePin: unused, onDelete: unused,
      onExitSnap: unused, onCollapse: collapse,
    });
  }
  act(() => root.render(createElement(Window)));
  key('1', document.body, { altKey: true });
  historyState.windowMode = 'snap';
  act(() => root.render(createElement(Window)));
  key('1', document.body, { altKey: true });
  expect(mainPaste).toHaveBeenCalledExactlyOnceWith(9);
  expect(paste).toHaveBeenCalledExactlyOnceWith(9, false);
});

it('uses only current results without stealing composition or caret keys', async () => {
  vi.useFakeTimers();
  vi.spyOn(api, 'searchHistory').mockResolvedValue([{ ...entry(77), preview: '会议 A+B' }, entry(8)]);
  render([entry(99)]);
  const input = document.querySelector<HTMLInputElement>('.snap-search-input')!;
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'a+b 会议');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  key('f', document.body, { ctrlKey: true });
  expect(document.activeElement).toBe(input);
  input.setSelectionRange(1, 1);
  key('f', input, { ctrlKey: true });
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, input.value.length]);
  key('Enter', input);
  expect(paste).not.toHaveBeenCalled();
  await act(async () => vi.advanceTimersByTimeAsync(300).then(() => {}));
  expect(Array.from(document.querySelectorAll('mark')).map(el => el.textContent)).toEqual(['会议', 'A+B']);
  key('Enter', input, { isComposing: true });
  key('Enter', input, { repeat: true });
  expect(paste).not.toHaveBeenCalled();
  key('Enter', input, { ctrlKey: true });
  expect(copy).toHaveBeenCalledWith(77);
  key('ArrowDown', input);
  key('ArrowRight', input);
  key('Enter', input, { shiftKey: true });
  expect(paste).toHaveBeenCalledWith(77, false, true);
  key('ArrowDown', input);
  key('Enter', input);
  expect(paste).toHaveBeenLastCalledWith(8, false);
});

it('uses the first or selected history result and leaves unrelated inputs alone', async () => {
  vi.useFakeTimers();
  historyState.windowMode = 'normal';
  historyState.searchQuery = '会议';
  const plain = vi.fn();
  const unused = vi.fn(async () => {});
  vi.spyOn(api, 'searchHistory').mockResolvedValue([entry(4), entry(5)]);
  function History() {
    useHistoryView({
      windowPinned: false,
      actions: {
        pasteItem: paste, pasteItemPlain: plain, copyItem: copy, deleteItem: remove,
        deleteSelected: vi.fn(), togglePin: unused, updateTags: unused, openItem: unused,
      },
    });
    return createElement('input', { className: 'history-search-input', defaultValue: '会议' });
  }
  try {
    act(() => root.render(createElement(History)));
    const input = document.querySelector('input')!;
    key('Enter', input);
    expect(paste).not.toHaveBeenCalled();
    await act(async () => vi.advanceTimersByTimeAsync(300).then(() => {}));
    key('Enter', input);
    expect(paste).toHaveBeenCalledExactlyOnceWith(5);
    key('ArrowDown', input);
    key('ArrowDown', input);
    key('Enter', input, { ctrlKey: true });
    expect(copy).toHaveBeenCalledExactlyOnceWith(4);
    key('Enter', input, { shiftKey: true });
    expect(plain).toHaveBeenCalledExactlyOnceWith(4);
    key('Enter', document.body.appendChild(document.createElement('input')));
    expect(paste).toHaveBeenCalledTimes(1);
  } finally {
    historyState.searchQuery = '';
  }
});
