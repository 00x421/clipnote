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
