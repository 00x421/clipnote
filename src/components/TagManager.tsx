import { useState, useEffect, useMemo, useRef } from 'react';
import { Copy, Tag, Pencil, Trash2, Palette, Plus, X } from 'lucide-react';
import * as api from '../hooks/useApi';
import { getClipboardDetail, setClipboardContent, incrementUseCount } from '../hooks/useApi';
import { refreshTagColors } from './clipboard/TagRow';
import type { ClipboardEntry } from '../types';

interface TagManagerProps {
  entries: ClipboardEntry[];
  onCopy?: () => void;
  onError?: (msg: string) => void;
}

export default function TagManager({ entries, onCopy, onError }: TagManagerProps) {
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [tagCounts, setTagCounts] = useState<Record<string, number>>({});
  const [tagColors, setTagColors] = useState<Record<string, string>>({});
  const [tagEntries, setTagEntries] = useState<ClipboardEntry[]>([]);
  const [renamingTag, setRenamingTag] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const [deletingTag, setDeletingTag] = useState<string | null>(null);
  const [colorPickerTag, setColorPickerTag] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [newTagName, setNewTagName] = useState('');
  const renameRef = useRef<HTMLInputElement>(null);

  const refreshTags = async () => {
    try {
      const [counts, colors] = await Promise.all([api.getAllTags(), api.getTagColors()]);
      setTagCounts(counts);
      setTagColors(colors);
      refreshTagColors();
    } catch (e) {
      console.error('refresh tags failed:', e);
    }
  };

  useEffect(() => { refreshTags(); }, [entries]);

  useEffect(() => {
    if (!selectedTag) { setTagEntries([]); return; }
    api.getEntriesByTag(selectedTag).then(setTagEntries).catch(e => {
      console.error('getEntriesByTag failed:', e);
      setTagEntries([]);
    });
  }, [selectedTag, tagCounts]);

  useEffect(() => {
    if (renamingTag && renameRef.current) {
      renameRef.current.focus();
      renameRef.current.select();
    }
  }, [renamingTag]);

  const sortedTags = useMemo(
    () => Object.entries(tagCounts).sort((a, b) => b[1] - a[1]),
    [tagCounts],
  );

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
    if (tagCounts[name] !== undefined) {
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
    if (tagCounts[newName] !== undefined) {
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
    setColorPickerTag(null);
  };

  const handleDeleteConfirm = async () => {
    if (!deletingTag) return;
    const count = tagCounts[deletingTag] ?? 0;
    try {
      await api.deleteTagGlobally(deletingTag);
      if (selectedTag === deletingTag) setSelectedTag(null);
      await refreshTags();
      onError?.(count > 0 ? `已从 ${count} 个条目中移除该标签` : '已删除标签');
    } catch (e) {
      console.error('delete tag failed:', e);
      onError?.('删除失败');
    }
    setDeletingTag(null);
  };

  return (
    <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      {/* Tag list sidebar */}
      <div style={{ width: 160, borderRight: '1px solid var(--mica-border)', background: 'var(--mica-layer)', display: 'flex', flexDirection: 'column' }}>
        <div style={{ padding: 8 }}>
          <button className="win-btn accent" style={{ width: '100%', justifyContent: 'center' }} onClick={() => setShowCreate(true)}>
            <Plus size={14} /> 新建标签
          </button>
        </div>
        <div style={{ flex: 1, overflowY: 'auto' }}>
          {sortedTags.length === 0 ? (
            <div style={{ padding: '12px 8px', fontSize: 11, color: 'var(--text-3)', textAlign: 'center', lineHeight: 1.6 }}>
              暂无标签<br />点击上方按钮新建
            </div>
          ) : sortedTags.map(([tag, count]) => (
            <div
              key={tag}
              role="button"
              tabIndex={0}
              className={`nav-item group-item ${selectedTag === tag ? 'active' : ''}`}
              style={{ fontSize: 13, position: 'relative' }}
              onClick={() => { setSelectedTag(selectedTag === tag ? null : tag); setColorPickerTag(null); }}
              onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setSelectedTag(selectedTag === tag ? null : tag); } }}
              onDoubleClick={() => { setRenamingTag(tag); setRenameValue(tag); }}
              onContextMenu={e => { e.preventDefault(); setRenamingTag(tag); setRenameValue(tag); }}
            >
              {renamingTag === tag ? (
                <input
                  ref={renameRef}
                  className="win-input"
                  style={{ width: '100%', height: 22, fontSize: 12, padding: '0 6px' }}
                  value={renameValue}
                  onChange={e => setRenameValue(e.target.value)}
                  onBlur={handleRenameConfirm}
                  onKeyDown={e => { if (e.key === 'Enter') handleRenameConfirm(); if (e.key === 'Escape') setRenamingTag(null); }}
                  onClick={e => e.stopPropagation()}
                />
              ) : (
                <>
                  <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span className="tag-dot" style={{ background: tagColors[tag] || 'var(--accent)' }} />
                    <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{tag}</span>
                    <span className="tag-count-badge">{count}</span>
                  </span>
                  <div className="group-actions">
                    <button className="clip-act-btn" title="改色" onClick={e => { e.stopPropagation(); setColorPickerTag(colorPickerTag === tag ? null : tag); }}>
                      <Palette size={12} />
                    </button>
                    <button className="clip-act-btn" title="重命名" onClick={e => { e.stopPropagation(); setRenamingTag(tag); setRenameValue(tag); }}>
                      <Pencil size={12} />
                    </button>
                    <button className="clip-act-btn danger" title="删除标签" onClick={e => { e.stopPropagation(); setDeletingTag(tag); }}>
                      <Trash2 size={12} />
                    </button>
                  </div>
                </>
              )}
              {colorPickerTag === tag && (
                <div className="color-popover" onClick={e => e.stopPropagation()}>
                  <input
                    type="color"
                    value={tagColors[tag] || '#888888'}
                    onChange={e => handleColorChange(tag, e.target.value)}
                    style={{ width: 32, height: 24, padding: 0, border: 'none', background: 'transparent', cursor: 'pointer' }}
                  />
                  {tagColors[tag] && (
                    <button className="clip-act-btn" title="清除颜色" onClick={() => handleColorChange(tag, '')}>
                      <Trash2 size={11} />
                    </button>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>
      </div>

      {/* Tag content */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{ flex: 1, overflowY: 'auto', padding: '8px 16px' }}>
          {!selectedTag ? (
            <div className="empty-state">
              <Tag size={36} strokeWidth={1.2} />
              <p>选择标签查看相关内容</p>
            </div>
          ) : tagEntries.length === 0 ? (
            <div className="empty-state">
              <Tag size={36} strokeWidth={1.2} />
              <p>该标签下暂无内容</p>
            </div>
          ) : (
            tagEntries.map(entry => (
              <div key={entry.id} className="clip-card" style={{ marginBottom: 6 }}>
                <div className="clip-card-preview">{entry.preview}</div>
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
          <div className="modal" style={{ minWidth: 320 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>新建标签</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setShowCreate(false)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <input className="win-input" style={{ width: '100%' }} placeholder="标签名称" value={newTagName}
                onChange={e => setNewTagName(e.target.value)} autoFocus onKeyDown={e => e.key === 'Enter' && handleCreate()} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
                <button className="win-btn" onClick={() => setShowCreate(false)}>取消</button>
                <button className="win-btn accent" onClick={handleCreate} disabled={!newTagName.trim()}>确定</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Delete Confirm Modal */}
      {deletingTag && (
        <div className="overlay" onClick={() => setDeletingTag(null)}>
          <div className="modal" style={{ minWidth: 360 }} onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h2>删除标签</h2>
              <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setDeletingTag(null)}>
                <X size={14} />
              </button>
            </div>
            <div className="modal-body">
              <p style={{ margin: 0, fontSize: 13, lineHeight: 1.6 }}>
                将从 <strong>{tagCounts[deletingTag] ?? 0}</strong> 个条目中移除标签「{deletingTag}」。
                <br />
                <span style={{ color: 'var(--text-3)' }}>条目本身会保留，可在剪贴板列表里单独删除。</span>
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
