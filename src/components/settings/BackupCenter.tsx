// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { relaunch } from '@tauri-apps/plugin-process';
import * as api from '../../hooks/useApi';
import type { Settings } from '../../types';

const labels: Record<api.BackupKind | 'snapshot', string> = {
  snapshot: '清理前快照', manual: '手动', auto: '每日', upgrade: '升级前', restore: '恢复前',
  daily: '云端每日', cloud: '云端手动', legacy: '旧版云备份',
};
const date = (ms: number) => new Date(ms).toLocaleString('zh-CN', { hour12: false });
const message = (e: unknown) => e instanceof Error ? e.message : String(e);

export function BackupCenter({ open, settings, configure }: {
  open: boolean; settings: Settings; configure: () => void;
}) {
  const [status, setStatus] = useState<api.BackupStatus>();
  const [snapshots, setSnapshots] = useState<api.SnapshotInfo[]>([]);
  const [points, setPoints] = useState<api.BackupPoint[]>();
  const [cloud, setCloud] = useState(false);
  const [selection, select] = useState('');
  const [busy, setBusy] = useState('');
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const [password, setPassword] = useState('');
  const [repeat, setRepeat] = useState('');
  const [restored, setRestored] = useState(false);
  const configured = !!(settings.webdav_url && settings.webdav_username && settings.webdav_password);
  const refresh = useCallback(() => api.backupStatus().then(setStatus).catch(e => setError(message(e))), []);
  useEffect(() => {
    if (!open) { setPassword(''); setRepeat(''); return; }
    void refresh();
    void api.listLocalSnapshots().then(setSnapshots).catch(e => setError(message(e)));
    const off = listen('backup-center-changed', () => { void refresh(); });
    return () => { void off.then(fn => fn()); };
  }, [open, refresh]);
  useEffect(() => {
    setPoints(undefined); select(''); setPassword(''); setRepeat('');
  }, [settings.webdav_url, settings.webdav_username, settings.webdav_password]);

  const list = cloud ? points : [...(status?.points ?? []), ...snapshots.map(s => ({
    name: s.path, kind: 'snapshot' as const, time: s.modified_at, size: s.size, count: s.entry_count,
  }))].sort((a, b) => b.time - a.time);
  const selected = list?.find(p => p.name === selection);
  const locked = !!busy || restored;
  async function run(label: string, work: () => Promise<void>, done = '') {
    if (locked) return;
    setBusy(label); setError(''); setNotice('');
    try {
      await work();
      setNotice(done);
      await refresh();
    } catch (e) { setError(message(e)); }
    finally { setBusy(''); }
  }
  function upload(auto: boolean) {
    if (!status) return;
    if (password.trim().length < 12 || password === settings.webdav_password) {
      setError('请使用独立的备份密码，至少 12 位，不能与应用密码相同。'); return;
    }
    if (password !== repeat) { setError('两次输入的备份密码不一致。'); return; }
    if (!window.confirm((auto ? '开启每日云备份？本设备只保留最近 7 份自动云备份。' : '立即上传加密备份？') +
      '\n\n完整备份包含历史、敏感记录、附件、短语和账户设置。请妥善保存备份密码，遗失后无法找回。')) return;
    void run(auto ? '正在设置每日备份…' : '正在加密并上传…', async () => {
      if (auto) await api.configureBackup(true, true, password);
      else await api.backupNow('cloud', password);
      setPassword(''); setRepeat(''); setPoints(undefined);
    }, auto ? '已开启每日备份，后台将在下一次检查时上传。' : '云备份已上传，文件大小校验通过。');
  }
  function restore() {
    if (!selected) return;
    if (cloud && selected.kind !== 'legacy' && !password) { setError('请输入创建这份备份时使用的密码。'); return; }
    if (selected.kind === 'snapshot') {
      if (!window.confirm('恢复 ' + date(selected.time) + ' 的数据库快照？将先创建完整保护备份，再替换数据库。快照不包含图片文件，当前附件目录保持不变。')) return;
      void run('正在恢复快照…', async () => {
        await api.restoreFromSnapshot(selected.name);
        setRestored(true);
      }, '恢复成功，请重启剪记。');
      return;
    }
    if (!window.confirm('恢复「' + labels[selected.kind] + (selected.time ? ' · ' + date(selected.time) : '') +
      '」？\n\n将先保护当前数据，再完整替换历史、附件、短语和设置。此后新增的记录仅保留在保护备份中。恢复完成后请重启。')) return;
    void run('正在校验和恢复…', async () => {
      await api.restorePoint(selected.name, cloud, password);
      setPassword(''); setRepeat(''); setRestored(true);
    }, '恢复成功，请重启剪记。');
  }
  return <div className="backup-center">
    <div className="setting-row">
      <div><div className="setting-label">本地每日备份</div>
        <div className="setting-sublabel">运行期间每 24 小时备份一次，保留最近 5 份。升级前和恢复前各保留 3 份。完整 ZIP 含账户设置，请保护好数据目录。</div>
      </div>
      <button className="win-btn" disabled={locked || !status || status.cloud} aria-pressed={!!status?.local}
        onClick={() => status && void run('正在保存…', () => api.configureBackup(!status.local, false))}>
        {status?.local ? '已开启' : '开启'}</button>
    </div>
    <div className="setting-row">
      <div><div className="setting-label">坚果云加密备份</div>
        <div className="setting-sublabel">{configured ? '使用 WebDAV 账号，保存到 ClipNoteBackups。' : '先配置坚果云 WebDAV 账号与应用密码。'}
          {status?.cloud && ' 每日随本地备份上传，本设备保留 7 份。'}
          {status?.lastUpload ? ' 上次自动上传 ' + date(status.lastUpload) : ''}</div></div>
      <button className="win-btn" disabled={locked} onClick={configure}>{configured ? '账号设置' : '去配置'}</button>
    </div>
    {configured && <div className="backup-fields">
      <div className="setting-sublabel">完整备份使用独立密码加密。跨 Windows 账户恢复时，原系统加密的敏感内容可能无法读取。应用密码不能替代备份密码。</div>
      <input className="win-input" type="password" autoComplete="off" aria-label="备份密码"
        placeholder="备份密码 · 上传至少 12 位，恢复只需填此项" disabled={locked}
        value={password} onChange={e => setPassword(e.target.value)} />
      <input className="win-input" type="password" autoComplete="off" aria-label="确认备份密码"
        placeholder="上传或开启自动备份时，再输入一次" disabled={locked}
        value={repeat} onChange={e => setRepeat(e.target.value)} />
      <div className="backup-actions">
        <button className="win-btn" disabled={locked || !status} onClick={() => upload(false)}>立即上传</button>
        {status?.cloud
          ? <button className="win-btn" disabled={locked} onClick={() => void run('正在关闭…', () => api.configureBackup(true, false), '已关闭自动上传，本地备份仍开启。')}>关闭自动上传</button>
          : <button className="win-btn" disabled={locked || !status} onClick={() => upload(true)}>开启每日云备份</button>}
      </div>
    </div>}
    {!configured && status?.cloud && <button className="win-btn" disabled={locked}
      onClick={() => void run('正在关闭…', () => api.configureBackup(true, false))}>关闭自动上传</button>}
    <div className="backup-fields">
      <div className="setting-label">恢复中心</div>
      <div className="backup-actions">
        <button className="win-btn" disabled={locked} onClick={() => void run('正在选择备份…', async () => {
          const path = await api.pickRestoreFile();
          if (!path || !window.confirm('从所选 ZIP 恢复？将先创建保护备份，再完整替换当前数据库和附件。恢复完成后请重启。')) return;
          setBusy('正在校验和恢复…');
          await api.restoreBackup(path);
          setRestored(true);
        })}>导入 ZIP</button>
        <button className="win-btn" aria-pressed={!cloud} disabled={locked} onClick={() => { setCloud(false); select(''); void refresh(); }}>本地版本</button>
        <button className="win-btn" aria-pressed={cloud} disabled={locked || !configured} onClick={() => {
          setCloud(true); select(''); setPoints(undefined);
          void run('正在查询云端…', async () => setPoints(await api.cloudPoints()));
        }}>{cloud ? '刷新云端' : '云端版本'}</button>
        <button className="win-btn" disabled={locked} onClick={() => void run('正在创建本地备份…', async () => {
          await api.backupNow('manual'); setCloud(false); select('');
        }, '已创建并校验本地备份。')}>立即本地备份</button>
      </div>
      {list?.length ? <>
        <select className="win-select" aria-label="选择恢复版本" value={selection} disabled={locked} onChange={e => select(e.target.value)}>
          <option value="">选择恢复版本 · 共 {list.length} 份</option>
          {list.map(p => <option value={p.name} key={p.name}>
            {labels[p.kind]}{p.kind === 'snapshot' ? ' · ' + p.count + ' 条' : ''}{p.time ? ' · ' + date(p.time) : ''}{p.size ? ' · ' + (p.size / 1048576).toFixed(1) + ' MiB' : ''}
          </option>)}
        </select>
        {selected && <div className="setting-sublabel">{selected.name}</div>}
        <button className="win-btn" disabled={locked || !selected} onClick={restore}>恢复所选版本</button>
      </> : list && <div className="setting-sublabel">暂无{cloud ? '云端' : '本地'}版本</div>}
      <div className="setting-sublabel">清理前快照只包含数据库。完整 ZIP 可在「数据管理」导出，手动备份不会自动删除。</div>
      {status?.error && <div role="alert">上次自动备份失败 · {status.error}</div>}
      {error && <div role="alert">{error}</div>}
      {(busy || notice) && <div role="status">{busy || notice}</div>}
      {restored && <button className="win-btn accent" onClick={() => void relaunch().catch(e => setError(message(e)))}>重启剪记</button>}
    </div>
  </div>;
}
