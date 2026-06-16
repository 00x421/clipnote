import { useState, useEffect, useRef } from 'react';
import { Plus, Copy, Trash2, Pencil, FileText, X, ChevronLeft, ChevronRight } from 'lucide-react';
import { DndContext, closestCenter, PointerSensor, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy, useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { setClipboardContent } from '../hooks/useApi';
import { useAppState } from '../store/AppContext';
import type { SnippetGroup, Snippet } from '../types';

interface SnippetListProps {
  groups: SnippetGroup[];
  snippets: Snippet[];
  onCreateGroup: (name: string) => void;
  onDeleteGroup?: (id: number) => void;
  onRenameGroup?: (id: number, name: string) => void;
  onReorderGroups?: (ids: number[]) => void;
  onCreateSnippet: (groupId: number, content: string, title: string) => void;
  onUpdateSnippet?: (id: number, content: string, title: string) => void;
  onDeleteSnippet: (id: number) => void;
  onCopy?: () => void;
}

function SortableGroupItem({
  group, active, renaming, renameValue, renameRef,
  onSelect, onRenameStart, onRenameConfirm, onRenameCancel, onRenameChange,
  onDelete,
}: {
  group: SnippetGroup;
  active: boolean;
  renaming: boolean;
  renameValue: string;
  renameRef: React.RefObject<HTMLInputElement | null>;
  onSelect: () => void;
  onRenameStart: () => void;
  onRenameConfirm: () => void;
  onRenameCancel: () => void;
  onRenameChange: (v: string) => void;
  onDelete?: () => void;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: group.id });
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
      }}
      {...(disabled ? {} : attributes)}
      {...(disabled ? {} : listeners)}
      role="button"
      tabIndex={0}
      onClick={() => { if (!isDragging) onSelect(); }}
      onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onSelect(); } }}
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
          <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center', gap: 4 }}>
            <FileText size={14} style={{ flexShrink: 0 }} /> {group.name}
          </span>
          <div className="group-actions">
            <button className="clip-act-btn" title="重命名" onClick={e => { e.stopPropagation(); onRenameStart(); }}>
              <Pencil size={12} />
            </button>
            {onDelete && (
              <button className="clip-act-btn danger" title="删除" onClick={e => { e.stopPropagation(); onDelete(); }}>
                <Trash2 size={12} />
              </button>
            )}
          </div>
        </>
      )}
    </div>
  );
}

export default function SnippetList({ groups, snippets, onCreateGroup, onDeleteGroup, onRenameGroup, onReorderGroups, onCreateSnippet, onUpdateSnippet, onDeleteSnippet, onCopy }: SnippetListProps) {
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null);
  const [showAddGroup, setShowAddGroup] = useState(false);
  const [showAddSnippet, setShowAddSnippet] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [newSnippetTitle, setNewSnippetTitle] = useState('');
  const [newSnippetContent, setNewSnippetContent] = useState('');
  const [renamingGroupId, setRenamingGroupId] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const renameRef = useRef<HTMLInputElement>(null);
  const [editingSnippet, setEditingSnippet] = useState<Snippet | null>(null);
  const [editTitle, setEditTitle] = useState('');
  const [editContent, setEditContent] = useState('');
  const { state, dispatch } = useAppState();
  const sidebarCollapsed = state.sidebarCollapsed.snippets;
  const setSidebarCollapsed = (v: boolean) => dispatch({ type: 'SET_SIDEBAR_COLLAPSED', payload: { key: 'snippets', value: v } });

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
  );

  useEffect(() => {
    if (groups.length > 0 && !selectedGroupId) {
      setSelectedGroupId(groups[0].id);
    }
    if (groups.length === 0) {
      onCreateGroup('默认分组');
    }
  }, [groups]);

  useEffect(() => {
    if (renamingGroupId && renameRef.current) {
      renameRef.current.focus();
      renameRef.current.select();
    }
  }, [renamingGroupId]);

  const filteredSnippets = selectedGroupId ? snippets.filter(s => s.group_id === selectedGroupId) : [];

  const handleCopy = async (content: string) => {
    await setClipboardContent(content);
    onCopy?.();
  };

  const handleAddGroup = () => {
    if (newGroupName.trim()) {
      onCreateGroup(newGroupName.trim());
      setNewGroupName('');
      setShowAddGroup(false);
    }
  };

  const handleAddSnippet = () => {
    if (selectedGroupId && newSnippetContent.trim()) {
      onCreateSnippet(selectedGroupId, newSnippetContent.trim(), newSnippetTitle.trim());
      setNewSnippetContent('');
      setNewSnippetTitle('');
      setShowAddSnippet(false);
    }
  };

  const handleRenameConfirm = () => {
    if (renamingGroupId && renameValue.trim() && onRenameGroup) {
      onRenameGroup(renamingGroupId, renameValue.trim());
    }
    setRenamingGroupId(null);
  };

  const handleRenameStart = (group: SnippetGroup) => {
    setRenamingGroupId(group.id);
    setRenameValue(group.name);
  };

  const handleEditStart = (snippet: Snippet) => {
    setEditingSnippet(snippet);
    setEditTitle(snippet.title || '');
    setEditContent(snippet.content);
  };

  const handleEditConfirm = () => {
    if (editingSnippet && editContent.trim() && onUpdateSnippet) {
      onUpdateSnippet(editingSnippet.id, editContent.trim(), editTitle.trim());
    }
    setEditingSnippet(null);
  };

  const handleGroupDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id || !onReorderGroups) return;
    const ids = groups.map(g => g.id);
    const from = ids.indexOf(active.id as number);
    const to = ids.indexOf(over.id as number);
    if (from === -1 || to === -1) return;
    const next = [...ids];
    next.splice(from, 1);
    next.splice(to, 0, active.id as number);
    onReorderGroups(next);
  };

  return (
    <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      {/* Group list */}
      <div style={{ width: sidebarCollapsed ? 28 : 160, borderRight: '1px solid var(--mica-border)', background: 'var(--mica-layer)', display: 'flex', flexDirection: 'column', transition: 'width 0.15s ease', overflow: 'hidden' }}>
        {sidebarCollapsed ? (
          <button className="win-btn icon-only" style={{ margin: '8px auto', width: 28, height: 28 }} onClick={() => setSidebarCollapsed(false)} title="展开侧栏">
            <ChevronRight size={14} />
          </button>
        ) : (
          <>
            <div style={{ padding: 8, display: 'flex', gap: 4 }}>
              <button className="win-btn" style={{ flex: 1, justifyContent: 'center' }} onClick={() => setShowAddGroup(true)}>
                <Plus size={14} /> 新建分组
              </button>
              <button className="win-btn icon-only" style={{ width: 28, height: 28, flexShrink: 0 }} onClick={() => setSidebarCollapsed(true)} title="折叠侧栏">
                <ChevronLeft size={14} />
              </button>
            </div>
            <div style={{ flex: 1, overflowY: 'auto' }}>
              <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleGroupDragEnd}>
                <SortableContext items={groups.map(g => g.id)} strategy={verticalListSortingStrategy}>
                  {groups.map(group => (
                    <SortableGroupItem
                      key={group.id}
                      group={group}
                      active={selectedGroupId === group.id}
                      renaming={renamingGroupId === group.id}
                      renameValue={renameValue}
                      renameRef={renameRef}
                      onSelect={() => { setSelectedGroupId(group.id); setRenamingGroupId(null); }}
                      onRenameStart={() => handleRenameStart(group)}
                      onRenameConfirm={handleRenameConfirm}
                      onRenameCancel={() => setRenamingGroupId(null)}
                      onRenameChange={setRenameValue}
                      onDelete={onDeleteGroup ? () => onDeleteGroup(group.id) : undefined}
                    />
                  ))}
                </SortableContext>
              </DndContext>
            </div>
          </>
        )}
      </div>

      {/* Snippet list */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{ padding: '8px 16px', borderBottom: '1px solid var(--mica-border)' }}>
          <button className="win-btn accent" style={{ width: '100%', justifyContent: 'center' }} onClick={() => setShowAddSnippet(true)} disabled={!selectedGroupId}>
            <Plus size={14} /> 新建短语
          </button>
        </div>
        <div style={{ flex: 1, overflowY: 'auto', padding: '8px 16px' }}>
          {filteredSnippets.length === 0 ? (
            <div className="empty-state">
              <FileText size={36} strokeWidth={1.2} />
              <p>暂无短语</p>
              <span className="empty-sub">点击「新建短语」添加常用文本</span>
            </div>
          ) : (
            filteredSnippets.map(snippet => (
              <div key={snippet.id} className="clip-card" style={{ marginBottom: 6 }}>
                {snippet.title && (
                  <div style={{ fontSize: 13, color: 'var(--text)', marginBottom: 4 }}>{snippet.title}</div>
                )}
                <div className="clip-card-preview" style={{ marginTop: snippet.title ? 0 : 0 }}>{snippet.content}</div>
                <div className="clip-card-actions">
                  <button className="clip-act-btn" title="复制" onClick={() => handleCopy(snippet.content)}>
                    <Copy size={14} />
                  </button>
                  {onUpdateSnippet && (
                    <button className="clip-act-btn" title="编辑" onClick={() => handleEditStart(snippet)}>
                      <Pencil size={14} />
                    </button>
                  )}
                  <button className="clip-act-btn danger" title="删除" onClick={() => onDeleteSnippet(snippet.id)}>
                    <Trash2 size={14} />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Add Group Modal */}
      {showAddGroup && (
        <div className="overlay" onClick={() => setShowAddGroup(false)}>
          <div className="modal" style={{ minWidth: 320 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>新建分组</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setShowAddGroup(false)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%' }} placeholder="分组名称" value={newGroupName}
                onChange={e => setNewGroupName(e.target.value)} autoFocus onKeyDown={e => e.key === 'Enter' && handleAddGroup()} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setShowAddGroup(false)}>取消</button>
                <button className="win-btn accent" onClick={handleAddGroup}>确定</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Add Snippet Modal */}
      {showAddSnippet && (
        <div className="overlay" onClick={() => setShowAddSnippet(false)}>
          <div className="modal" style={{ minWidth: 400 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>新建短语</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setShowAddSnippet(false)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%', marginBottom: 8 }} placeholder="标题（可选）" value={newSnippetTitle}
                onChange={e => setNewSnippetTitle(e.target.value)} />
              <textarea className="win-input" style={{ width: '100%', minHeight: 100, resize: 'vertical' }} placeholder="内容" value={newSnippetContent}
                onChange={e => setNewSnippetContent(e.target.value)} autoFocus />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setShowAddSnippet(false)}>取消</button>
                <button className="win-btn accent" onClick={handleAddSnippet}>确定</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Edit Snippet Modal */}
      {editingSnippet && (
        <div className="overlay" onClick={() => setEditingSnippet(null)}>
          <div className="modal" style={{ minWidth: 400 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>编辑短语</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setEditingSnippet(null)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%', marginBottom: 8 }} placeholder="标题（可选）" value={editTitle}
                onChange={e => setEditTitle(e.target.value)} />
              <textarea className="win-input" style={{ width: '100%', minHeight: 100, resize: 'vertical' }} placeholder="内容" value={editContent}
                onChange={e => setEditContent(e.target.value)} autoFocus />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setEditingSnippet(null)}>取消</button>
                <button className="win-btn accent" onClick={handleEditConfirm} disabled={!editContent.trim()}>保存</button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
