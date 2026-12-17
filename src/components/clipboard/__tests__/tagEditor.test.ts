// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ClipItem } from '../ClipItem';

vi.mock('../../../hooks/useApi', () => ({ getTagColors: async () => ({}) }));
vi.mock('../../AppIcon', () => ({ default: () => null }));

it('adds tags from the toolbar without selecting the row or submitting during IME composition', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const update = vi.fn();
  const select = vi.fn();
  const noop = vi.fn();
  try {
    await act(async () => root.render(createElement(ClipItem, {
      entry: { id: 7, content: 'demo', preview: 'demo', content_type: 'text', tags: [],
        timestamp: Date.now(), content_hash: 7, source_app: 'fixture', is_pinned: false, use_count: 0 },
      isExpanded: false, isSelected: false, isFocused: false, isMasked: false, isRevealed: false,
      showActions: true, expandedDetail: null, formatted: false, imageDims: null,
      onSelect: select, onUpdateTags: update, onToggleExpand: noop, onToggleReveal: noop,
      onImageLoad: noop, onToggleFormat: noop, onPrefetch: noop,
    })));
    expect(host.querySelector('.tag-row')).toBeNull();
    for (const key of ['Escape', 'Enter']) {
      await act(async () => host.querySelector<HTMLButtonElement>('[title="添加标签"]')!.click());
      const input = host.querySelector('input')!;
      expect(document.activeElement).toBe(input);
      act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, ' 工作 ');
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      act(() => {
        input.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key: 'Enter', isComposing: true }));
      });
      expect(update).not.toHaveBeenCalled();
      act(() => { input.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key })); });
      expect(host.querySelector('input')).toBeNull();
    }
    expect(update).toHaveBeenCalledExactlyOnceWith(7, ['工作']);
    expect(select).not.toHaveBeenCalled();
  } finally {
    act(() => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
