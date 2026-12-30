// SPDX-License-Identifier: GPL-3.0-or-later
import { forwardRef, useCallback, useEffect, useRef, useState } from 'react';
import type { CSSProperties, InputHTMLAttributes } from 'react';

export type MarqueeInputProps = InputHTMLAttributes<HTMLInputElement>;

// An <input> whose placeholder marquees (scrolls horizontally) when the
// placeholder text overflows the input's content box. Drop-in for <input>:
// forward value/onChange/onFocus/etc. exactly as before, plus `placeholder`.
//
// Layout note: the wrapper is `display: flex` so existing `.foo input { flex: 1 }`
// rules continue to drive the input's width inside the wrapper. The wrapper
// itself is `flex: 1` so it fills the slot when used as a flex child (e.g.
// inside `.search-box`); in block-parent contexts `flex` is ignored and the
// wrapper fills via the default block auto-width.
export const MarqueeInput = forwardRef<HTMLInputElement, MarqueeInputProps>(
  function MarqueeInput({ placeholder = '', value, style, ...rest }, forwardedRef) {
    const inputRef = useRef<HTMLInputElement>(null);
    const trackRef = useRef<HTMLDivElement>(null);
    const measureRef = useRef<HTMLSpanElement>(null);

    const [pad, setPad] = useState<{ left: number; right: number } | null>(null);
    const [fontCss, setFontCss] = useState<string>('');
    const [distance, setDistance] = useState(0);

    // Merge internal inputRef and the parent's forwardedRef via a callback ref
    // so both stay in sync whenever the underlying <input> mounts, unmounts,
    // or is remounted (key change, conditional render). useImperativeHandle
    // with empty deps would capture the node once and silently return a stale
    // detached node after any remount, breaking callers like the `/` shortcut
    // that call `.focus()` on the forwarded ref.
    const setInputRef = useCallback((el: HTMLInputElement | null) => {
      inputRef.current = el;
      if (typeof forwardedRef === 'function') {
        forwardedRef(el);
      } else if (forwardedRef) {
        (forwardedRef as React.MutableRefObject<HTMLInputElement | null>).current = el;
      }
    }, [forwardedRef]);

    // Read the input's computed padding + font once after mount. Stable per
    // call site (driven by the input's className / inline style), so a single
    // read is sufficient.
    useEffect(() => {
      const el = inputRef.current;
      if (!el) return;
      const cs = getComputedStyle(el);
      setPad({
        left: parseFloat(cs.paddingLeft) || 0,
        right: parseFloat(cs.paddingRight) || 0,
      });
      setFontCss(cs.font);
    }, []);

    const isEmpty = !value;

    // Measure how far the placeholder overflows the input's content box.
    // We can't read scrollWidth on the visible span directly because the
    // flex track would clamp it, so we use a hidden measuring span positioned
    // off-screen with whiteSpace: nowrap and read getBoundingClientRect.width.
    useEffect(() => {
      if (!isEmpty || !pad) {
        setDistance(0);
        return;
      }
      const track = trackRef.current;
      const measure = measureRef.current;
      if (!track || !measure) return;

      const run = () => {
        const textWidth = measure.getBoundingClientRect().width;
        const dist = Math.max(0, Math.ceil(textWidth - track.clientWidth));
        setDistance(dist);
      };

      const id = window.setTimeout(run, 0);
      const ro = new ResizeObserver(run);
      ro.observe(track);
      return () => {
        window.clearTimeout(id);
        ro.disconnect();
      };
    }, [isEmpty, pad, fontCss]);

    return (
      <div className="marquee-input" style={{ position: 'relative', display: 'flex', flex: 1, minWidth: 0 }}>
        <input
          ref={setInputRef}
          {...rest}
          value={value}
          placeholder=""
          style={style}
        />
        {placeholder !== '' && isEmpty && pad && (
          <div
            ref={trackRef}
            aria-hidden
            style={{
              position: 'absolute',
              left: pad.left,
              right: pad.right,
              top: 0,
              bottom: 0,
              overflow: 'hidden',
              pointerEvents: 'none',
              display: 'flex',
              alignItems: 'center',
            }}
          >
            <span
              aria-hidden
              ref={measureRef}
              style={{
                position: 'absolute',
                visibility: 'hidden',
                left: -9999,
                top: -9999,
                whiteSpace: 'nowrap',
                font: fontCss || undefined,
                pointerEvents: 'none',
              }}
            >
              {placeholder}
            </span>
            <span
              className={distance > 0 ? 'placeholder-marquee' : undefined}
              style={{
                color: 'var(--text-3)',
                whiteSpace: 'nowrap',
                display: 'inline-block',
                flexShrink: 0,
                font: fontCss || undefined,
                '--placeholder-distance': `${distance}px`,
              } as CSSProperties}
            >
              {placeholder}
            </span>
          </div>
        )}
      </div>
    );
  }
);
