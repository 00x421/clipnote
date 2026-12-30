// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useMemo } from 'react';
import { ClipboardCopy, Check, WrapText } from 'lucide-react';

export function detectLanguage(content: string): string {
  const t = content.trim();
  if (!t) return 'text';

  if (/^[[{]/.test(t)) {
    try { JSON.parse(t); return 'json'; } catch {}
  }
  if (/^<(?:!DOCTYPE|html|[a-z][\w-]*(?:\s|>))/i.test(t)) return 'html';
  if (/^<\?xml/.test(t)) return 'xml';
  if (/@media|@import|@keyframes/.test(t) || /\{[^}]*:[^}]*;/.test(t)) {
    if (!/\b(function|const|let|var)\b/.test(t)) return 'css';
  }
  if (/^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|DROP|WITH)\b/i.test(t)) return 'sql';
  if (/^\s*(def |class |import |from \S+ import|if __name__|print\(|elif )/.test(t)) return 'python';
  if (/^package\s+\w+/m.test(t) && /\bfunc\b/.test(t)) return 'go';
  if (/\b(fn |let |mut |pub |impl |use |mod )\b/.test(t) && /::/.test(t)) return 'rust';
  if (/\bpublic\s+(class|interface|enum|static)\b/.test(t)) return 'java';
  if (/#include\s*[<"]/.test(t) || /\b(printf|scanf|malloc|sizeof)\b/.test(t)) return 'cpp';
  if (/\busing\s+System|namespace\s+\w+|\[Assembly/.test(t)) return 'csharp';
  if (/^#!\s*\/(bin\/|usr\/bin\/env\s+)(bash|sh|zsh)/.test(t) ||
      /^\s*(export |source |alias |echo )/.test(t.split('\n')[0])) return 'bash';
  if (/^---\s*$/m.test(t) && /^\s*[\w.-]+\s*:\s/m.test(t)) return 'yaml';
  if (/^#{1,6}\s/.test(t) || /\[.*\]\(.*\)/.test(t)) return 'markdown';
  if (/\b(interface|type)\s+\w+/.test(t) || /:\s*(string|number|boolean|void)\b/.test(t)) return 'typescript';
  if (/\b(const|let|var|function|class|import|export|require)\b/.test(t) ||
      /=>\s*[{(]/.test(t) || /\bconsole\.\w+/.test(t)) return 'javascript';

  return 'text';
}

export default function CodeBlock({ content }: { content: string }) {
  const [html, setHtml] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [wrap, setWrap] = useState(false);

  const lang = useMemo(() => detectLanguage(content), [content]);

  useEffect(() => {
    let cancelled = false;
    setHtml(null);
    import('../utils/shiki').then(({ highlightCode }) => highlightCode(content, lang)).then(result => {
      if (!cancelled) setHtml(result);
    }).catch((e) => { console.error('Shiki highlight failed:', e); });
    return () => { cancelled = true; };
  }, [content, lang]);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(content);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="code-block">
      <div className="code-header">
        <span className="code-lang">{lang === 'text' ? 'code' : lang}</span>
        <div className="code-header-actions">
          <button className={`code-action-btn${wrap ? ' active' : ''}`} onClick={() => setWrap(w => !w)} title={wrap ? '取消换行' : '自动换行'}>
            <WrapText size={13} />
          </button>
          <button className="code-action-btn" onClick={handleCopy} title="复制">
            {copied ? <Check size={13} /> : <ClipboardCopy size={13} />}
          </button>
        </div>
      </div>
      <div className={`code-pre${wrap ? ' wrap' : ''}`}>
        {html ? (
          <div dangerouslySetInnerHTML={{ __html: html }} />
        ) : (
          <pre><code>{content}</code></pre>
        )}
      </div>
    </div>
  );
}
