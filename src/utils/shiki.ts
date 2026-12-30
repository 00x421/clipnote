// SPDX-License-Identifier: GPL-3.0-or-later
import { createHighlighterCore, type HighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';

// Explicit imports keep unused bundled grammars out of the desktop installer.
const grammars = {
  javascript: () => import('shiki/langs/javascript.mjs'),
  typescript: () => import('shiki/langs/typescript.mjs'),
  python: () => import('shiki/langs/python.mjs'),
  rust: () => import('shiki/langs/rust.mjs'),
  json: () => import('shiki/langs/json.mjs'),
  html: () => import('shiki/langs/html.mjs'),
  css: () => import('shiki/langs/css.mjs'),
  bash: () => import('shiki/langs/bash.mjs'),
  sql: () => import('shiki/langs/sql.mjs'),
  java: () => import('shiki/langs/java.mjs'),
  cpp: () => import('shiki/langs/cpp.mjs'),
  csharp: () => import('shiki/langs/csharp.mjs'),
  go: () => import('shiki/langs/go.mjs'),
  yaml: () => import('shiki/langs/yaml.mjs'),
  markdown: () => import('shiki/langs/markdown.mjs'),
  xml: () => import('shiki/langs/xml.mjs'),
  diff: () => import('shiki/langs/diff.mjs'),
};

let highlighterPromise: Promise<HighlighterCore> | null = null;

async function getHighlighter(lang: string): Promise<HighlighterCore> {
  if (!highlighterPromise) {
    highlighterPromise = createHighlighterCore({
      themes: [
        import('shiki/themes/github-light.mjs'),
        import('shiki/themes/github-dark.mjs'),
      ],
      langs: [],
      engine: createOnigurumaEngine(import('shiki/wasm')),
    }).catch(error => {
      highlighterPromise = null;
      throw error;
    });
  }
  const hl = await highlighterPromise;
  if (Object.prototype.hasOwnProperty.call(grammars, lang) && !hl.getLoadedLanguages().includes(lang)) {
    await hl.loadLanguage(grammars[lang as keyof typeof grammars]);
  }
  return hl;
}

export async function highlightCodeSingle(code: string, lang: string, theme: 'github-light' | 'github-dark'): Promise<string> {
  const hl = await getHighlighter(lang);
  const resolved = hl.getLoadedLanguages().includes(lang) ? lang : 'text';
  return hl.codeToHtml(code, { lang: resolved, theme });
}

export async function highlightCode(code: string, lang: string): Promise<string> {
  const hl = await getHighlighter(lang);
  const resolved = hl.getLoadedLanguages().includes(lang) ? lang : 'text';
  return hl.codeToHtml(code, {
    lang: resolved,
    themes: { light: 'github-light', dark: 'github-dark' },
  });
}
