import { useRef, useCallback } from 'react';
import { ClipboardList } from 'lucide-react';

interface SnapPillProps {
  count: number;
  onExpand: () => void;
}

export default function SnapPill({ count, onExpand }: SnapPillProps) {
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleMouseEnter = useCallback(() => {
    timerRef.current = setTimeout(onExpand, 100);
  }, [onExpand]);

  const handleMouseLeave = useCallback(() => {
    if (timerRef.current) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  return (
    <div
      className="snap-pill-container"
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      onClick={onExpand}
    >
      <div className="snap-pill">
        <ClipboardList className="snap-pill-icon" size={14} />
        <span className="snap-pill-badge">{count > 99 ? '99' : count}</span>
      </div>
    </div>
  );
}
