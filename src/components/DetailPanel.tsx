import { useState, useEffect, useRef } from 'react';
import { Link2, Image, Video, Music, Palette, Code2, File, Mail, Phone, MoreHorizontal, Type, Eye, ClipboardCopy, Check, Pin, Trash2, ExternalLink, Monitor, WrapText } from 'lucide-react';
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
  const size = 16;
  switch (type) {
    case 'url': return <Link2 size={size} />;
    case 'image': return <Image size={size} />;
    case 'video': return <Video size={size} />;
    case 'audio': return <Music size={size} />;
    case 'color': return <Palette size={size} />;
    case 'code': return <Code2 size={size} />;
    case 'file': return <File size={size} />;
    case 'email': return <Mail size={size} />;
    case 'phone': return <Phone size={size} />;
    case 'other': return <MoreHorizontal size={size} />;
    default: return <Type size={size} />;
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
            <WrapText size={13} />
          </button>
          <button className="code-action-btn" onClick={handleCopy} title="复制">
            {copied ? <Check size={13} /> : <ClipboardCopy size={13} />}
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
            <ClipboardCopy size={48} strokeWidth={1.2} />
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
              <Monitor size={14} />
            </button>
          )}
          <button title="打开" onClick={() => api.openContent(item.content, item.content_type)}>
            <ExternalLink size={14} />
          </button>
          <button title={item.is_pinned ? '取消置顶' : '置顶'} onClick={() => onTogglePin(item.id, !item.is_pinned)}>
            <Pin size={14} />
          </button>
          <button title="删除" className="danger" onClick={() => onDelete(item.id)}>
            <Trash2 size={14} />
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
              <Eye size={12} /> 显示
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
            <a href={`mailto:${item.content}`} style={{ fontSize: 18, color: 'var(--accent)', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8 }}>
              <Mail size={18} /> {item.content}
            </a>
          </div>
        ) : item.content_type === 'phone' ? (
          <div className="prev-box" style={{ textAlign: 'center' }}>
            <a href={`tel:${item.content}`} style={{ fontSize: 18, color: 'var(--accent)', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8 }}>
              <Phone size={18} /> {item.content}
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
