// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from 'react';

interface NumberInputProps {
  /** Current committed setting value. */
  value: number;
  min: number;
  max: number;
  width?: number;
  ariaLabel?: string;
  /** Called with the clamped numeric value (as string) on blur or Enter. */
  onCommit: (value: string) => void;
}

/**
 * Controlled number input that tolerates transient invalid states.
 *
 * The raw text lives in local state, so clearing the field or typing a
 * partial number never snaps the displayed value to 0 mid-edit. On blur or
 * Enter the input is clamped to [min, max] — keep these bounds aligned with
 * the backend's `validate_setting` so committed values are always accepted —
 * and only then forwarded via onCommit.
 */
export default function NumberInput({
  value,
  min,
  max,
  width = 80,
  ariaLabel,
  onCommit,
}: NumberInputProps) {
  const [raw, setRaw] = useState(() => String(value));

  // Follow external changes (settings loaded / reset elsewhere).
  useEffect(() => {
    setRaw(String(value));
  }, [value]);

  const commit = () => {
    const parsed = parseInt(raw.trim(), 10);
    if (!Number.isFinite(parsed)) {
      setRaw(String(value)); // empty or garbage — revert to current setting
      return;
    }
    const clamped = Math.min(max, Math.max(min, parsed));
    setRaw(String(clamped));
    if (clamped !== value) onCommit(String(clamped));
  };

  return (
    <input
      className="win-input"
      type="number"
      style={{ width, textAlign: 'center' }}
      aria-label={ariaLabel}
      value={raw}
      min={min}
      max={max}
      onChange={(e) => setRaw(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') commit();
      }}
    />
  );
}
