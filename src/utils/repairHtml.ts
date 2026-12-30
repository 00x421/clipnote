// SPDX-License-Identifier: GPL-3.0-or-later
/// Strip Office/IE conditional comments: <!--[if ...]>...<![endif]-->
const CONDITIONAL_COMMENT_RE = /<!--\[if\s[\s\S]*?<!\[endif\]-->/gi;

/// Remove Office namespace elements: <o:p>, <v:shape>, <w:wordDocument>, etc.
const OFFICE_NS_RE = /<\/?(?:o|v|w|m|st\d?):[^>]*>/gi;

/// Remove mso-* CSS properties
const MSO_CSS_RE = /mso-[^;:"]*:[^;"]*;?/gi;

/// Remove <script> tags and their content
const SCRIPT_RE = /<script[\s\S]*?<\/script>/gi;

const FRAGMENT_MARKERS_RE = /<!--(?:Start|End)Fragment-->/g;

export function repairHtml(raw: string): string {
  let html = raw;

  // If it has a CF_HTML header, extract just the fragment
  if (/^Version:\d+\.\d+/.test(html)) {
    // Try extracting between fragment markers
    const startFrag = html.indexOf('<!--StartFragment-->');
    const endFrag = html.indexOf('<!--EndFragment-->');
    if (startFrag !== -1 && endFrag !== -1) {
      html = html.slice(startFrag + '<!--StartFragment-->'.length, endFrag);
    } else {
      // Fallback: try StartHTML/EndHTML offsets
      const startMatch = html.match(/StartHTML:(\d+)/);
      const endMatch = html.match(/EndHTML:(\d+)/);
      if (startMatch && endMatch) {
        const start = parseInt(startMatch[1]);
        const end = parseInt(endMatch[1]);
        if (end <= html.length && start < end) {
          html = html.slice(start, end);
        }
      }
    }
  }

  // Strip IE/Office conditional comments
  html = html.replace(CONDITIONAL_COMMENT_RE, '');

  // Remove Office namespace elements
  html = html.replace(OFFICE_NS_RE, '');

  // Remove mso-* CSS properties
  html = html.replace(MSO_CSS_RE, '');

  // Remove <script> tags
  html = html.replace(SCRIPT_RE, '');

  // Remove fragment markers
  html = html.replace(FRAGMENT_MARKERS_RE, '');

  return html.trim();
}

/// Sanitize HTML for safe rendering in iframe srcdoc.
/// Strips scripts and event handlers.
export function sanitizeHtml(html: string): string {
  let safe = html;
  // Remove event handler attributes
  safe = safe.replace(/\son\w+\s*=\s*("[^"]*"|'[^']*'|[^\s>]*)/gi, '');
  // Remove javascript: URLs
  safe = safe.replace(/href\s*=\s*["']javascript:[^"']*["']/gi, 'href="#"');
  // Remove <script> tags
  safe = safe.replace(SCRIPT_RE, '');
  return safe;
}

/// Shared body/document style for sandboxed rich-text preview iframes.
export const RICH_TEXT_IFRAME_STYLE = `
html { overflow-x: hidden !important; overflow-y: scroll !important; scrollbar-width: none !important; }
html::-webkit-scrollbar { display: none !important; }
* { max-width: 100% !important; box-sizing: border-box !important; }
body { font-family: system-ui, -apple-system, sans-serif; font-size: 13px; color: #222; margin: 8px; line-height: 1.5; overflow-wrap: break-word !important; word-break: break-word !important; }
div, p, span, li, td, th, blockquote { white-space: normal !important; overflow-wrap: break-word !important; word-break: break-word !important; }
table { border-collapse: collapse; width: 100% !important; }
td, th { border: 1px solid #ddd; padding: 4px 8px; }
img { max-width: 100% !important; height: auto !important; }
a { color: #546178; }
blockquote { border-left: 3px solid #ccc; margin: 8px 0; padding-left: 12px; color: #666; }
pre { background: #f0f1f3; padding: 8px; border-radius: 4px; white-space: pre-wrap !important; word-break: break-all !important; overflow-wrap: break-word !important; }
code { background: #f0f1f3; padding: 1px 4px; border-radius: 3px; font-size: 12px; word-break: break-all !important; }
`;

/// Build a complete document for an untrusted rich-text snippet to be shown
/// in a sandboxed <iframe srcDoc>. Sanitization here is defense-in-depth only:
/// the REAL security boundary is the iframe sandbox — renderers MUST use
/// `sandbox="allow-scripts"` (opaque origin) and NEVER inject this output into
/// the main document via dangerouslySetInnerHTML.
export function buildSandboxedSrcDoc(html: string): string {
  const safe = sanitizeHtml(repairHtml(html));
  return `<!DOCTYPE html><html><head><style>${RICH_TEXT_IFRAME_STYLE}</style></head><body>${safe}</body></html>`;
}
