// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { useSnapMode } from '../useSnapMode';
import * as api from '../useApi';

const listeners = new Map<string, () => void>();
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, callback: () => void) => {
    listeners.set(name, callback);
    return () => listeners.delete(name);
  },
}));
vi.mock('../../store/AppContext', () => ({
  useAppState: () => ({ state: { windowMode: 'normal', settings: { snap_edge: 'top' } } }),
}));
vi.mock('../useApi', () => ({
  snapEnter: vi.fn(),
  snapRestore: vi.fn().mockResolvedValue(undefined),
  setWindowPinned: vi.fn().mockResolvedValue(undefined),
  snapReveal: vi.fn().mockResolvedValue(undefined),
}));

it('drains a tray request received before snapEnter resolves and restores the pin once', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('requestAnimationFrame', vi.fn());
  const dispatch = vi.fn();
  const root = createRoot(document.createElement('div'));
  let finish!: () => void;
  vi.mocked(api.snapEnter).mockReturnValueOnce(new Promise<void>(resolve => { finish = resolve; }));
  function Controller() {
    const [windowPinned, setWindowPinned] = useState(true);
    useSnapMode({ windowPinned, setWindowPinned, dispatch });
    return null;
  }
  try {
    await act(async () => root.render(createElement(Controller)));
    await act(async () => listeners.get('snap-toggle')!());
    expect(api.snapEnter).toHaveBeenCalledWith('top');
    listeners.get('show-main-window')!();
    listeners.get('show-main-window')!();
    expect(api.snapRestore).not.toHaveBeenCalled();
    await act(async () => finish());
    expect(api.snapRestore).toHaveBeenCalledOnce();
    expect(dispatch).toHaveBeenLastCalledWith({ type: 'SET_WINDOW_MODE', payload: 'normal' });
    expect(vi.mocked(api.setWindowPinned).mock.calls).toEqual([[false], [true]]);
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
