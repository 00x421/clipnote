import { useState, useEffect, useCallback } from 'react';
import { Database, FolderOpen, Pencil } from 'lucide-react';
import * as api from '../../hooks/useApi';
import { listenProgress } from './SettingsGroup';

export function DataManagementGroup() {
  const [dataPath, setDataPath] = useState<string>('');
  const [migrating, setMigrating] = useState(false);
  const [migrationProgress, setMigrationProgress] = useState(0);

  useEffect(() => {
    api.getDataPath().then(setDataPath).catch(() => setDataPath('未知'));
  }, []);

  useEffect(() => {
    if (!migrating) return;
    const unlisten = listenProgress(setMigrationProgress, () => {
      setMigrating(false);
      setMigrationProgress(100);
      api.getDataPath().then(setDataPath);
    });
    return () => { unlisten.then(fn => fn()); };
  }, [migrating]);

  const handleChangePath = useCallback(async () => {
    try {
      const newPath = await api.pickDataFolder();
      if (!newPath || newPath === dataPath) return;
      const confirmed = window.confirm(`确定将数据迁移到以下路径吗？\n\n${newPath}\n\n迁移过程中将暂停剪贴板监听。`);
      if (!confirmed) return;
      setMigrating(true);
      setMigrationProgress(0);
      await api.changeDataPath(newPath);
    } catch {
      setMigrating(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '迁移失败，已恢复原路径' }));
    }
  }, [dataPath]);

  const handleOpenFolder = useCallback(async () => {
    try { await api.openDataFolder(); } catch { /* ignore */ }
  }, []);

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
            onClick={handleOpenFolder} title="在资源管理器中打开">
            <FolderOpen size={14} />
          </button>
          <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 8px" }}
            onClick={handleChangePath} disabled={migrating} title="修改路径">
            {migrating ? "..." : <Pencil size={14} />}
          </button>
        </div>
      </div>
      {migrating && (
        <div style={{ marginTop: 8 }}>
          <div style={{
            height: 4, borderRadius: 2, background: 'var(--bg-2)',
            overflow: 'hidden',
          }}>
            <div style={{
              height: '100%', borderRadius: 2,
              background: 'var(--accent)',
              width: `${migrationProgress}%`,
              transition: 'width 0.3s ease',
            }} />
          </div>
          <div style={{ fontSize: 11, color: 'var(--text-3)', marginTop: 4 }}>
            迁移进度 {migrationProgress}%
          </div>
        </div>
      )}
    </>
  );
}
