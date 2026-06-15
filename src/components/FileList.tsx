import { useState, useEffect, useRef } from 'react';
import { Plus, Trash2, Folder, File, ExternalLink, FolderOpen, Pencil, X, FolderClosed, GripVertical } from 'lucide-react';
import { DndContext, closestCenter, PointerSensor, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy, useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { openFile, pickFileFavorite } from '../hooks/useApi';
import type { FileGroup, FileFavorite } from '../types';

interface FileListProps {
  groups: FileGroup[];
  files: FileFavorite[];
  onCreateGroup: (name: string) => void;
  onDeleteGroup?: (id: number) => void;
  onRenameGroup?: (id: number, name: string) => void;
  onReorderGroups?: (ids: number[]) => void;
  onAddFile: (groupId: number, path: string, name: string, isFolder: boolean) => void;
  onRemoveFile: (id: number) => void;
  onReorderFiles?: (ids: number[]) => void;
  onError?: (msg: string) => void;
}

function SortableGroupItem({
  group, active, renaming, renameValue, renameRef,
  onSelect, onRenameStart, onRenameConfirm, onRenameCancel, onRenameChange,
  onDelete,
}: {
  group: FileGroup;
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
            <FolderClosed size={14} /> {group.name}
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

function SortableFileCard({
  file, onOpen, onRemove,
}: {
  file: FileFavorite;
  onOpen: () => void;
  onRemove: () => void;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: file.id });
  return (
    <div
      ref={setNodeRef}
      className="clip-card file-card"
      role="button"
      tabIndex={0}
      style={{
        cursor: 'pointer',
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging ? 0.4 : 1,
        display: 'flex',
        alignItems: 'center',
        gap: 8,
      }}
      onClick={onOpen}
      onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onOpen(); } }}
    >
      <button
        className="drag-handle"
        title="拖拽排序"
        onClick={e => e.stopPropagation()}
        {...attributes}
        {...listeners}
        style={{ flexShrink: 0, cursor: isDragging ? 'grabbing' : 'grab', background: 'transparent', border: 'none', color: 'var(--text-3)', display: 'flex', alignItems: 'center', padding: 2 }}
      >
        <GripVertical size={14} />
      </button>
      {file.is_folder ? <Folder size={16} style={{ color: 'var(--type-file-fg)', flexShrink: 0 }} /> : <File size={16} style={{ color: 'var(--mica-text-tertiary)', flexShrink: 0 }} />}
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{file.name}</div>
        <div className="clip-card-footer" style={{ marginTop: 2 }}>
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: '100%', display: 'block' }}>{file.path}</span>
        </div>
      </div>
      <div className="clip-card-actions" onClick={e => e.stopPropagation()}>
        <button className="clip-act-btn" title="打开" onClick={onOpen}>
          <ExternalLink size={14} />
        </button>
        <button className="clip-act-btn danger" title="移除" onClick={onRemove}>
          <Trash2 size={14} />
        </button>
      </div>
    </div>
  );
}

export default function FileList({ groups, files, onCreateGroup, onDeleteGroup, onRenameGroup, onReorderGroups, onAddFile, onRemoveFile, onReorderFiles, onError }: FileListProps) {
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null);
  const [showAddGroup, setShowAddGroup] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [renamingGroupId, setRenamingGroupId] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const renameRef = useRef<HTMLInputElement>(null);

  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));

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

  const filteredFiles = selectedGroupId ? files.filter(f => f.group_id === selectedGroupId) : [];

  const handleAddGroup = () => {
    if (newGroupName.trim()) {
      onCreateGroup(newGroupName.trim());
      setNewGroupName('');
      setShowAddGroup(false);
    }
  };

  const handleAddFile = async (isFolder: boolean) => {
    if (!selectedGroupId) return;
    try {
      const picked = await pickFileFavorite(isFolder);
      if (!picked) return;
      const name = picked.split(/[\\/]/).pop() || picked;
      onAddFile(selectedGroupId, picked, name, isFolder);
    } catch (e) {
      const msg = e instanceof Error ? e.message : '添加文件失败';
      console.error('pick file failed:', e);
      onError?.(msg);
    }
  };

  const handleOpen = async (path: string) => {
    try {
      await openFile(path);
    } catch (e) {
      console.error('open file failed:', e);
      onError?.(`文件不存在或已被移动: ${path}`);
    }
  };

  const handleRenameConfirm = () => {
    if (renamingGroupId && renameValue.trim() && onRenameGroup) {
      onRenameGroup(renamingGroupId, renameValue.trim());
    }
    setRenamingGroupId(null);
  };

  const handleRenameStart = (group: FileGroup) => {
    setRenamingGroupId(group.id);
    setRenameValue(group.name);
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

  const handleFileDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id || !onReorderFiles) return;
    const ids = filteredFiles.map(f => f.id);
    const from = ids.indexOf(active.id as number);
    const to = ids.indexOf(over.id as number);
    if (from === -1 || to === -1) return;
    const next = [...ids];
    next.splice(from, 1);
    next.splice(to, 0, active.id as number);
    onReorderFiles(next);
  };

  return (
    <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      {/* Group list */}
      <div style={{ width: 160, borderRight: '1px solid var(--mica-border)', background: 'var(--mica-layer)', display: 'flex', flexDirection: 'column' }}>
        <div style={{ padding: 8 }}>
          <button className="win-btn" style={{ width: '100%', justifyContent: 'center' }} onClick={() => setShowAddGroup(true)}>
            <Plus size={14} /> 新建分组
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
      </div>

      {/* File list */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{ padding: '8px 16px', borderBottom: '1px solid var(--mica-border)', display: 'flex', gap: 6 }}>
          <button className="win-btn accent" style={{ flex: 1, justifyContent: 'center' }} onClick={() => handleAddFile(false)} disabled={!selectedGroupId}>
            <Plus size={14} /> 添加文件
          </button>
          <button className="win-btn" style={{ flex: 1, justifyContent: 'center' }} onClick={() => handleAddFile(true)} disabled={!selectedGroupId}>
            <Plus size={14} /> 添加文件夹
          </button>
        </div>
        <div style={{ flex: 1, overflowY: 'auto', padding: '8px 16px' }}>
          {filteredFiles.length === 0 ? (
            <div className="empty-state">
              <FolderOpen size={36} strokeWidth={1.2} />
              <p>暂无收藏文件</p>
              <span className="empty-sub">点击「添加文件」收藏常用路径</span>
            </div>
          ) : (
            <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleFileDragEnd}>
              <SortableContext items={filteredFiles.map(f => f.id)} strategy={verticalListSortingStrategy}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  {filteredFiles.map(file => (
                    <SortableFileCard
                      key={file.id}
                      file={file}
                      onOpen={() => handleOpen(file.path)}
                      onRemove={() => onRemoveFile(file.id)}
                    />
                  ))}
                </div>
              </SortableContext>
            </DndContext>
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
    </div>
  );
}
