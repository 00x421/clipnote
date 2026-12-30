// SPDX-License-Identifier: GPL-3.0-or-later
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
      onSelect: select, onUpdateTags: update, onPreviewImage: noop, onToggleExpand: noop, onToggleReveal: noop,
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

it('routes card expansion and large image preview to separate actions', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const expand = vi.fn(), preview = vi.fn(), select = vi.fn(), update = vi.fn(), noop = vi.fn();
  try {
    await act(async () => root.render(createElement(ClipItem, {
      entry: { id: 7, content: 'data:image/png;base64,AA==', preview: 'demo', content_type: 'image', tags: [],
        timestamp: Date.now(), content_hash: 7, source_app: 'fixture', is_pinned: false, use_count: 0 },
      isExpanded: false, isSelected: false, isFocused: false, isMasked: false, isRevealed: false,
      showActions: true, expandedDetail: null, formatted: false, imageDims: null,
      onSelect: select, onUpdateTags: update, onPreviewImage: preview, onToggleExpand: expand, onToggleReveal: noop,
      onImageLoad: noop, onToggleFormat: noop, onPrefetch: noop,
    })));

    act(() => host.querySelector<HTMLButtonElement>('[title="展开图片"]')!.click());
    expect(expand).toHaveBeenCalledExactlyOnceWith(7);
    expect(preview).not.toHaveBeenCalled();
    act(() => host.querySelector<HTMLButtonElement>('[title="预览大图"]')!.click());
    expect(preview).toHaveBeenCalledExactlyOnceWith(7);
    expect(expand).toHaveBeenCalledTimes(1);
    expect(select).not.toHaveBeenCalled();
  } finally {
    act(() => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
