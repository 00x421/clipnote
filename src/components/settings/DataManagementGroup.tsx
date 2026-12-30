// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useCallback, type ReactNode } from 'react';
import {
  Archive, Database, Download, FileText, FolderOpen, HardDrive, History,
  Image as ImageIcon, Pencil, RefreshCw, Sparkles, Tag, Trash2,
} from 'lucide-react';
import * as api from '../../hooks/useApi';
import type { StorageStats } from '../../hooks/useApi';
import { formatBytes } from '../../utils/formatBytes';

function useProgress(eventName: string, active: boolean) {
  const [progress, setProgress] = useState(0);
  const [done, setDone] = useState(false);

  useEffect(() => {
    if (!active) {
      // A finished run must not leave `done` behind: the next run would look
      // complete the moment it starts, and the migration effect keys on it.
      setProgress(0);
      setDone(false);
      return;
    }
    setProgress(0);
    setDone(false);
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    import('@tauri-apps/api/event').then(({ listen }) =>
      listen<number>(eventName, (e) => {
        setProgress(e.payload);
        if (e.payload >= 100) setDone(true);
      })
    ).then(fn => {
      // The effect may be cleaned up before the dynamic import resolves;
      // register-then-remove so no listener outlives the operation.
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [active, eventName]);

  return { progress, done };
}

/** Days for the history sweep: 30 / 90, or null for every unpinned entry. */
type HistoryDays = 30 | 90 | null;
/** Preset chosen in the backups chooser. */
type BackupMode = 'keep3' | 'days7';

function fmtDate(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

function StorageRow({ icon, title, sub, children }: {
  icon: ReactNode;
  title: string;
  sub: string;
  children: ReactNode;
}) {
  return (
    <div className="setting-row storage-row">
      <div className="storage-row-main">
        <span className="setting-row-icon">{icon}</span>
        <div>
          <div className="setting-label">{title}</div>
          <div className="setting-sublabel">{sub}</div>
        </div>
      </div>
      {children}
    </div>
  );
}

export function DataManagementGroup() {
  const [dataPath, setDataPath] = useState('');
  const [migrating, setMigrating] = useState(false);
  const [backupBusy, setBackupBusy] = useState(false);
  const [backupDone, setBackupDone] = useState(false);

  const [stats, setStats] = useState<StorageStats | null>(null);
  const [statsFailed, setStatsFailed] = useState(false);
  const [statsLoading, setStatsLoading] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState('');
  const [openChoices, setOpenChoices] = useState<'history' | 'backups' | null>(null);

  const migration = useProgress('data-migration-progress', migrating);
  const backupProg = useProgress('backup-progress', backupBusy);

  useEffect(() => { api.getDataPath().then(setDataPath).catch(() => setDataPath('未知')); }, []);

  const refreshStats = useCallback(async () => {
    setStatsLoading(true);
    try {
      setStats(await api.getStorageStats());
      setStatsFailed(false);
    } catch {
      // safeInvoke already reported the failure through the app-error toast.
      setStatsFailed(true);
    } finally {
      setStatsLoading(false);
    }
  }, []);

  // A finished migration moves the data directory; reload the path and the
  // breakdown so the panel describes the destination folder, not the old one.
  useEffect(() => {
    if (!migrating || !migration.done) return;
    setMigrating(false);
    api.getDataPath().then(setDataPath);
    void refreshStats();
  }, [migrating, migration.done, refreshStats]);

  useEffect(() => { void refreshStats(); }, [refreshStats]);

  const handleChangePath = useCallback(async () => {
    try {
      const newPath = await api.pickDataFolder();
      if (!newPath || newPath === dataPath) return;
      if (!window.confirm(`确定将数据迁移到以下路径吗？\n\n${newPath}\n\n迁移过程中将暂停剪贴板监听。`)) return;
      setMigrating(true);
      await api.changeDataPath(newPath);
    } catch {
      setMigrating(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '迁移失败，已恢复原路径' }));
    }
  }, [dataPath]);

  const handleBackup = useCallback(async () => {
    try {
      const path = await api.pickBackupPath();
      if (!path) return;
      setBackupBusy(true);
      setBackupDone(false);
      await api.createBackup(path);
      setBackupBusy(false);
      setBackupDone(true);
      setTimeout(() => setBackupDone(false), 3000);
    } catch {
      setBackupBusy(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '备份失败' }));
    }
  }, []);

  /** Run one cleanup, then re-read the stats so the panel shows the result. */
  const runCleanup = useCallback(async (key: string, action: () => Promise<string>) => {
    setBusy(key);
    setNotice('');
    try {
      setNotice(await action());
      setOpenChoices(null);
    } catch {
      // safeInvoke already reported the failure; the stats refresh below still
      // tells the truth about what is left.
    } finally {
      setBusy(null);
      void refreshStats();
    }
  }, [refreshStats]);

  const clearHistory = useCallback((days: HistoryDays) => {
    if (!stats) return;
    const count = days === null ? stats.history.unpinned : days === 30 ? stats.history.older_30d : stats.history.older_90d;
    if (count === 0) return;
    const scope = days === null ? '全部未置顶的' : `${days} 天前的`;
    const sensitive = days === null
      ? stats.history.sensitive_unpinned
      : days === 30 ? stats.history.sensitive_30d : stats.history.sensitive_90d;
    const notes: string[] = [];
    if (stats.history.pinned > 0) notes.push(`置顶的 ${stats.history.pinned} 条不会被清理。`);
    if (sensitive > 0) notes.push(`其中标记为敏感的记录 ${sensitive} 条也会一并删除。`);
    const text = [
      `永久删除 ${count} 条${scope}历史记录？`,
      ...notes,
      '',
      '不经过回收站，无法撤销。清理前会自动保存一份数据库快照（不含图片附件）。',
    ].join('\n');
    if (!window.confirm(text)) return;
    void runCleanup('history', async () => `已删除 ${await api.clearHistory(days)} 条历史记录`);
  }, [stats, runCleanup]);

  const cleanOrphans = useCallback(() => {
    if (!stats || stats.attachments.orphan_files === 0) return;
    const { orphan_files, orphan_bytes } = stats.attachments;
    if (!window.confirm(`删除 ${orphan_files} 个没有任何记录引用的附件文件（${formatBytes(orphan_bytes)}）？\n\n只删除历史和回收站都不再引用的文件，正在使用的图片不受影响。`)) return;
    void runCleanup('attachments', async () => `已删除 ${await api.cleanupOrphanAttachments()} 个无引用附件`);
  }, [stats, runCleanup]);

  const clearTrash = useCallback(() => {
    if (!stats || stats.trash.total === 0) return;
    if (!window.confirm(`彻底删除回收站中的 ${stats.trash.total} 条记录？\n\n包括超过 7 天的条目；不再被引用的图片附件会一并删除。清理前会自动保存数据库快照。`)) return;
    void runCleanup('trash', async () => `已清空回收站（${await api.clearTrash()} 条）`);
  }, [stats, runCleanup]);

  const clearSnippets = useCallback(() => {
    if (!stats || (stats.snippets.total === 0 && stats.snippets.groups === 0)) return;
    if (!window.confirm(`删除全部 ${stats.snippets.total} 条快捷短语和 ${stats.snippets.groups} 个分组？\n\n不经过回收站，无法撤销。清理前会自动保存数据库快照。`)) return;
    void runCleanup('snippets', async () => `已清空快捷短语（共删除 ${await api.clearAllSnippets()} 条短语与分组）`);
  }, [stats, runCleanup]);

  const clearFavorites = useCallback(() => {
    if (!stats || (stats.files.total === 0 && stats.files.groups === 0)) return;
    if (!window.confirm(`清空 ${stats.files.total} 个文件收藏和 ${stats.files.groups} 个分组？\n\n只删除收藏记录，不会删除磁盘上的原文件。清理前会自动保存数据库快照。`)) return;
    void runCleanup('files', async () => `已清空文件收藏（共删除 ${await api.clearAllFileFavorites()} 条收藏与分组）`);
  }, [stats, runCleanup]);

  const cleanUnusedTags = useCallback(() => {
    if (!stats || stats.tags.unused === 0) return;
    if (!window.confirm(`删除 ${stats.tags.unused} 个没有任何记录使用的标签？\n\n只删除标签本身（名称、颜色、排序），不影响记录内容；内置的 sensitive / 密码 标签不会被清理。清理前会自动保存数据库快照。`)) return;
    void runCleanup('tags', async () => `已清理 ${await api.cleanupUnusedTags()} 个未使用标签`);
  }, [stats, runCleanup]);

  const cleanOldBackups = useCallback((mode: BackupMode) => {
    if (!stats) return;
    const files = mode === 'keep3' ? stats.backups.keep3_files : stats.backups.days7_files;
    const bytes = mode === 'keep3' ? stats.backups.keep3_bytes : stats.backups.days7_bytes;
    if (files === 0) return;
    const what = mode === 'keep3' ? '只保留最近 3 份托管备份，其余删除' : '删除 7 天前的托管备份';
    if (!window.confirm(`${what}：将删除 ${files} 个备份（释放 ${formatBytes(bytes)}）？\n\n只删除自动、升级前、恢复前等托管备份；手动导出的备份永不在此处删除，清理前快照也不受影响。`)) return;
    void runCleanup('backups', async () => {
      const outcome = await api.cleanupOldBackups(mode);
      return `已删除 ${outcome.removed} 个旧备份，释放 ${formatBytes(outcome.freed_bytes)}`;
    });
  }, [stats, runCleanup]);

  const cleanCache = useCallback(() => {
    if (!stats || (stats.cache.icon_unused === 0 && stats.cache.log_bytes === 0)) return;
    void runCleanup('cache', async () => {
      const outcome = await api.cleanupCache();
      return `已清理缓存（${outcome.removed} 个文件，${formatBytes(outcome.freed_bytes)}）；历史在用的应用图标会保留`;
    });
  }, [stats, runCleanup]);

  const compactDatabase = useCallback(() => {
    void runCleanup('compact', async () => {
      const outcome = await api.compactDatabase();
      return `数据库已压缩：${formatBytes(outcome.before_bytes)} → ${formatBytes(outcome.after_bytes)}`;
    });
  }, [runCleanup]);

  const anyBusy = backupBusy || migrating;
  const locked = anyBusy || busy !== null;
  const history = stats?.history;
  const trash = stats?.trash;
  const attachments = stats?.attachments;
  const snippets = stats?.snippets;
  const files = stats?.files;
  const tags = stats?.tags;
  const backups = stats?.backups;
  const cache = stats?.cache;
  const sync = stats?.sync;

  const backupBytes = backups ? backups.bytes + backups.snapshot_bytes : 0;
  const otherBytes = stats
    ? Math.max(0, stats.total_bytes - stats.db_bytes - (attachments?.bytes ?? 0) - backupBytes)
    : 0;
  const totalBytes = stats && stats.total_bytes > 0 ? stats.total_bytes : 0;
  const pct = (bytes: number) => (totalBytes > 0 ? `${(bytes / totalBytes) * 100}%` : '0%');

  const historySub = !history ? '' : history.total === 0
    ? '暂无历史记录'
    : [
        `${history.total} 条`,
        history.pinned > 0 ? `置顶 ${history.pinned} 条不会被清理` : '',
        history.sensitive > 0 ? `敏感 ${history.sensitive} 条` : '',
      ].filter(Boolean).join(' · ');

  return (
    <>
      <div className="setting-row">
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className="setting-row-icon"><Database size={14} /></span>
          <div>
            <div className="setting-label">存储路径</div>
            <div className="setting-sublabel" style={{ wordBreak: "break-all" }}>{dataPath || "加载中..."}</div>
          </div>
        </div>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 10px" }}
            onClick={() => api.openDataFolder()} title="在资源管理器中打开">
            <FolderOpen size={14} />
          </button>
          <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 8px" }}
            onClick={handleChangePath} disabled={locked} title="修改路径">
            {migrating ? "..." : <Pencil size={14} />}
          </button>
        </div>
      </div>
      {migrating && <ProgressBar progress={migration.progress} label="迁移进度" />}

      <div className="setting-row">
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className="setting-row-icon"><Download size={14} /></span>
          <div>
            <div className="setting-label">数据备份</div>
            <div className="setting-sublabel">
              {backupDone ? '备份完成' : backupBusy ? '正在备份...' : '导出完整数据库和附件，包含敏感记录。ZIP 未加密，请妥善保管'}
            </div>
          </div>
        </div>
        <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 10px" }}
          onClick={handleBackup} disabled={locked}>
          {backupBusy ? `${backupProg.progress}%` : '备份'}
        </button>
      </div>
      {backupBusy && <ProgressBar progress={backupProg.progress} label="备份进度" />}

      <div className="storage-summary">
        <div className="storage-summary-head">
          <span className="setting-row-icon"><HardDrive size={14} /></span>
          <span className="setting-label">存储占用</span>
          <span className="storage-total" role="status">
            {stats ? formatBytes(stats.total_bytes) : statsFailed ? '读取失败' : '正在统计…'}
          </span>
          <button className="win-btn" onClick={() => void refreshStats()} disabled={statsLoading}
            title="重新统计存储占用" aria-label="刷新存储占用">
            <RefreshCw size={12} />
          </button>
        </div>
        {stats && (
          <>
            <div className="storage-bar" aria-hidden="true">
              {stats.db_bytes > 0 && <span className="storage-seg db" style={{ width: pct(stats.db_bytes) }} />}
              {(attachments?.bytes ?? 0) > 0 && <span className="storage-seg att" style={{ width: pct(attachments!.bytes) }} />}
              {backupBytes > 0 && <span className="storage-seg bkp" style={{ width: pct(backupBytes) }} />}
              {otherBytes > 0 && <span className="storage-seg other" style={{ width: pct(otherBytes) }} />}
            </div>
            <div className="setting-sublabel storage-legend">
              数据库 {formatBytes(stats.db_bytes)} · 附件 {formatBytes(attachments?.bytes ?? 0)} · 备份与快照 {formatBytes(backupBytes)} · 其他 {formatBytes(otherBytes)}
            </div>
          </>
        )}
      </div>

      {stats && history && (
        <>
          <StorageRow icon={<History size={14} />} title="剪贴板历史" sub={historySub}>
            <button className="win-btn" aria-expanded={openChoices === 'history'}
              disabled={locked || history.unpinned === 0}
              onClick={() => setOpenChoices(open => open === 'history' ? null : 'history')}>
              清理历史…
            </button>
          </StorageRow>
          {openChoices === 'history' && (
            <div className="storage-choices">
              {(([
                [30, `30 天前（${history.older_30d} 条）`, history.older_30d],
                [90, `90 天前（${history.older_90d} 条）`, history.older_90d],
                [null, `全部未置顶（${history.unpinned} 条）`, history.unpinned],
              ]) as Array<[HistoryDays, string, number]>).map(([days, label, count]) => (
                <button key={String(days)} className="win-btn" disabled={locked || count === 0}
                  onClick={() => clearHistory(days)}>{label}</button>
              ))}
              <span className="storage-choice-note">置顶记录始终保留</span>
            </div>
          )}
        </>
      )}

      {stats && attachments && (
        <StorageRow icon={<ImageIcon size={14} />} title="图片附件"
          sub={attachments.files === 0
            ? '暂无附件文件'
            : `${attachments.files} 个 · ${formatBytes(attachments.bytes)}` + (attachments.orphan_files > 0
                ? ` · 可清理 ${attachments.orphan_files} 个无引用文件（${formatBytes(attachments.orphan_bytes)}）`
                : ' · 全部被记录引用')}>
          <button className="win-btn" disabled={locked || attachments.orphan_files === 0}
            onClick={cleanOrphans}>清理无引用附件</button>
        </StorageRow>
      )}

      {stats && trash && (
        <StorageRow icon={<Trash2 size={14} />} title="回收站"
          sub={trash.total === 0 ? '空' : `${trash.total} 条 · 超过 7 天的条目会一并清除`}>
          <button className="win-btn" disabled={locked || trash.total === 0}
            onClick={clearTrash}>清空回收站</button>
        </StorageRow>
      )}

      {stats && snippets && (
        <StorageRow icon={<FileText size={14} />} title="快捷短语"
          sub={`${snippets.total} 条短语 · ${snippets.groups} 个分组`}>
          <button className="win-btn" disabled={locked || (snippets.total === 0 && snippets.groups === 0)}
            onClick={clearSnippets}>清空短语</button>
        </StorageRow>
      )}

      {stats && files && (
        <StorageRow icon={<FolderOpen size={14} />} title="文件收藏"
          sub={`${files.total} 个收藏 · ${files.groups} 个分组 · 只删记录，不动原文件`}>
          <button className="win-btn" disabled={locked || (files.total === 0 && files.groups === 0)}
            onClick={clearFavorites}>清空收藏</button>
        </StorageRow>
      )}

      {stats && tags && (
        <StorageRow icon={<Tag size={14} />} title="标签"
          sub={`${tags.total} 个标签 · ${tags.unused} 个未使用`}>
          <button className="win-btn" disabled={locked || tags.unused === 0}
            onClick={cleanUnusedTags}>清理未使用标签</button>
        </StorageRow>
      )}

      {stats && backups && (
        <>
          <StorageRow icon={<Archive size={14} />} title="备份与快照"
            sub={[
              `${backups.files} 个备份 · ${formatBytes(backups.bytes)}`,
              backups.oldest_ms > 0 ? `最早 ${fmtDate(backups.oldest_ms)}` : '',
              backups.snapshots > 0 ? `清理前快照 ${backups.snapshots} 份 · ${formatBytes(backups.snapshot_bytes)}` : '',
            ].filter(Boolean).join(' · ')}>
            <button className="win-btn" aria-expanded={openChoices === 'backups'}
              disabled={locked || (backups.keep3_files === 0 && backups.days7_files === 0)}
              onClick={() => setOpenChoices(open => open === 'backups' ? null : 'backups')}>
              清理旧备份…
            </button>
          </StorageRow>
          {openChoices === 'backups' && (
            <div className="storage-choices">
              <button className="win-btn" disabled={locked || backups.keep3_files === 0}
                onClick={() => cleanOldBackups('keep3')}>
                保留最近 3 份（删除 {backups.keep3_files} 个）
              </button>
              <button className="win-btn" disabled={locked || backups.days7_files === 0}
                onClick={() => cleanOldBackups('days7')}>
                删除 7 天前的（{backups.days7_files} 个）
              </button>
              <span className="storage-choice-note">手动备份不删除</span>
            </div>
          )}
        </>
      )}

      {stats && cache && (
        <StorageRow icon={<Sparkles size={14} />} title="图标缓存与日志"
          sub={[
            `应用图标 ${cache.icon_files} 个 · ${formatBytes(cache.icon_bytes)}`,
            cache.icon_unused > 0 ? `可清理 ${cache.icon_unused} 个未使用图标` : (cache.icon_files > 0 ? '图标均被历史使用' : ''),
            `诊断日志 ${formatBytes(cache.log_bytes)}`,
          ].filter(Boolean).join(' · ')}>
          <button className="win-btn" disabled={locked || (cache.icon_unused === 0 && cache.log_bytes === 0)}
            onClick={cleanCache}>清理缓存</button>
        </StorageRow>
      )}

      {stats && (
        <StorageRow icon={<Database size={14} />} title="数据库"
          sub={`clipnote.db 与 WAL 共 ${formatBytes(stats.db_bytes)} · 合并全文索引并回收空闲页，不删除任何记录`}>
          <button className="win-btn" disabled={locked}
            onClick={compactDatabase}>{busy === 'compact' ? '压缩中…' : '压缩数据库'}</button>
        </StorageRow>
      )}

      {notice && <div className="storage-notice" role="status">{notice}</div>}
      {statsFailed && !stats && <div className="storage-notice" role="alert">读取存储占用失败</div>}
      {stats && sync && (
        <div className="storage-readonly" title="同步队列由云端与实时同步维护，不在此处清理">
          同步状态（只读）：待上传 {sync.outbox} · 已应用操作 {sync.applied} · 删除标记 {sync.tombstones}
        </div>
      )}
    </>
  );
}

function ProgressBar({ progress, label }: { progress: number; label: string }) {
  return (
    <div style={{ marginTop: 8 }}>
      <div style={{
        height: 4, borderRadius: 2, background: 'var(--bg-2)',
        overflow: 'hidden',
      }}>
        <div style={{
          height: '100%', borderRadius: 2,
          background: 'var(--accent)',
          width: `${progress}%`,
          transition: 'width 0.3s ease',
        }} />
      </div>
      <div style={{ fontSize: 11, color: 'var(--text-3)', marginTop: 4 }}>
        {label} {progress}%
      </div>
    </div>
  );
}
