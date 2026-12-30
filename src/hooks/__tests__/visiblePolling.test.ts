// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { useVisiblePolling } from '../useVisiblePolling';

it('suspends polling when collapsed or hidden and resumes with one immediate read', async () => {
  vi.useFakeTimers();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  const refresh = vi.fn(async () => {});
  const root = createRoot(document.createElement('div'));
  function Panel({ open }: { open: boolean }) {
    useVisiblePolling(open, refresh, 3000);
    return null;
  }
  const render = (open: boolean) => act(async () => root.render(createElement(Panel, { open })));
  try {
    await render(false);
    await vi.advanceTimersByTimeAsync(9000);
    expect(refresh).not.toHaveBeenCalled();
    await render(true);
    await vi.advanceTimersByTimeAsync(3000);
    expect(refresh).toHaveBeenCalledTimes(2);
    hidden.mockReturnValue(true);
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(9000);
    expect(refresh).toHaveBeenCalledTimes(2);
    hidden.mockReturnValue(false);
    document.dispatchEvent(new Event('visibilitychange'));
    await render(false);
    await vi.advanceTimersByTimeAsync(9000);
    expect(refresh).toHaveBeenCalledTimes(3);
  } finally {
    act(() => root.unmount());
    hidden.mockRestore();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});
