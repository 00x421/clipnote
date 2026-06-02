import { useState, useEffect, useRef } from 'react';
import { Plus, Trash2, Folder, File, ExternalLink, FolderOpen, Pencil, X, FolderClosed } from 'lucide-react';
import { openFile } from '../hooks/useApi';
import type { FileGroup, FileFavorite } from '../types';

interface FileListProps {
  groups: FileGroup[];
  files: FileFavorite[];
  onCreateGroup: (name: string) => void;
  onDeleteGroup?: (id: number) => void;
  onRenameGroup?: (id: number, name: string) => void;
  onAddFile: (groupId: number, path: string, name: string, isFolder: boolean) => void;
  onRemoveFile: (id: number) => void;
}

export default function FileList({ groups, files, onCreateGroup, onDeleteGroup, onRenameGroup, onAddFile, onRemoveFile }: FileListProps) {
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null);
  const [showAddGroup, setShowAddGroup] = useState(false);
  const [showAddFile, setShowAddFile] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [newFilePath, setNewFilePath] = useState('');
  const [renamingGroupId, setRenamingGroupId] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const renameRef = useRef<HTMLInputElement>(null);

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

  const handleAddFile = () => {
    if (selectedGroupId && newFilePath.trim()) {
      const name = newFilePath.split(/[\\/]/).pop() || newFilePath;
      onAddFile(selectedGroupId, newFilePath.trim(), name, false);
      setNewFilePath('');
      setShowAddFile(false);
    }
  };

  const handleOpen = async (path: string) => { await openFile(path); };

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
          {groups.map(group => (
            <div
              key={group.id}
              role="button"
              tabIndex={0}
              className={`nav-item group-item ${selectedGroupId === group.id ? 'active' : ''}`}
              style={{ fontSize: 13, position: 'relative' }}
              onClick={() => { setSelectedGroupId(group.id); setRenamingGroupId(null); }}
              onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setSelectedGroupId(group.id); setRenamingGroupId(null); } }}
              onDoubleClick={() => handleRenameStart(group)}
              onContextMenu={e => { e.preventDefault(); handleRenameStart(group); }}
            >
              {renamingGroupId === group.id ? (
                <input
                  ref={renameRef}
                  className="win-input"
                  style={{ width: '100%', height: 22, fontSize: 12, padding: '0 6px' }}
                  value={renameValue}
                  onChange={e => setRenameValue(e.target.value)}
                  onBlur={handleRenameConfirm}
                  onKeyDown={e => { if (e.key === 'Enter') handleRenameConfirm(); if (e.key === 'Escape') setRenamingGroupId(null); }}
                  onClick={e => e.stopPropagation()}
                />
              ) : (
                <>
                  <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center', gap: 4 }}><FolderClosed size={14} /> {group.name}</span>
                  <div className="group-actions">
                    <button className="clip-act-btn" title="重命名" onClick={e => { e.stopPropagation(); handleRenameStart(group); }}>
                      <Pencil size={12} />
                    </button>
                    {onDeleteGroup && (
                      <button className="clip-act-btn danger" title="删除" onClick={e => { e.stopPropagation(); onDeleteGroup(group.id); }}>
                        <Trash2 size={12} />
                      </button>
                    )}
                  </div>
                </>
              )}
            </div>
          ))}
        </div>
      </div>

      {/* File list */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{ padding: '8px 16px', borderBottom: '1px solid var(--mica-border)' }}>
          <button className="win-btn accent" style={{ width: '100%', justifyContent: 'center' }} onClick={() => setShowAddFile(true)} disabled={!selectedGroupId}>
            <Plus size={14} /> 添加文件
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
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))', gap: 8 }}>
              {filteredFiles.map(file => (
                <div key={file.id} className="clip-card" role="button" tabIndex={0} style={{ cursor: 'pointer' }} onClick={() => handleOpen(file.path)} onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); handleOpen(file.path); } }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    {file.is_folder ? <Folder size={16} style={{ color: 'var(--type-file-fg)' }} /> : <File size={16} style={{ color: 'var(--mica-text-tertiary)' }} />}
                    <span style={{ fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{file.name}</span>
                  </div>
                  <div className="clip-card-footer" style={{ marginTop: 6 }}>
                    <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: '100%' }}>{file.path}</span>
                  </div>
                  <div className="clip-card-actions">
                    <button className="clip-act-btn" title="打开" onClick={e => { e.stopPropagation(); handleOpen(file.path); }}>
                      <ExternalLink size={14} />
                    </button>
                    <button className="clip-act-btn danger" title="移除" onClick={e => { e.stopPropagation(); onRemoveFile(file.id); }}>
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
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

      {/* Add File Modal */}
      {showAddFile && (
        <div className="overlay" onClick={() => setShowAddFile(false)}>
          <div className="modal" style={{ minWidth: 400 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>添加文件</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setShowAddFile(false)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%' }} placeholder="文件路径（如：C:\Users\xxx\文档）" value={newFilePath}
                onChange={e => setNewFilePath(e.target.value)} autoFocus onKeyDown={e => e.key === 'Enter' && handleAddFile()} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setShowAddFile(false)}>取消</button>
                <button className="win-btn accent" onClick={handleAddFile}>确定</button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
