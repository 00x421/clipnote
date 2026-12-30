// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, it, expect } from 'vitest';
import type { ClipboardEntry, Settings } from '../../types';
import { appReducer, initialState } from '../AppContext';

// Deep clone initialState for each test to prevent mutation pollution
const freshState = (): typeof initialState => JSON.parse(JSON.stringify(initialState));

const makeEntry = (overrides: Partial<ClipboardEntry> = {}): ClipboardEntry => ({
  id: 1,
  content: 'hello',
  content_type: 'text',
  source_app: 'test',
  preview: 'hello',
  timestamp: Date.now(),
  content_hash: 0,
  is_pinned: false,
  is_sensitive: false,
  tags: [],
  use_count: 0,
  ...overrides,
});

describe('appReducer', () => {
  it('patches link metadata without replacing local edits or restoring removed records', () => {
    const state = { ...freshState(), clipboardHistory: [makeEntry({ is_pinned: true }), makeEntry({ id: 2 })] };
    const payload = { id: 1, link_title: 'Title', favicon_url: 'icon' };
    const next = appReducer(state, { type: 'UPDATE_LINK_METADATA', payload });
    expect(next.clipboardHistory[0]).toMatchObject({ ...payload, is_pinned: true });
    expect(next.clipboardHistory[1]).toBe(state.clipboardHistory[1]);
    expect(appReducer(freshState(), { type: 'UPDATE_LINK_METADATA', payload }).clipboardHistory).toEqual([]);
  });

  it('SET_TAB', () => {
    const next = appReducer(freshState(), { type: 'SET_TAB', payload: 'settings' });
    expect(next.activeTab).toBe('settings');
  });

  it('SET_CLIPBOARD_HISTORY replaces all entries', () => {
    const entries = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    const next = appReducer(freshState(), { type: 'SET_CLIPBOARD_HISTORY', payload: entries });
    expect(next.clipboardHistory).toEqual(entries);
  });

  it('ADD_CLIPBOARD_ENTRY prepends and deduplicates', () => {
    const existing = [makeEntry({ id: 1, content: 'old' })];
    let state = appReducer(freshState(), { type: 'SET_CLIPBOARD_HISTORY', payload: existing });

    // New entry
    state = appReducer(state, { type: 'ADD_CLIPBOARD_ENTRY', payload: makeEntry({ id: 2, content: 'new' }) });
    expect(state.clipboardHistory[0].id).toBe(2);
    expect(state.clipboardHistory).toHaveLength(2);

    // Duplicate id — should replace, not add
    state = appReducer(state, { type: 'ADD_CLIPBOARD_ENTRY', payload: makeEntry({ id: 1, content: 'updated' }) });
    expect(state.clipboardHistory).toHaveLength(2);
    expect(state.clipboardHistory.find(e => e.id === 1)!.content).toBe('updated');
    expect(state.clipboardHistory[0].id).toBe(1); // moved to front
  });

  it('APPEND_CLIPBOARD_HISTORY deduplicates by id', () => {
    const existing = [makeEntry({ id: 1 }), makeEntry({ id: 2 })];
    let state = appReducer(freshState(), { type: 'SET_CLIPBOARD_HISTORY', payload: existing });

    state = appReducer(state, {
      type: 'APPEND_CLIPBOARD_HISTORY',
      payload: [makeEntry({ id: 2 }), makeEntry({ id: 3 })],
    });
    expect(state.clipboardHistory).toHaveLength(3);
    expect(state.clipboardHistory.map(e => e.id)).toEqual([1, 2, 3]);
  });

  it('DELETE_CLIPBOARD_ENTRY removes single entry', () => {
    let state = appReducer(freshState(), {
      type: 'SET_CLIPBOARD_HISTORY',
      payload: [makeEntry({ id: 1 }), makeEntry({ id: 2 })],
    });
    state = appReducer(state, { type: 'DELETE_CLIPBOARD_ENTRY', payload: 1 });
    expect(state.clipboardHistory.map(e => e.id)).toEqual([2]);
  });

  it('DELETE_CLIPBOARD_ENTRIES removes multiple', () => {
    let state = appReducer(freshState(), {
      type: 'SET_CLIPBOARD_HISTORY',
      payload: [makeEntry({ id: 1 }), makeEntry({ id: 2 }), makeEntry({ id: 3 })],
    });
    state = appReducer(state, { type: 'DELETE_CLIPBOARD_ENTRIES', payload: [1, 3] });
    expect(state.clipboardHistory.map(e => e.id)).toEqual([2]);
  });

  it('UPDATE_CLIPBOARD_ENTRY updates by id', () => {
    let state = appReducer(freshState(), {
      type: 'SET_CLIPBOARD_HISTORY',
      payload: [makeEntry({ id: 1, content: 'old' }), makeEntry({ id: 2 })],
    });
    state = appReducer(state, { type: 'UPDATE_CLIPBOARD_ENTRY', payload: makeEntry({ id: 1, content: 'new', is_pinned: true }) });
    expect(state.clipboardHistory.find(e => e.id === 1)!.content).toBe('new');
    expect(state.clipboardHistory.find(e => e.id === 1)!.is_pinned).toBe(true);
    expect(state.clipboardHistory).toHaveLength(2);
  });

  it('SET_SETTING parses bool keys', () => {
    const next = appReducer(freshState(), { type: 'SET_SETTING', payload: { key: 'autostart', value: 'false' } });
    expect(next.settings.autostart).toBe(false);

    const next2 = appReducer(next, { type: 'SET_SETTING', payload: { key: 'deduplicate', value: 'true' } });
    expect(next2.settings.deduplicate).toBe(true);
  });

  it('SET_SETTING parses number keys', () => {
    const next = appReducer(freshState(), { type: 'SET_SETTING', payload: { key: 'retention_days', value: '7' } });
    expect(next.settings.retention_days).toBe(7);

    const next2 = appReducer(next, { type: 'SET_SETTING', payload: { key: 'max_history', value: '500' } });
    expect(next2.settings.max_history).toBe(500);
  });

  it('SET_SETTING treats unknown keys as string', () => {
    const next = appReducer(freshState(), { type: 'SET_SETTING', payload: { key: 'hotkey', value: 'Ctrl+V' } });
    expect(next.settings.hotkey).toBe('Ctrl+V');
  });

  it('SET_WINDOW_MODE', () => {
    const next = appReducer(freshState(), { type: 'SET_WINDOW_MODE', payload: 'snap' });
    expect(next.windowMode).toBe('snap');
  });

  it('SET_SETTINGS replaces entire settings object', () => {
    const s = freshState();
    const custom: Settings = { ...s.settings, theme: 'dark', hotkey: 'Ctrl+Shift+V' };
    const next = appReducer(s, { type: 'SET_SETTINGS', payload: custom });
    expect(next.settings.theme).toBe('dark');
    expect(next.settings.hotkey).toBe('Ctrl+Shift+V');
  });

  it('SET_SEARCH_QUERY', () => {
    const next = appReducer(freshState(), { type: 'SET_SEARCH_QUERY', payload: 'test' });
    expect(next.searchQuery).toBe('test');
  });

  it('SET_CONTENT_TYPE_FILTER', () => {
    const next = appReducer(freshState(), { type: 'SET_CONTENT_TYPE_FILTER', payload: 'image' });
    expect(next.contentTypeFilter).toBe('image');
  });

  it('SET_LOADING', () => {
    const next = appReducer(freshState(), { type: 'SET_LOADING', payload: false });
    expect(next.isLoading).toBe(false);
  });

  it('returns same state for unknown action type', () => {
    const state = freshState();
    // @ts-expect-error testing unknown action
    const next = appReducer(state, { type: 'UNKNOWN' });
    expect(next).toBe(state);
  });
});
