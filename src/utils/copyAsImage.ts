// SPDX-License-Identifier: GPL-3.0-or-later
import html2canvas from 'html2canvas';
import { detectLanguage } from '../components/CodeBlock';

function escapeHtml(str: string): string {
  return str.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function isDarkMode(): boolean {
  return document.documentElement.classList.contains('dark');
}

export async function copyContentAsImage(
  content: string,
  contentType: string,
): Promise<boolean> {
  const dark = isDarkMode();
  const theme = dark ? 'github-dark' : 'github-light';
  const bg = dark ? '#0d1117' : '#f6f8fa';
  const muted = dark ? '#8b949e' : '#656d76';
  const monoFont = "'JetBrains Mono','Fira Code','Cascadia Code','SF Mono',monospace";

  const wrapper = document.createElement('div');
  wrapper.style.cssText = 'position:fixed;left:-9999px;top:0;z-index:-1;';

  const card = document.createElement('div');
  card.style.cssText = `background:${bg};border-radius:12px;padding:20px;max-width:800px;min-width:200px;`;

  if (contentType === 'code') {
    const { highlightCodeSingle } = await import('./shiki');
    const lang = detectLanguage(content);
    let html = await highlightCodeSingle(content, lang, theme);
    html = html.replace(/style="background-color:[^"]*"/, 'style="background-color:transparent"');

    card.innerHTML = `
      <div style="color:${muted};font-size:11px;font-family:${monoFont};text-transform:uppercase;letter-spacing:0.08em;margin-bottom:12px;">
        ${lang === 'text' ? 'code' : lang}
      </div>
      <div style="font-family:${monoFont};font-size:13px;line-height:1.7;">
        ${html}
      </div>
    `;
  } else {
    const textColor = dark ? '#c9d1d9' : '#24292f';
    card.innerHTML = `
      <div style="font-family:system-ui,-apple-system,sans-serif;font-size:14px;line-height:1.7;color:${textColor};white-space:pre-wrap;word-break:break-word;">
        ${escapeHtml(content)}
      </div>
    `;
  }

  wrapper.appendChild(card);
  document.body.appendChild(wrapper);

  try {
    const canvas = await html2canvas(card, {
      scale: 2,
      backgroundColor: null,
      logging: false,
      useCORS: true,
    });

    return new Promise((resolve) => {
      canvas.toBlob(async (blob) => {
        if (!blob) { resolve(false); return; }
        try {
          await navigator.clipboard.write([
            new ClipboardItem({ 'image/png': blob }),
          ]);
          resolve(true);
        } catch {
          resolve(false);
        }
      }, 'image/png');
    });
  } finally {
    document.body.removeChild(wrapper);
  }
}
