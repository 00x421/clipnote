// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useMemo } from 'react';
import { Code2, Eye, WrapText } from 'lucide-react';
import { repairHtml, buildSandboxedSrcDoc } from '../utils/repairHtml';

interface RichTextPreviewProps {
  html: string;
}

export default function RichTextPreview({ html }: RichTextPreviewProps) {
  const [showSource, setShowSource] = useState(false);
  const [wrap, setWrap] = useState(true);

  // Sanitized document rendered inside a sandboxed iframe (opaque origin).
  // Never inject this into the main document.
  const safeHtml = useMemo(() => buildSandboxedSrcDoc(html), [html]);

  return (
    <div className="richtext-preview">
      <div className="richtext-toolbar">
        <span className="richtext-label">富文本</span>
        <div className="code-header-actions">
          {showSource && (
            <button
              className={`code-action-btn${wrap ? ' active' : ''}`}
              onClick={() => setWrap(w => !w)}
              title={wrap ? '取消换行' : '自动换行'}
            >
              <WrapText size={13} />
            </button>
          )}
          <button
            className={`code-action-btn${showSource ? ' active' : ''}`}
            onClick={() => setShowSource(s => !s)}
            title={showSource ? '渲染预览' : '查看源码'}
          >
            {showSource ? (
              <Code2 size={13} />
            ) : (
              <Eye size={13} />
            )}
          </button>
        </div>
      </div>
      {showSource ? (
        <pre className={`richtext-source${wrap ? ' wrap' : ''}`}>{repairHtml(html)}</pre>
      ) : (
        <iframe
          srcDoc={safeHtml}
          sandbox="allow-scripts"
          className="richtext-iframe"
          title="Rich Text Preview"
        />
      )}
    </div>
  );
}
