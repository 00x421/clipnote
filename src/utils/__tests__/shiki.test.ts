// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { expect, it } from 'vitest';
import { highlightCode, highlightCodeSingle } from '../shiki';

it('loads the configured grammars on demand for preview and image export', async () => {
  for (const lang of [
    'javascript', 'typescript', 'python', 'rust', 'json', 'html', 'css', 'bash',
    'sql', 'java', 'cpp', 'csharp', 'go', 'yaml', 'markdown', 'xml', 'diff',
  ]) {
    const html = await highlightCode('test', lang);
    expect(html).toContain('github-dark');
    expect(html).toContain('test');
  }
  const exported = await highlightCodeSingle('const sample = 42', 'javascript', 'github-light');
  expect(exported).toContain('github-light');
  expect(exported).toContain('color:');
  const fallback = await highlightCode('<sample>', 'unknown');
  const preview = new DOMParser().parseFromString(fallback, 'text/html');
  expect(preview.querySelector('code')?.textContent).toBe('<sample>');
  expect(preview.querySelector('sample')).toBeNull();
}, 15000);
