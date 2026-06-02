import { useState, useEffect, useRef } from 'react';
import { Plus, Copy, Trash2, Pencil, FileText, X } from 'lucide-react';
import { setClipboardContent } from '../hooks/useApi';
import type { SnippetGroup, Snippet } from '../types';

interface SnippetListProps {
  groups: SnippetGroup[];
  snippets: Snippet[];
  onCreateGroup: (name: string) => void;
  onDeleteGroup?: (id: number) => void;
  onRenameGroup?: (id: number, name: string) => void;
  onCreateSnippet: (groupId: number, content: string, title: string) => void;
  onDeleteSnippet: (id: number) => void;
  onCopy?: () => void;
}

export default function SnippetList({ groups, snippets, onCreateGroup, onDeleteGroup, onRenameGroup, onCreateSnippet, onDeleteSnippet, onCopy }: SnippetListProps) {
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null);
  const [showAddGroup, setShowAddGroup] = useState(false);
  const [showAddSnippet, setShowAddSnippet] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [newSnippetTitle, setNewSnippetTitle] = useState('');
  const [newSnippetContent, setNewSnippetContent] = useState('');
  const [renamingGroupId, setRenamingGroupId] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const renameRef = useRef<HTMLInputElement>(null);

  // Auto-select first group & auto-create default group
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
              onContextMenu={e => {
                e.preventDefault();
                handleRenameStart(group);
              }}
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
                  <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center', gap: 4 }}><FileText size={14} /> {group.name}</span>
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
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <span style={{ fontWeight: 400, fontSize: 13 }}>{snippet.title || '无标题'}</span>
                  <div style={{ display: 'flex', gap: 4, opacity: 0, transition: 'opacity 0.12s' }}
                    className="snippet-actions-target">
                    <button className="clip-act-btn" title="复制" onClick={() => handleCopy(snippet.content)}>
                      <Copy size={14} />
                    </button>
                    <button className="clip-act-btn danger" title="删除" onClick={() => onDeleteSnippet(snippet.id)}>
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>
                <div className="clip-card-preview" style={{ marginTop: 4 }}>{snippet.content}</div>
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
    </div>
  );
}
