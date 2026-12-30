// SPDX-License-Identifier: GPL-3.0-or-later
import { memo } from 'react';
import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { ClipItem } from './ClipItem';
import type { ClipItemProps } from './ClipItem';

// memo: rows are rendered through Virtuoso's itemContent; without memo every
// parent render (e.g. one keystroke in search) re-renders all visible rows.
export const SortableClipItem = memo(function SortableClipItem(props: ClipItemProps) {
  const { entry } = props;
  const {
    attributes,
    listeners,
    setNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({ id: entry.id });

  const style: React.CSSProperties = {
    transform: CSS.Transform.toString(transform),
    transition,
    opacity: isDragging ? 0.4 : 1,
    zIndex: isDragging ? 100 : 'auto' as const,
    position: 'relative',
  };

  return (
    <div ref={setNodeRef} style={style} {...attributes} {...listeners} className={isDragging ? 'sortable-dragging' : ''}>
      <ClipItem {...props} />
    </div>
  );
});
