// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { beforeEach, afterEach, expect, it, vi } from 'vitest';
import { BackupCenter } from '../BackupCenter';
import * as api from '../../../hooks/useApi';
import type { Settings } from '../../../types';

vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch: vi.fn() }));
vi.mock('../../../hooks/useApi', () => ({
  backupStatus: vi.fn(async () => ({ local: true, cloud: false, points: [] })),
  listLocalSnapshots: vi.fn(async () => [{ path: 'old.db', modified_at: 1, size: 100, entry_count: 91 }]),
  restoreFromSnapshot: vi.fn(), backupNow: vi.fn(), configureBackup: vi.fn(),
  cloudPoints: vi.fn(async () => []), pickRestoreFile: vi.fn(async () => null), restoreBackup: vi.fn(),
}));
let host: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
const click = (label: string) => act(async () => {
  const b = [...host.querySelectorAll('button')].find(el => el.textContent === label);
  expect(b).toBeDefined();
  b!.click();
});
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  host = document.createElement('div');
  root = createRoot(host);
  const settings = { webdav_url: 'https://example.org', webdav_username: 'test', webdav_password: 'app' } as Settings;
  await act(async () => root.render(createElement(BackupCenter, { open: true, settings, configure: vi.fn() })));
});
afterEach(() => {
  act(() => root.unmount());
  vi.restoreAllMocks();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it('keeps WebDAV offline on open and refuses an empty backup password', async () => {
  expect(api.cloudPoints).not.toHaveBeenCalled();
  await click('立即上传');
  expect(api.backupNow).not.toHaveBeenCalled();
  await click('开启每日云备份');
  expect(api.configureBackup).not.toHaveBeenCalled();
  await click('云端版本');
  expect(api.cloudPoints).toHaveBeenCalledTimes(1);
});

it('requires confirmation before a snapshot swap and offers restart only on success', async () => {
  const select = host.querySelector('select')!;
  expect(select.textContent).toContain('91 条');
  await act(async () => {
    select.value = 'old.db';
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  const confirm = vi.spyOn(window,'confirm').mockReturnValue(false);
  await click('恢复所选版本');
  expect(api.restoreFromSnapshot).not.toHaveBeenCalled();
  confirm.mockReturnValue(true);
  await click('恢复所选版本');
  expect(api.restoreFromSnapshot).toHaveBeenCalledWith('old.db');
  expect(host.textContent).toContain('重启剪记');
});

it('cancelling file selection leaves the database untouched', async () => {
  await click('导入 ZIP');
  expect(api.restoreBackup).not.toHaveBeenCalled();
  expect(host.textContent).not.toContain('恢复成功');
});
