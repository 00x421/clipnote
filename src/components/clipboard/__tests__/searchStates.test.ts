// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import ClipboardList from '../../ClipboardList';

vi.mock('react-virtuoso', () => ({ Virtuoso: () => '历史列表' }));

it('keeps the same list mounted across search, no matches and clearing the query', () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  const row = {
    id: 1, content: 'fixture', preview: 'fixture', content_type: 'text',
    source_app: 'fixture', timestamp: Date.now(), content_hash: 1,
    tags: [], is_pinned: false, use_count: 0,
  };
  function show(isSearching: boolean, hasActiveFilter: boolean) {
    act(() => root.render(createElement(ClipboardList, {
      isSearching, hasActiveFilter, items: hasActiveFilter ? [] : [row],
      selectedIds: new Set<number>(), onSelect: vi.fn(),
    })));
    return host.textContent;
  }
  try {
    expect(show(false, false)).toContain('历史列表');
    expect(show(true, true)).toContain('正在搜索');
    expect(show(false, true)).toContain('没有匹配');
    expect(show(false, false)).toContain('历史列表');
  } finally {
    act(() => root.unmount());
    vi.unstubAllGlobals();
  }
});
