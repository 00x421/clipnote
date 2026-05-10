import { useState, useEffect, useRef } from 'react';
import type { ClipboardDetail } from '../types';
import AppIcon from './AppIcon';
import UrlPreview from './UrlPreview';
import RichTextPreview from './RichTextPreview';
import * as api from '../hooks/useApi';
import { useImageSrc } from '../hooks/useImageCache';
import { isSensitiveEntry, formatSensitivePreview } from '../utils/privacyMask';

import hljs from 'highlight.js/lib/core';
import javascript from 'highlight.js/lib/languages/javascript';
import typescript from 'highlight.js/lib/languages/typescript';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import json from 'highlight.js/lib/languages/json';
import xml from 'highlight.js/lib/languages/xml';
import css from 'highlight.js/lib/languages/css';
import bash from 'highlight.js/lib/languages/bash';
import sql from 'highlight.js/lib/languages/sql';
import java from 'highlight.js/lib/languages/java';
import cpp from 'highlight.js/lib/languages/cpp';
import csharp from 'highlight.js/lib/languages/csharp';
import go from 'highlight.js/lib/languages/go';
import yaml from 'highlight.js/lib/languages/yaml';
import markdown from 'highlight.js/lib/languages/markdown';

hljs.registerLanguage('javascript', javascript);
hljs.registerLanguage('js', javascript);
hljs.registerLanguage('typescript', typescript);
hljs.registerLanguage('ts', typescript);
hljs.registerLanguage('python', python);
hljs.registerLanguage('py', python);
hljs.registerLanguage('rust', rust);
hljs.registerLanguage('rs', rust);
hljs.registerLanguage('json', json);
hljs.registerLanguage('xml', xml);
hljs.registerLanguage('html', xml);
hljs.registerLanguage('css', css);
hljs.registerLanguage('bash', bash);
hljs.registerLanguage('shell', bash);
hljs.registerLanguage('sql', sql);
hljs.registerLanguage('java', java);
hljs.registerLanguage('cpp', cpp);
hljs.registerLanguage('c', cpp);
hljs.registerLanguage('csharp', csharp);
hljs.registerLanguage('cs', csharp);
hljs.registerLanguage('go', go);
hljs.registerLanguage('yaml', yaml);
hljs.registerLanguage('yml', yaml);
hljs.registerLanguage('markdown', markdown);
hljs.registerLanguage('md', markdown);

interface DetailPanelProps {
  item: ClipboardDetail | null;
  onDelete: (id: number) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
  privacyProtection?: boolean;
}

function formatFullTime(ts: number): string {
  const d = new Date(ts);
  return d.toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function getTypeLabel(type: string): string {
  switch (type) {
    case 'url': return '链接';
    case 'image': return '图片';
    case 'video': return '视频';
    case 'audio': return '音频';
    case 'color': return '颜色';
    case 'code': return '代码';
    case 'file': return '文件';
    case 'email': return '邮箱';
    case 'phone': return '电话';
    case 'rich_text': return '富文本';
    case 'other': return '其他';
    default: return '文本';
  }
}

function getTypeIcon(type: string) {
  switch (type) {
    case 'url':
      return <svg viewBox="0 0 24 24"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" /></svg>;
    case 'image':
      return <svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="2" /><circle cx="8.5" cy="8.5" r="1.5" /><polyline points="21 15 16 10 5 21" /></svg>;
    case 'video':
      return <svg viewBox="0 0 24 24"><polygon points="5 3 19 12 5 21 5 3" /></svg>;
    case 'audio':
      return <svg viewBox="0 0 24 24"><path d="M9 18V5l12-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="18" cy="16" r="3" /></svg>;
    case 'color':
      return <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" /><circle cx="12" cy="12" r="4" /></svg>;
    case 'code':
      return <svg viewBox="0 0 24 24"><polyline points="16 18 22 12 16 6" /><polyline points="8 6 2 12 8 18" /></svg>;
    case 'file':
      return <svg viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" /></svg>;
    case 'email':
      return <svg viewBox="0 0 24 24"><path d="M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z" /><polyline points="22,6 12,13 2,6" /></svg>;
    case 'phone':
      return <svg viewBox="0 0 24 24"><path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z" /></svg>;
    case 'other':
      return <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /><circle cx="5" cy="12" r="1" /></svg>;
    default:
      return <svg viewBox="0 0 24 24"><polyline points="4 7 4 4 20 4 20 7" /><line x1="9" y1="20" x2="15" y2="20" /><line x1="12" y1="4" x2="12" y2="20" /></svg>;
  }
}

function isImagePath(content: string): boolean {
  return /\.(png|jpg|jpeg|bmp|webp|gif|svg|tiff?)$/i.test(content);
}

function CodeBlock({ content }: { content: string }) {
  const codeRef = useRef<HTMLElement>(null);
  const [copied, setCopied] = useState(false);
  const [wrap, setWrap] = useState(false);

  useEffect(() => {
    if (codeRef.current) {
      delete codeRef.current.dataset.highlighted;
      codeRef.current.textContent = content;
      hljs.highlightElement(codeRef.current);
    }
  }, [content]);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(content);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const detected = hljs.highlightAuto(content, [
    'javascript', 'typescript', 'python', 'rust',
    'json', 'html', 'css', 'bash', 'sql', 'java',
    'cpp', 'csharp', 'go', 'yaml', 'markdown'
  ]);

  return (
    <div className="code-block">
      <div className="code-header">
        <span className="code-lang">{detected.language || 'code'}</span>
        <div className="code-header-actions">
          <button className={`code-action-btn${wrap ? ' active' : ''}`} onClick={() => setWrap(w => !w)} title={wrap ? '取消换行' : '自动换行'}>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M3 6h18" /><path d="M3 12h15a3 3 0 1 1 0 6h-4" /><polyline points="14 15 11 18 14 21" />
            </svg>
          </button>
          <button className="code-action-btn" onClick={handleCopy} title="复制">
            {copied ? (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="20 6 9 17 4 12" />
              </svg>
            ) : (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
              </svg>
            )}
          </button>
        </div>
      </div>
      <pre className={`code-pre${wrap ? ' wrap' : ''}`}>
        <code ref={codeRef} className={`hljs language-${detected.language || 'plaintext'}`}>
          {content}
        </code>
      </pre>
    </div>
  );
}

export default function DetailPanel({ item, onDelete, onTogglePin, onUpdateTags, privacyProtection }: DetailPanelProps) {
  const [revealed, setRevealed] = useState(false);
  const [webPreview, setWebPreview] = useState(false);

  // Reset state when item changes
  useEffect(() => { setRevealed(false); setWebPreview(false); }, [item?.id]);

  const isSensitive = item ? (item.is_sensitive || isSensitiveEntry(item.tags)) : false;
  const shouldMask = privacyProtection && isSensitive && !revealed;
  const [tagInput, setTagInput] = useState('');

  const handleAddTag = () => {
    if (!item || !tagInput.trim()) return;
    const newTag = tagInput.trim();
    if (item.tags.includes(newTag)) return;
    const newTags = [...item.tags, newTag];
    onUpdateTags?.(item.id, newTags);
    setTagInput('');
  };

  const handleRemoveTag = (tag: string) => {
    if (!item) return;
    const newTags = item.tags.filter(t => t !== tag);
    onUpdateTags?.(item.id, newTags);
  };
  if (!item) {
    return (
      <div className="detail-pane">
        <div className="detail-body" style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <div className="empty-state">
            <svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
            <p>选择一条记录查看详情</p>
          </div>
        </div>
      </div>
    );
  }

  const isImage = item.content_type === 'image' || isImagePath(item.content);
  const imageSrc = useImageSrc(isImage && !item.content.startsWith('data:') ? item.content : null);

  return (
    <div className="detail-pane">
      <div className="detail-header">
        <div className="detail-type">
          {getTypeIcon(item.content_type)}
          <span>{getTypeLabel(item.content_type)}</span>
        </div>
        <div className="detail-actions">
          {item.content_type === 'url' && (
            <button
              className={webPreview ? 'active' : ''}
              title={webPreview ? '关闭网页预览' : '网页预览'}
              onClick={() => setWebPreview(!webPreview)}
            >
              <svg viewBox="0 0 24 24"><rect x="2" y="3" width="20" height="14" rx="2" ry="2" /><line x1="8" y1="21" x2="16" y2="21" /><line x1="12" y1="17" x2="12" y2="21" /></svg>
            </button>
          )}
          <button title="打开" onClick={() => api.openContent(item.content, item.content_type)}>
            <svg viewBox="0 0 24 24"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /><polyline points="15 3 21 3 21 9" /><line x1="10" y1="14" x2="21" y2="3" /></svg>
          </button>
          <button title={item.is_pinned ? '取消置顶' : '置顶'} onClick={() => onTogglePin(item.id, !item.is_pinned)}>
            <svg viewBox="0 0 24 24"><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg>
          </button>
          <button title="删除" className="danger" onClick={() => onDelete(item.id)}>
            <svg viewBox="0 0 24 24"><polyline points="3 6 5 6 21 6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" /></svg>
          </button>
        </div>
      </div>

      <div className="detail-body">
        {shouldMask && (
          <div style={{
            display: 'flex', alignItems: 'center', justifyContent: 'space-between',
            padding: '8px 12px', marginBottom: 8, borderRadius: 'var(--radius-sm)',
            background: 'var(--bg-2)', fontSize: 12, color: 'var(--text-2)',
          }}>
            <span style={{ fontFamily: 'var(--font-mono)', letterSpacing: 1, opacity: 0.7 }}>
              {formatSensitivePreview(item.preview, item.content_type)} ({item.content.length} chars)
            </span>
            <button
              className="win-btn"
              style={{ fontSize: 11, padding: '2px 8px' }}
              onClick={() => setRevealed(true)}
            >
              👁 显示
            </button>
          </div>
        )}
        {(shouldMask) ? null : (
        <>
        {item.content_type === 'url' ? (
          <UrlPreview url={item.content} linkTitle={item.link_title} faviconUrl={item.favicon_url} webPreview={webPreview} />
        ) : isImage ? (
          <div className="prev-box" style={{ padding: 0, overflow: 'hidden', textAlign: 'center' }}>
            <img
              src={
                item.content.startsWith('data:')
                  ? item.content
                  : (imageSrc || item.content)
              }
              alt="clipboard image"
              style={{ maxWidth: '100%', maxHeight: 300, borderRadius: 'var(--radius-sm)', display: 'block', margin: '0 auto' }}
            />
          </div>
        ) : item.content_type === 'color' ? (
          <div style={{ textAlign: 'center' }}>
            <div style={{
              width: '100%', height: 80, borderRadius: 'var(--radius)',
              background: item.content, border: '1px solid var(--border)', marginBottom: 10,
            }} />
            <div className="prev-box" style={{ textAlign: 'center', fontFamily: 'var(--font-mono)', fontSize: 14 }}>
              {item.content}
            </div>
          </div>
        ) : item.content_type === 'email' ? (
          <div className="prev-box" style={{ textAlign: 'center' }}>
            <a href={`mailto:${item.content}`} style={{ fontSize: 18, color: 'var(--accent)' }}>
              ✉️ {item.content}
            </a>
          </div>
        ) : item.content_type === 'phone' ? (
          <div className="prev-box" style={{ textAlign: 'center' }}>
            <a href={`tel:${item.content}`} style={{ fontSize: 18, color: 'var(--accent)' }}>
              📞 {item.content}
            </a>
          </div>
        ) : item.content_type === 'code' ? (
          <CodeBlock content={item.content} />
        ) : item.content_type === 'rich_text' && item.html_content ? (
          <RichTextPreview html={item.html_content} />
        ) : (
          <div className="prev-box">
            {item.content}
          </div>
        )}
        </>
        )}

        <div className="meta-tbl">
          <div className="meta-row">
            <div className="meta-key">类型</div>
            <div className="meta-val">{getTypeLabel(item.content_type)}</div>
          </div>
          <div className="meta-row">
            <div className="meta-key">来源应用</div>
            <div className="meta-val">
              <AppIcon app={item.source_app} size={14} />
              {item.source_app || '未知'}
            </div>
          </div>
          <div className="meta-row">
            <div className="meta-key">创建时间</div>
            <div className="meta-val">{formatFullTime(item.timestamp)}</div>
          </div>
          {!isImage && item.content_type !== 'url' && item.content_type !== 'email' && item.content_type !== 'phone' && (
            <>
              <div className="meta-row">
                <div className="meta-key">字符数</div>
                <div className="meta-val">{item.content.length}</div>
              </div>
              <div className="meta-row">
                <div className="meta-key">行数</div>
                <div className="meta-val">{item.content.split('\n').length}</div>
              </div>
            </>
          )}
          {item.content_type === 'url' && (
            <div className="meta-row">
              <div className="meta-key">域名</div>
              <div className="meta-val">{(() => {
                try { return new URL(item.content).hostname; }
                catch { return item.content; }
              })()}</div>
            </div>
          )}
          {isImage && !item.content.startsWith('data:') && (
            <div className="meta-row">
              <div className="meta-key">文件路径</div>
              <div className="meta-val" style={{ fontSize: 10, wordBreak: 'break-all' }}>{item.content}</div>
            </div>
          )}
          <div className="meta-row">
            <div className="meta-key">使用次数</div>
            <div className="meta-val">{item.use_count}</div>
          </div>
        </div>

        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
          {item.tags.map(tag => (
            <span key={tag} className="detail-tag" style={{ cursor: 'pointer' }} onClick={() => handleRemoveTag(tag)}>
              {tag} ×
            </span>
          ))}
          <input
            className="tag-input"
            placeholder="添加标签..."
            value={tagInput}
            onChange={e => setTagInput(e.target.value)}
            onKeyDown={e => { if (e.key === 'Enter') handleAddTag(); }}
          />
        </div>
      </div>
    </div>
  );
}
