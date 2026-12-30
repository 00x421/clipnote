// SPDX-License-Identifier: GPL-3.0-or-later
import type { ClipboardEntry } from '../../types';

// Share a pending hover request with expand. Completed prefetches are single-use.
export function createDetailLoader(fetchDetail: (id: number) => Promise<ClipboardEntry>) {
  const cache = new Map<number, Promise<ClipboardEntry>>();
  return (id: number, consume = true) => {
    let request = cache.get(id);
    if (!request) {
      request = fetchDetail(id);
      if (cache.size >= 10) cache.delete(cache.keys().next().value!);
      cache.set(id, request);
    }
    const evict = () => {
      if (cache.get(id) === request) cache.delete(id);
    };
    // A rejected prefetch should never prevent a later retry.
    void request.then(consume ? evict : undefined, evict);
    return request;
  };
}
