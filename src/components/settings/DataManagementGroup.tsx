import { useState, useEffect, useCallback } from 'react';
import { Database, FolderOpen, Pencil, Download, Upload } from 'lucide-react';
import * as api from '../../hooks/useApi';

function useProgress(eventName: string, active: boolean) {
  const [progress, setProgress] = useState(0);
  const [done, setDone] = useState(false);

  useEffect(() => {
    if (!active) return;
    setProgress(0);
    setDone(false);
    let unlisten: (() => void) | null = null;
    import('@tauri-apps/api/event').then(({ listen }) =>
      listen<number>(eventName, (e) => {
        setProgress(e.payload);
        if (e.payload >= 100) setDone(true);
      }).then(fn => { unlisten = fn; })
    );
    return () => { unlisten?.(); };
  }, [active, eventName]);

  return { progress, done };
}

export function DataManagementGroup() {
  const [dataPath, setDataPath] = useState('');
  const [migrating, setMigrating] = useState(false);
  const [backupBusy, setBackupBusy] = useState(false);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [backupDone, setBackupDone] = useState(false);
  const [restoreDone, setRestoreDone] = useState(false);

  const migration = useProgress('data-migration-progress', migrating);
  const backupProg = useProgress('backup-progress', backupBusy);
  const restoreProg = useProgress('backup-progress', restoreBusy);

  useEffect(() => { api.getDataPath().then(setDataPath).catch(() => setDataPath('未知')); }, []);

  useEffect(() => {
    if (!migrating || !migration.done) return;
    setMigrating(false);
    api.getDataPath().then(setDataPath);
  }, [migrating, migration.done]);

  useEffect(() => {
    if (!backupBusy || !backupProg.done) return;
    setBackupBusy(false);
    setBackupDone(true);
    setTimeout(() => setBackupDone(false), 3000);
  }, [backupBusy, backupProg.done]);

  useEffect(() => {
    if (!restoreBusy || !restoreProg.done) return;
    setRestoreBusy(false);
    setRestoreDone(true);
  }, [restoreBusy, restoreProg.done]);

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
    } catch {
      setBackupBusy(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '备份失败' }));
    }
  }, []);

  const handleRestore = useCallback(async () => {
    try {
      const path = await api.pickRestoreFile();
      if (!path) return;
      if (!window.confirm('恢复备份将覆盖当前所有数据，恢复后需要重启应用才能生效。\n\n确定要继续吗？')) return;
      setRestoreBusy(true);
      setRestoreDone(false);
      await api.restoreBackup(path);
    } catch {
      setRestoreBusy(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '恢复失败' }));
    }
  }, []);

  const anyBusy = backupBusy || restoreBusy || migrating;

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
            onClick={handleChangePath} disabled={anyBusy} title="修改路径">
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
              {backupDone ? '备份完成' : backupBusy ? '正在备份...' : '将所有数据导出为 zip 文件'}
            </div>
          </div>
        </div>
        <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 10px" }}
          onClick={handleBackup} disabled={anyBusy}>
          {backupBusy ? `${backupProg.progress}%` : '备份'}
        </button>
      </div>
      {backupBusy && <ProgressBar progress={backupProg.progress} label="备份进度" />}

      <div className="setting-row">
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className="setting-row-icon"><Upload size={14} /></span>
          <div>
            <div className="setting-label">数据恢复</div>
            <div className="setting-sublabel">
              {restoreDone ? '恢复完成，请重启应用' : restoreBusy ? '正在恢复...' : '从 zip 备份文件恢复数据'}
            </div>
          </div>
        </div>
        <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 10px" }}
          onClick={handleRestore} disabled={anyBusy}>
          {restoreBusy ? `${restoreProg.progress}%` : '恢复'}
        </button>
      </div>
      {restoreBusy && <ProgressBar progress={restoreProg.progress} label="恢复进度" />}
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
