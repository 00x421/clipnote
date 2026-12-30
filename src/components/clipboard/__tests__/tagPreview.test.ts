// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import TagManager from '../../TagManager';
import { getEntriesByTag } from '../../../hooks/useApi';
import type { ClipboardEntry } from '../../../types';

vi.mock('../../../store/AppContext', () => ({
  useAppState: () => ({
    state: { sidebarCollapsed: { tags: false }, settings: { privacy_prefix_visible: 2, privacy_suffix_visible: 2 } },
    dispatch: vi.fn(),
  }),
}));
vi.mock('../TagRow', () => ({ refreshTagColors: vi.fn() }));
vi.mock('../../../hooks/useApi', () => ({
  getEntriesByTag: vi.fn(),
  getAllTags: async () => [['工作', 1], ['项目', 1]],
  getTagColors: async () => ({}),
}));

it('masks tagged history and ignores a previous selection resolving late', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  const row = {
    id: 1, content: 'ABprivateYZ', preview: 'ABprivateYZ', content_type: 'text',
    source_app: 'fixture', timestamp: Date.now(), content_hash: 1, tags: ['项目'],
    is_pinned: false, is_sensitive: true, use_count: 0,
  };
  let finish!: (rows: ClipboardEntry[]) => void;
  vi.mocked(getEntriesByTag)
    .mockReturnValueOnce(new Promise(resolve => { finish = resolve; }))
    .mockResolvedValueOnce([row]);
  try {
    await act(async () => root.render(createElement(TagManager, { entries: [] })));
    const tags = host.querySelectorAll<HTMLElement>('.group-item');
    await act(async () => tags[0].click());
    await act(async () => tags[1].click());
    await act(async () => finish([{ ...row, preview: 'old result', is_sensitive: false }]));
    expect(host.querySelector('.clip-card-preview')?.textContent).toBe('AB...YZ');
    expect(host.textContent).not.toContain('private');
  } finally {
    act(() => root.unmount());
    vi.unstubAllGlobals();
  }
});
