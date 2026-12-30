// SPDX-License-Identifier: GPL-3.0-or-later
import { useLayoutEffect, useState, type CSSProperties, type ReactNode, type RefObject } from 'react';

const CARD_WIDTH = 220;
const GAP = 8;
const STEP = CARD_WIDTH + GAP;
const DIVIDER = 9 + GAP; // 1px line with 4px margins
const BUFFER = 3;

export function centerCard(el: HTMLDivElement, index: number, pinned: number) {
  const extra = pinned > 0 && index >= pinned ? DIVIDER : 0;
  el.scrollLeft = 12 + index * STEP + extra + (CARD_WIDTH - el.clientWidth) / 2;
}

interface Props<T> {
  memory?: { left: number };
  listRef: RefObject<HTMLDivElement | null>;
  items: T[];
  pinned: number;
  renderCard: (item: T) => ReactNode;
}

export function HorizontalStrip<T>({ memory, listRef, items, pinned, renderCard }: Props<T>) {
  const [range, setRange] = useState({ first: 0, count: 12 });
  useLayoutEffect(() => {
    const el = listRef.current!;
    if (memory) el.scrollLeft = memory.left;
    function measure() {
      if (memory && el.clientWidth) memory.left = el.scrollLeft;
      const first = Math.max(0, Math.floor(el.scrollLeft / STEP) - BUFFER);
      const count = Math.ceil(el.clientWidth / STEP) + BUFFER * 2 + 1;
      setRange(prev => prev.first === first && prev.count === count ? prev : { first, count });
    }
    function wheel(e: WheelEvent) {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        el.scrollLeft += e.deltaY;
        e.preventDefault();
      }
    }
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    el.addEventListener('scroll', measure);
    el.addEventListener('wheel', wheel, { passive: false });
    return () => {
      observer.disconnect();
      el.removeEventListener('scroll', measure);
      el.removeEventListener('wheel', wheel);
    };
  }, [listRef, memory]);

  const first = Math.min(range.first, Math.max(0, items.length - range.count));
  const end = Math.min(items.length, first + range.count);
  const split = pinned > 0 && pinned < items.length;
  const before = first * STEP + (split && pinned < first ? DIVIDER : 0);
  const after = (items.length - end) * STEP + (split && pinned > end ? DIVIDER : 0);
  return (
    <div className="snap-h-list" ref={listRef} style={{ gap: GAP, '--snap-card-width': CARD_WIDTH + 'px' } as CSSProperties}>
      {before > 0 && <div aria-hidden style={{ flex: '0 0 ' + (before - GAP) + 'px' }} />}
      {items.slice(first, Math.min(end, pinned)).map(renderCard)}
      {split && first <= pinned && end >= pinned && <div className="snap-h-divider" aria-hidden />}
      {items.slice(Math.max(first, pinned), end).map(renderCard)}
      {after > 0 && <div aria-hidden style={{ flex: '0 0 ' + (after - GAP) + 'px' }} />}
    </div>
  );
}
