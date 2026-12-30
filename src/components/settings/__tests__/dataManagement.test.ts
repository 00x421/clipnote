// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { beforeEach, afterEach, expect, it, vi } from 'vitest';
import { DataManagementGroup } from '../DataManagementGroup';
import * as api from '../../../hooks/useApi';
import type { StorageStats } from '../../../hooks/useApi';

const progressListeners = vi.hoisted(
  () => ({}) as Record<string, (e: { payload: number }) => void>,
);
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, cb: (e: { payload: number }) => void) => {
    progressListeners[name] = cb;
    return () => {
      if (progressListeners[name] === cb) delete progressListeners[name];
    };
  }),
}));
vi.mock('../../../hooks/useApi', () => ({
  getDataPath: vi.fn(async () => 'C:/data'),
  openDataFolder: vi.fn(),
  pickDataFolder: vi.fn(async () => null),
  changeDataPath: vi.fn(),
  pickBackupPath: vi.fn(async () => null),
  createBackup: vi.fn(),
  getStorageStats: vi.fn(),
  clearHistory: vi.fn(async () => 7),
  clearTrash: vi.fn(async () => 5),
  cleanupOrphanAttachments: vi.fn(async () => 2),
  clearAllSnippets: vi.fn(async () => 34),
  clearAllFileFavorites: vi.fn(async () => 3),
  cleanupUnusedTags: vi.fn(async () => 1),
  cleanupOldBackups: vi.fn(async () => ({ removed: 2, freed_bytes: 10_000_000 })),
  cleanupCache: vi.fn(async () => ({ removed: 11, freed_bytes: 11_400 })),
  compactDatabase: vi.fn(async () => ({ before_bytes: 400_000, after_bytes: 250_000 })),
}));

function makeStats(overrides: Partial<StorageStats> = {}): StorageStats {
  return {
    data_dir: 'C:/data',
    total_bytes: 28_000_000,
    db_bytes: 260_000,
    history: {
      total: 32, pinned: 2, unpinned: 30, sensitive: 3,
      sensitive_unpinned: 3, sensitive_30d: 2, sensitive_90d: 1,
      older_30d: 7, older_90d: 4,
    },
    trash: { total: 5 },
    attachments: { files: 21, bytes: 7_718_000, orphan_files: 2, orphan_bytes: 40_000 },
    snippets: { total: 34, groups: 2 },
    files: { total: 3, groups: 1 },
    tags: { total: 4, unused: 1 },
    backups: {
      files: 5, bytes: 19_300_000, oldest_ms: Date.UTC(2026, 11, 18),
      keep3_files: 2, keep3_bytes: 10_000_000, days7_files: 1, days7_bytes: 5_000_000,
      snapshots: 2, snapshot_bytes: 500_000,
    },
    cache: { icon_files: 10, icon_bytes: 10_000, icon_unused: 3, icon_unused_bytes: 3_000, log_bytes: 1_400 },
    sync: { outbox: 0, applied: 12, tombstones: 3 },
    ...overrides,
  };
}

let host: HTMLDivElement;
let root: ReturnType<typeof createRoot>;

const button = (label: string) => {
  const b = [...host.querySelectorAll('button')].find(el => el.textContent === label);
  expect(b, `button ${label}`).toBeDefined();
  return b as HTMLButtonElement;
};
const click = async (label: string) => {
  const b = button(label);
  await act(async () => {
    b.click();
    await new Promise(r => setTimeout(r, 0));
  });
};
const clickEl = async (el: Element) => {
  await act(async () => {
    (el as HTMLElement).click();
    await new Promise(r => setTimeout(r, 0));
  });
};
const editPathButton = () =>
  host.querySelector('button[title="修改路径"]') as HTMLButtonElement;

async function mount(stats: StorageStats = makeStats()) {
  vi.mocked(api.getStorageStats).mockResolvedValue(stats);
  await act(async () => root.render(createElement(DataManagementGroup)));
}

beforeEach(() => {
  for (const key of Object.keys(progressListeners)) delete progressListeners[key];
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  host = document.createElement('div');
  document.body.appendChild(host);
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  vi.restoreAllMocks();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it('shows the storage breakdown and each cleanup row', async () => {
  await mount();
  const text = host.textContent ?? '';
  expect(text).toContain('存储占用');
  expect(text).toContain('26.7 MB');
  expect(text).toContain('剪贴板历史');
  expect(text).toContain('32 条');
  expect(text).toContain('置顶 2 条不会被清理');
  expect(text).toContain('可清理 2 个无引用文件');
  expect(text).toContain('5 条 · 超过 7 天的条目会一并清除');
  expect(text).toContain('34 条短语 · 2 个分组');
  expect(text).toContain('3 个收藏 · 1 个分组');
  expect(text).toContain('4 个标签 · 1 个未使用');
  expect(text).toContain('5 个备份');
  expect(text).toContain('清理前快照 2 份');
  expect(text).toContain('应用图标 10 个');
  expect(text).toContain('同步状态（只读）：待上传 0 · 已应用操作 12 · 删除标记 3');
  // Rows that still have something to clean are enabled.
  for (const label of ['清理历史…', '清理无引用附件', '清空回收站', '清空短语', '清空收藏', '清理未使用标签', '清理旧备份…', '清理缓存', '压缩数据库']) {
    expect(button(label).disabled, label).toBe(false);
  }
  expect(host.querySelector('.storage-bar')?.children.length).toBeGreaterThan(0);
});

it('refuses a cleanup when the confirm is declined and reports what went on accept', async () => {
  await mount();
  const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
  await click('清理无引用附件');
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(confirm.mock.calls[0][0]).toContain('2 个没有任何记录引用的附件文件');
  expect(api.cleanupOrphanAttachments).not.toHaveBeenCalled();

  confirm.mockReturnValue(true);
  vi.mocked(api.getStorageStats).mockClear();
  await click('清理无引用附件');
  expect(api.cleanupOrphanAttachments).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('已删除 2 个无引用附件');
  // The panel re-reads the stats so the freed space disappears from the rows.
  expect(api.getStorageStats).toHaveBeenCalledTimes(1);
});

it('history offers 30/90/all-unpinned choices and passes null for all', async () => {
  await mount();
  await click('清理历史…');
  const text = host.textContent ?? '';
  expect(text).toContain('30 天前（7 条）');
  expect(text).toContain('90 天前（4 条）');
  expect(text).toContain('全部未置顶（30 条）');

  const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);
  vi.mocked(api.clearHistory).mockResolvedValueOnce(7);
  await click('30 天前（7 条）');
  expect(api.clearHistory).toHaveBeenCalledWith(30);
  const prompt = confirm.mock.calls[0][0] as string;
  expect(prompt).toContain('永久删除 7 条30 天前的历史记录');
  expect(prompt).toContain('置顶的 2 条不会被清理');
  expect(prompt).toContain('其中标记为敏感的记录 2 条也会一并删除');
  expect(host.textContent).toContain('已删除 7 条历史记录');

  // All-unpinned sends null; 90-day sends 90.
  await click('清理历史…');
  await click('全部未置顶（30 条）');
  expect(api.clearHistory).toHaveBeenLastCalledWith(null);
});

it('backups chooser maps its two presets to the cleanup command', async () => {
  await mount();
  await click('清理旧备份…');
  expect(host.textContent).toContain('保留最近 3 份（删除 2 个）');
  expect(host.textContent).toContain('删除 7 天前的（1 个）');

  const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);
  await click('保留最近 3 份（删除 2 个）');
  expect(api.cleanupOldBackups).toHaveBeenCalledWith('keep3');
  expect(confirm.mock.calls[0][0]).toContain('保留最近 3 份托管备份');
  expect(host.textContent).toContain('已删除 2 个旧备份');
});

it('cache and database maintenance run without a confirm', async () => {
  await mount();
  const confirm = vi.spyOn(window, 'confirm');
  await click('清理缓存');
  expect(confirm).not.toHaveBeenCalled();
  expect(api.cleanupCache).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('已清理缓存（11 个文件');

  await click('压缩数据库');
  expect(confirm).not.toHaveBeenCalled();
  expect(api.compactDatabase).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('数据库已压缩');
});

it('disables a row whose selection is empty', async () => {
  await mount(makeStats({
    history: {
      total: 2, pinned: 2, unpinned: 0, sensitive: 0,
      sensitive_unpinned: 0, sensitive_30d: 0, sensitive_90d: 0,
      older_30d: 0, older_90d: 0,
    },
    trash: { total: 0 },
    attachments: { files: 1, bytes: 100, orphan_files: 0, orphan_bytes: 0 },
    tags: { total: 2, unused: 0 },
    cache: { icon_files: 0, icon_bytes: 0, icon_unused: 0, icon_unused_bytes: 0, log_bytes: 0 },
    backups: {
      files: 0, bytes: 0, oldest_ms: 0, keep3_files: 0, keep3_bytes: 0,
      days7_files: 0, days7_bytes: 0, snapshots: 0, snapshot_bytes: 0,
    },
  }));
  expect(button('清理历史…').disabled).toBe(true);
  expect(button('清理无引用附件').disabled).toBe(true);
  expect(button('清空回收站').disabled).toBe(true);
  expect(button('清理未使用标签').disabled).toBe(true);
  expect(button('清理旧备份…').disabled).toBe(true);
  expect(button('清理缓存').disabled).toBe(true);
  // Surfaces the states that still have something to clean.
  expect(button('清空短语').disabled).toBe(false);
  expect(button('清空收藏').disabled).toBe(false);
  expect(button('压缩数据库').disabled).toBe(false);
});

it('runs each data-path migration to completion and refreshes after it', async () => {
  vi.mocked(api.getDataPath)
    .mockResolvedValueOnce('D:/current')
    .mockResolvedValueOnce('D:/next1')
    .mockResolvedValueOnce('D:/next2');
  vi.mocked(api.pickDataFolder)
    .mockResolvedValueOnce('D:/next1')
    .mockResolvedValueOnce('D:/next2');
  vi.mocked(api.changeDataPath).mockResolvedValue('ok');
  vi.spyOn(window, 'confirm').mockReturnValue(true);
  await mount();
  expect(host.textContent).toContain('D:/current');

  // First migration: a fresh progress listener and a locked panel until 100%.
  await clickEl(editPathButton());
  await act(async () => { await new Promise(r => setTimeout(r, 0)); });
  expect(progressListeners['data-migration-progress']).toBeDefined();
  expect(button('备份').disabled).toBe(true);
  vi.mocked(api.getStorageStats).mockClear();
  await act(async () => {
    progressListeners['data-migration-progress']({ payload: 100 });
    await new Promise(r => setTimeout(r, 0));
  });
  await act(async () => { await new Promise(r => setTimeout(r, 0)); });
  expect(api.getStorageStats).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('D:/next1');
  expect(button('备份').disabled).toBe(false);

  // The second migration must not inherit the finished flag from the first:
  // nothing refreshes and every action stays locked until its own 100%.
  vi.mocked(api.getStorageStats).mockClear();
  await clickEl(editPathButton());
  await act(async () => { await new Promise(r => setTimeout(r, 0)); });
  expect(progressListeners['data-migration-progress']).toBeDefined();
  expect(api.getDataPath).toHaveBeenCalledTimes(2); // mount + first migration only
  expect(api.getStorageStats).not.toHaveBeenCalled();
  expect(host.textContent).not.toContain('D:/next2');
  expect(button('备份').disabled).toBe(true);
  expect(button('压缩数据库').disabled).toBe(true);

  await act(async () => {
    progressListeners['data-migration-progress']({ payload: 100 });
    await new Promise(r => setTimeout(r, 0));
  });
  await act(async () => { await new Promise(r => setTimeout(r, 0)); });
  expect(api.getStorageStats).toHaveBeenCalledTimes(1);
  expect(host.textContent).toContain('D:/next2');
  expect(button('备份').disabled).toBe(false);
});
