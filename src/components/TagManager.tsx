// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useRef } from 'react';
import { Copy, Tag, Pencil, Trash2, Palette, Plus, X, ChevronLeft, ChevronRight } from 'lucide-react';
import { DndContext, closestCenter, PointerSensor, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy, useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import * as api from '../hooks/useApi';
import { getClipboardDetail, setClipboardContent, incrementUseCount } from '../hooks/useApi';
import { refreshTagColors } from './clipboard/TagRow';
import { useAppState } from '../store/AppContext';
import { formatSensitivePreview, isSensitiveEntry } from '../utils/privacyMask';
import type { ClipboardEntry } from '../types';

interface TagManagerProps {
  entries: ClipboardEntry[];
  onCopy?: () => void;
  onError?: (msg: string) => void;
  onToast?: (msg: string) => void;
}

export default function TagManager({ entries, onCopy, onError, onToast }: TagManagerProps) {
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [tagList, setTagList] = useState<Array<[string, number]>>([]);
  const [tagColors, setTagColors] = useState<Record<string, string>>({});
  const [loaded, setLoaded] = useState<{ tag: string; entries: ClipboardEntry[] | null }>();
  const tagEntries = loaded && loaded.tag === selectedTag ? loaded.entries : undefined;
  const [renamingTag, setRenamingTag] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const [deletingTag, setDeletingTag] = useState<string | null>(null);
  const [colorPickerTag, setColorPickerTag] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [newTagName, setNewTagName] = useState('');
  const { state, dispatch } = useAppState();
  const sidebarCollapsed = state.sidebarCollapsed.tags;
  const setSidebarCollapsed = (v: boolean) => dispatch({ type: 'SET_SIDEBAR_COLLAPSED', payload: { key: 'tags', value: v } });
  const renameRef = useRef<HTMLInputElement>(null);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
  );

  const refreshTags = async () => {
    try {
      const [list, colors] = await Promise.all([api.getAllTags(), api.getTagColors()]);
      setTagList(list);
      setTagColors(colors);
      refreshTagColors();
    } catch (e) {
      console.error('refresh tags failed:', e);
    }
  };

  useEffect(() => { refreshTags(); }, [entries]);

  useEffect(() => {
    if (!selectedTag) { setLoaded(undefined); return; }
    let active = true;
    setLoaded(undefined);
    api.getEntriesByTag(selectedTag).then(entries => {
      if (active) setLoaded({ tag: selectedTag, entries });
    }).catch(() => {
      if (active) setLoaded({ tag: selectedTag, entries: null });
    });
    return () => { active = false; };
  }, [selectedTag, tagList]);

  useEffect(() => {
    if (renamingTag && renameRef.current) {
      renameRef.current.focus();
      renameRef.current.select();
    }
  }, [renamingTag]);

  // Close the color popover when clicking outside the popover and outside
  // the palette button. Without this, the popover can only be dismissed by
  // clicking the palette again (toggle), which feels unstable.
  useEffect(() => {
    if (!colorPickerTag) return;
    const handler = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (target.closest('.color-popover')) return;
      if (target.closest('[data-palette-btn]')) return;
      setColorPickerTag(null);
    };
    document.addEventListener('mousedown', handler);
    return () => document.removeEventListener('mousedown', handler);
  }, [colorPickerTag]);

  const handleCopy = async (id: number) => {
    try {
      const d = await getClipboardDetail(id);
      await setClipboardContent(d.content);
      incrementUseCount(id).catch(e => console.warn('incrementUseCount:', e));
      onCopy?.();
    } catch (e) {
      console.error('TagManager copy failed:', e);
      onError?.('复制失败');
    }
  };

  const handleCreate = async () => {
    const name = newTagName.trim();
    if (!name) return;
    if (tagList.some(([n]) => n === name)) {
      onError?.('该标签已存在');
      return;
    }
    try {
      await api.createTag(name);
      setNewTagName('');
      setShowCreate(false);
      await refreshTags();
    } catch (e) {
      console.error('create tag failed:', e);
      onError?.('创建失败');
    }
  };

  const handleRenameConfirm = async () => {
    if (!renamingTag) return;
    const newName = renameValue.trim();
    if (!newName || newName === renamingTag) { setRenamingTag(null); return; }
    if (tagList.some(([n]) => n === newName)) {
      onError?.('该标签名已存在');
      setRenamingTag(null);
      return;
    }
    try {
      await api.renameTagGlobally(renamingTag, newName);
      if (selectedTag === renamingTag) setSelectedTag(newName);
      await refreshTags();
    } catch (e) {
      console.error('rename tag failed:', e);
      onError?.('重命名失败');
    }
    setRenamingTag(null);
  };

  const handleColorChange = async (tag: string, color: string) => {
    try {
      await api.setTagColor(tag, color || null);
      await refreshTags();
    } catch (e) {
      console.error('set tag color failed:', e);
      onError?.('设置颜色失败');
    }
    // Do NOT close the popover here: on Windows the native color picker
    // fires onChange repeatedly while dragging through the spectrum, and
    // closing on the first tick would unmount the <input type="color"> and
    // dismiss the native dialog before the user finishes picking. The
    // popover is closed by the outside-click handler instead.
  };

  const handleDeleteConfirm = async () => {
    if (!deletingTag) return;
    const count = tagList.find(([n]) => n === deletingTag)?.[1] ?? 0;
    try {
      await api.deleteTagGlobally(deletingTag);
      if (selectedTag === deletingTag) setSelectedTag(null);
      await refreshTags();
      onToast?.(count > 0 ? `已从 ${count} 个条目中移除该标签` : '已删除标签');
    } catch (e) {
      console.error('delete tag failed:', e);
      onError?.('删除失败');
    }
    setDeletingTag(null);
  };

  const handleDragEnd = async (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id) return;
    const names = tagList.map(([n]) => n);
    const from = names.indexOf(active.id as string);
    const to = names.indexOf(over.id as string);
    if (from === -1 || to === -1) return;
    const next = [...names];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    setTagList(next.map(n => {
      const existing = tagList.find(([name]) => name === n);
      return existing ?? [n, 0];
    }));
    try {
      await api.reorderTags(next);
      await refreshTags();
    } catch (e) {
      console.error('reorder tags failed:', e);
      onError?.('排序失败');
      await refreshTags();
    }
  };

  return (
    <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      {/* Tag list sidebar */}
      <div className="collection-nav" style={{ width: sidebarCollapsed ? 36 : 'var(--collection-width, 160px)' }}>
        {sidebarCollapsed ? (
          <button className="win-btn icon-only" style={{ margin: '8px auto', width: 28, height: 28 }} onClick={() => setSidebarCollapsed(false)} title="展开侧栏">
            <ChevronRight size={14} />
          </button>
        ) : (
          <>
            <div style={{ padding: 8, display: 'flex', gap: 4 }}>
              <button className="win-btn" style={{ flex: 1, justifyContent: 'center' }} onClick={() => setShowCreate(true)}>
                <Plus size={14} /> 新建标签
              </button>
              <button className="win-btn icon-only" style={{ width: 28, height: 28, flexShrink: 0 }} onClick={() => setSidebarCollapsed(true)} title="折叠侧栏">
                <ChevronLeft size={14} />
              </button>
            </div>
            <div style={{ flex: 1, overflowY: 'auto' }}>
              {tagList.length === 0 ? (
                <div style={{ padding: '12px 8px', fontSize: 11, color: 'var(--text-3)', textAlign: 'center', lineHeight: 1.6 }}>
                  暂无标签<br />点击上方按钮新建
                </div>
              ) : (
                <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleDragEnd}>
                  <SortableContext items={tagList.map(([n]) => n)} strategy={verticalListSortingStrategy}>
                    {tagList.map(([tag, count]) => (
                      <SortableTagItem
                        key={tag}
                        tag={tag}
                        count={count}
                        color={tagColors[tag]}
                        active={selectedTag === tag}
                        renaming={renamingTag === tag}
                        renameValue={renameValue}
                        renameRef={renameRef}
                        colorPickerOpen={colorPickerTag === tag}
                        onSelect={() => { setSelectedTag(selectedTag === tag ? null : tag); setColorPickerTag(null); }}
                        onRenameStart={() => { setRenamingTag(tag); setRenameValue(tag); }}
                        onRenameConfirm={handleRenameConfirm}
                        onRenameCancel={() => setRenamingTag(null)}
                        onRenameChange={setRenameValue}
                        onColorToggle={() => setColorPickerTag(tag)}
                        onColorChange={(c) => handleColorChange(tag, c)}
                        onDelete={() => setDeletingTag(tag)}
                      />
                    ))}
                  </SortableContext>
                </DndContext>
              )}
            </div>
          </>
        )}
      </div>

      {/* Tag content */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{ flex: 1, overflowY: 'auto', padding: '8px var(--collection-gap, 16px)' }}>
          {!selectedTag ? (
            <div className="empty-state">
              <Tag size={36} strokeWidth={1.2} />
              <p>选择标签查看相关内容</p>
            </div>
          ) : !tagEntries ? (
            <div className="empty-state" role="status">
              {tagEntries === null ? '加载失败，请重新选择标签' : '正在加载…'}
            </div>
          ) : tagEntries.length === 0 ? (
            <div className="empty-state">
              <Tag size={36} strokeWidth={1.2} />
              <p>该标签下暂无内容</p>
            </div>
          ) : (
            tagEntries.map(entry => (
              <div key={entry.id} className="clip-card snippet-card">
                <div className="clip-card-preview">
                  {entry.is_sensitive || isSensitiveEntry(entry.tags)
                    ? formatSensitivePreview(entry.preview, entry.content_type, {
                        prefixVisible: state.settings.privacy_prefix_visible,
                        suffixVisible: state.settings.privacy_suffix_visible,
                      })
                    : entry.preview}
                </div>
                <div className="clip-card-footer" style={{ marginTop: 4 }}>
                  <span>
                    {new Date(entry.timestamp).toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' })}
                  </span>
                </div>
                <div className="clip-card-actions">
                  <button className="clip-act-btn" title="复制" onClick={() => handleCopy(entry.id)}>
                    <Copy size={14} />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Create Tag Modal */}
      {showCreate && (
        <div className="overlay" onClick={() => setShowCreate(false)}>
          <div className="modal tag-modal" style={{ width: 320 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>新建标签</h2>
              <button className="win-btn icon-only" aria-label="关闭" style={{ width: 28, height: 28 }} onClick={() => setShowCreate(false)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%' }} placeholder="标签名称" value={newTagName}
                onChange={e => setNewTagName(e.target.value)} autoFocus onKeyDown={e => e.key === 'Enter' && handleCreate()} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setShowCreate(false)}>取消</button>
                <button className="win-btn accent" onClick={handleCreate} disabled={!newTagName.trim()}>创建</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Delete Confirm Modal */}
      {deletingTag && (
        <div className="overlay" onClick={() => setDeletingTag(null)}>
          <div className="modal tag-modal" style={{ width: 360 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>删除标签</h2>
              <button className="win-btn icon-only" aria-label="关闭" style={{ width: 28, height: 28 }} onClick={() => setDeletingTag(null)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <p style={{ margin: 0, fontSize: 13, lineHeight: 1.6 }}>
                将从 {tagList.find(([n]) => n === deletingTag)?.[1] ?? 0} 个条目中移除标签「{deletingTag}」。
                <br />
                <span style={{ color: 'var(--text-2)' }}>剪贴板记录会保留。</span>
              </p>
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setDeletingTag(null)}>取消</button>
                <button className="win-btn danger" onClick={handleDeleteConfirm}>删除标签</button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

interface SortableTagItemProps {
  tag: string;
  count: number;
  color?: string;
  active: boolean;
  renaming: boolean;
  renameValue: string;
  renameRef: React.RefObject<HTMLInputElement | null>;
  colorPickerOpen: boolean;
  onSelect: () => void;
  onRenameStart: () => void;
  onRenameConfirm: () => void;
  onRenameCancel: () => void;
  onRenameChange: (v: string) => void;
  onColorToggle: () => void;
  onColorChange: (color: string) => void;
  onDelete: () => void;
}

function SortableTagItem({
  tag, count, color, active, renaming, renameValue, renameRef,
  colorPickerOpen,
  onSelect, onRenameStart, onRenameConfirm, onRenameCancel, onRenameChange,
  onColorToggle, onColorChange, onDelete,
}: SortableTagItemProps) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: tag });
  const disabled = renaming;
  return (
    <div
      ref={setNodeRef}
      className={`nav-item group-item ${active ? 'active' : ''} ${isDragging ? 'dragging' : ''}`}
      style={{
        fontSize: 13,
        position: 'relative',
        transform: CSS.Transform.toString(transform),
        transition,
        cursor: isDragging ? 'grabbing' : (disabled ? 'text' : 'grab'),
        opacity: isDragging ? 0.5 : 1,
        ...(colorPickerOpen ? { zIndex: 60 } : {}),
      }}
      {...(disabled ? {} : attributes)}
      {...(disabled ? {} : listeners)}
      role="button"
      tabIndex={0}
      onClick={() => { if (!isDragging) onSelect(); }}
      onKeyDown={e => { if (e.target !== e.currentTarget) return; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onSelect(); } }}
      onDoubleClick={onRenameStart}
      onContextMenu={e => { e.preventDefault(); onRenameStart(); }}
    >
      {renaming ? (
        <input
          ref={renameRef}
          className="win-input"
          style={{ width: '100%', height: 22, fontSize: 12, padding: '0 6px' }}
          value={renameValue}
          onChange={e => onRenameChange(e.target.value)}
          onBlur={onRenameConfirm}
          onKeyDown={e => { if (e.key === 'Enter') onRenameConfirm(); if (e.key === 'Escape') onRenameCancel(); }}
          onClick={e => e.stopPropagation()}
        />
      ) : (
        <>
          <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center', gap: 6 }}>
            <span className="tag-dot" style={{ background: color || 'var(--accent)' }} />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{tag}</span>
            <span className="tag-count-badge">{count}</span>
          </span>
          <div className="group-actions" onPointerDown={e => e.stopPropagation()} onDoubleClick={e => e.stopPropagation()}>
            <button className="clip-act-btn" title="重命名" onClick={e => { e.stopPropagation(); onRenameStart(); }}>
              <Pencil size={12} />
            </button>
            <button className="clip-act-btn" title="改色" data-palette-btn onClick={e => { e.stopPropagation(); onColorToggle(); }}>
              <Palette size={12} />
            </button>
            <button className="clip-act-btn danger" title="删除标签" onClick={e => { e.stopPropagation(); onDelete(); }}>
              <Trash2 size={12} />
            </button>
          </div>
        </>
      )}
      {colorPickerOpen && (
        <div className="color-popover" onClick={e => e.stopPropagation()}>
          <input
            type="color"
            value={color || '#888888'}
            onChange={e => onColorChange(e.target.value)}
            style={{ width: 32, height: 24, padding: 0, border: 'none', background: 'transparent', cursor: 'pointer' }}
          />
          {color && (
            <button className="clip-act-btn" title="清除颜色" onClick={() => onColorChange('')}>
              <Trash2 size={11} />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
