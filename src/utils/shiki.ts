import { createHighlighterCore, type HighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';

const LANG_NAMES = [
  'javascript', 'typescript', 'python', 'rust', 'json',
  'html', 'css', 'bash', 'sql', 'java', 'cpp', 'csharp',
  'go', 'yaml', 'markdown', 'xml', 'diff',
] as const;

let highlighterPromise: Promise<HighlighterCore> | null = null;

async function getHighlighter(): Promise<HighlighterCore> {
  if (!highlighterPromise) {
    const { bundledLanguages } = await import('shiki/langs');
    highlighterPromise = createHighlighterCore({
      themes: [
        import('shiki/themes/github-light.mjs'),
        import('shiki/themes/github-dark.mjs'),
      ],
      langs: LANG_NAMES.map(name => bundledLanguages[name]),
      engine: createOnigurumaEngine(import('shiki/wasm')),
    });
  }
  return highlighterPromise;
}

export async function highlightCodeSingle(code: string, lang: string, theme: 'github-light' | 'github-dark'): Promise<string> {
  const hl = await getHighlighter();
  const resolved = hl.getLoadedLanguages().includes(lang) ? lang : 'text';
  return hl.codeToHtml(code, { lang: resolved, theme });
}

export async function highlightCode(code: string, lang: string): Promise<string> {
  const hl = await getHighlighter();
  const resolved = hl.getLoadedLanguages().includes(lang) ? lang : 'text';
  return hl.codeToHtml(code, {
    lang: resolved,
    themes: { light: 'github-light', dark: 'github-dark' },
  });
}
