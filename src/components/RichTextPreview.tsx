import { useState, useMemo } from 'react';
import { ClipboardCopy, Eye, WrapText } from 'lucide-react';
import { repairHtml, sanitizeHtml } from '../utils/repairHtml';

interface RichTextPreviewProps {
  html: string;
}

const IFRAME_STYLE = `
html { overflow-x: hidden !important; overflow-y: scroll !important; scrollbar-width: none !important; }
html::-webkit-scrollbar { display: none !important; }
* { max-width: 100% !important; box-sizing: border-box !important; }
body { font-family: system-ui, -apple-system, sans-serif; font-size: 13px; color: #222; margin: 8px; line-height: 1.5; overflow-wrap: break-word !important; word-break: break-word !important; }
div, p, span, li, td, th, blockquote { white-space: normal !important; overflow-wrap: break-word !important; word-break: break-word !important; }
table { border-collapse: collapse; width: 100% !important; }
td, th { border: 1px solid #ddd; padding: 4px 8px; }
img { max-width: 100% !important; height: auto !important; }
a { color: #2f6fed; }
blockquote { border-left: 3px solid #ddd; margin: 8px 0; padding-left: 12px; color: #666; }
pre { background: #f5f5f5; padding: 8px; border-radius: 4px; white-space: pre-wrap !important; word-break: break-all !important; overflow-wrap: break-word !important; }
code { background: #f5f5f5; padding: 1px 4px; border-radius: 3px; font-size: 12px; word-break: break-all !important; }
`;

export default function RichTextPreview({ html }: RichTextPreviewProps) {
  const [showSource, setShowSource] = useState(false);
  const [wrap, setWrap] = useState(true);

  const safeHtml = useMemo(() => {
    const repaired = repairHtml(html);
    const safe = sanitizeHtml(repaired);
    return `<!DOCTYPE html><html><head><style>${IFRAME_STYLE}</style></head><body>${safe}</body></html>`;
  }, [html]);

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
              <ClipboardCopy size={13} />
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
