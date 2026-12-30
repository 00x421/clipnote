// SPDX-License-Identifier: GPL-3.0-or-later
import { useVisiblePolling } from '../../hooks/useVisiblePolling';
import { useState, useEffect, useCallback } from 'react';
import { Cloud, CloudOff, RefreshCw, Zap, Clock, Link, User, Image, Tag, Folder } from 'lucide-react';
import * as api from '../../hooks/useApi';
import type { Settings } from '../../types';

interface CloudSyncGroupProps {
  open: boolean;
  settings: Settings;
  onUpdateSetting: (key: string, value: string) => void;
}

const inputStyle: React.CSSProperties = {
  flex: 1, minWidth: 0, boxSizing: 'border-box',
  height: 28, fontSize: 12, padding: '0 10px',
};

export function CloudSyncGroup({ open, settings, onUpdateSetting }: CloudSyncGroupProps) {
  const [status, setStatus] = useState<api.SyncStatus | null>(null);
  const [enabling, setEnabling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<'ok' | 'fail' | null>(null);

  const loadStatus = useCallback(async () => {
    try {
      const s = await api.cloudSyncGetStatus();
      setStatus(s);
      // Surface backend-reported soft errors (e.g. DB lock) that arrive inside
      // a successful response — previously this field was read nowhere.
      if (s?.error) setError(s.error);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useVisiblePolling(open, loadStatus, settings.cloud_sync_enabled ? 30000 : null);

  useEffect(() => {
    if (!settings.cloud_sync_enabled) return;
    let disposed = false;
    let unlistenStatus: (() => void) | null = null;
    let unlistenError: (() => void) | null = null;
    import('@tauri-apps/api/event').then(({ listen }) => {
      if (disposed) return;
      // Sync completed — refresh the status card.
      if (open) listen('sync-status-change', () => { if (!document.hidden) void loadStatus(); }).then(fn => { if (disposed) fn(); else unlistenStatus = fn; });
      // Sync loop failed in the background — surface it to the user. Previously
      // this event was emitted by cloud_sync.rs but listened to by nobody,
      // so background sync failures were completely invisible.
      listen<string>('sync-error', (e) => {
        setError(typeof e.payload === 'string' ? e.payload : '同步失败');
      }).then(fn => { if (disposed) fn(); else unlistenError = fn; });
    });
    return () => { disposed = true; unlistenStatus?.(); unlistenError?.(); };
  }, [open, settings.cloud_sync_enabled, loadStatus]);

  const handleTestConnection = useCallback(async () => {
    if (!settings.webdav_url.trim()) {
      setError('请填写服务器地址');
      return;
    }
    setTesting(true);
    setTestResult(null);
    setError(null);
    try {
      await api.cloudSyncTestConnection();
      setTestResult('ok');
    } catch (e) {
      setTestResult('fail');
      setError(e instanceof Error ? e.message : String(e));
    }
    setTesting(false);
  }, [settings.webdav_url]);

  const handleEnable = useCallback(async () => {
    if (!settings.webdav_url.trim()) {
      setError('请先填写服务器地址');
      return;
    }
    setEnabling(true);
    setError(null);
    try {
      await api.cloudSyncEnable();
      onUpdateSetting('cloud_sync_enabled', 'true');
      loadStatus();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setEnabling(false);
  }, [settings.webdav_url, onUpdateSetting, loadStatus]);

  // Auto-clear error after 5 seconds
  useEffect(() => {
    if (!error) return;
    const timer = setTimeout(() => setError(null), 5000);
    return () => clearTimeout(timer);
  }, [error]);

  const handleDisable = useCallback(async () => {
    try {
      await api.cloudSyncDisable();
      onUpdateSetting('cloud_sync_enabled', 'false');
      loadStatus();
    } catch { /* ignore */ }
  }, [onUpdateSetting, loadStatus]);

  const [triggering, setTriggering] = useState(false);

  const handleSyncNow = useCallback(async () => {
    setTriggering(true);
    setError(null);
    try {
      await api.cloudSyncTriggerNow();
    } catch (e) {
      setError(e instanceof Error ? e.message : '同步触发失败');
    }
    setTimeout(() => setTriggering(false), 2000);
    loadStatus();
  }, [loadStatus]);

  const formatTime = (ts: number) => {
    if (!ts) return '从未';
    const diff = Date.now() - ts;
    if (diff < 60000) return '刚刚';
    if (diff < 3600000) return `${Math.floor(diff / 60000)} 分钟前`;
    if (diff < 86400000) return `${Math.floor(diff / 3600000)} 小时前`;
    return new Date(ts).toLocaleString('zh-CN', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  };

  const intervalOptions = [
    { value: '30', label: '30秒' },
    { value: '60', label: '1分钟' },
    { value: '120', label: '2分钟' },
    { value: '300', label: '5分钟' },
  ];

  const fullIntervalOptions = [
    { value: '1800', label: '30分钟' },
    { value: '3600', label: '1小时' },
    { value: '14400', label: '4小时' },
    { value: '86400', label: '24小时' },
  ];

  // ── Status card ──
  const renderStatusCard = () => {
    const enabled = settings.cloud_sync_enabled;
    let statusText: string;
    let statusColor: string;

    const days = status?.days_since_sync ?? null;
    const pending = status?.pending_uploads ?? 0;
    const failed = status?.failed_queue_size ?? 0;
    const stale = days !== null && days >= 3;
    const backlog = pending > 50;

    if (error) {
      statusText = error;
      statusColor = 'var(--danger, #e55)';
    } else if (!settings.webdav_url.trim()) {
      statusText = '请先配置 WebDAV 服务器';
      statusColor = 'var(--text-3)';
    } else if (!enabled) {
      statusText = '未启用';
      statusColor = 'var(--text-3)';
    } else if (status?.is_syncing) {
      statusText = '同步中...';
      statusColor = 'var(--accent)';
    } else if (stale) {
      statusText = `⚠ ${days} 天未同步`;
      statusColor = '#e8a23d'; // orange
    } else if (status?.last_sync_ts) {
      statusText = `上次同步 ${formatTime(status.last_sync_ts)}`;
      statusColor = 'var(--text-2)';
    } else {
      statusText = '等待首次同步';
      statusColor = 'var(--text-3)';
    }

    return (
      <div style={{
        background: enabled ? 'rgba(var(--accent-rgb), 0.06)' : 'var(--surface-hover)',
        border: `1px solid ${enabled ? 'rgba(var(--accent-rgb), 0.15)' : 'var(--border-s)'}`,
        borderRadius: 'var(--radius)',
        padding: '12px 14px',
        marginBottom: 4,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <div style={{
              width: 32, height: 32, borderRadius: '50%',
              background: enabled ? 'rgba(var(--accent-rgb), 0.12)' : 'var(--bg-2)',
              display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0,
            }}>
              {enabled
                ? <Cloud size={16} style={{ color: 'var(--accent)' }} />
                : <CloudOff size={16} style={{ color: 'var(--text-3)' }} />}
            </div>
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 500, color: 'var(--text)' }}>
                WebDAV 增量同步
              </div>
              <div style={{ fontSize: 11, color: statusColor, marginTop: 2 }}>
                {status?.is_syncing && <RefreshCw size={10} style={{ display: 'inline', verticalAlign: -1, animation: 'spin 1s linear infinite', marginRight: 4 }} />}
                {statusText}
              </div>
            </div>
          </div>
          <button
            className={`win-btn${enabled ? ' accent' : ''}`}
            style={{ height: 28, fontSize: 11, padding: '0 12px', flexShrink: 0 }}
            onClick={enabled ? handleDisable : handleEnable}
            disabled={enabling}
          >
            {enabling ? '...' : enabled ? '关闭' : '启用'}
          </button>
        </div>

        {enabled && (
          <div style={{
            display: 'flex', gap: 16, marginTop: 10, paddingTop: 10,
            borderTop: '1px solid var(--border)',
          }}>
            <StatItem label="已同步" value={String(status?.entries_synced ?? 0)} />
            <StatItem
              label="待上传"
              value={String(pending)}
              valueColor={backlog ? '#e8a23d' : undefined}
            />
            {failed > 0 && (
              <StatItem
                label="上传失败"
                value={String(failed)}
                valueColor="#e55"
              />
            )}
            <StatItem label="增量同步" value={`每 ${formatInterval(settings.cloud_sync_interval)}`} />
            <StatItem label="全量同步" value={`每 ${formatInterval(settings.cloud_sync_full_interval)}`} />
            <StatItem label="远程设备" value={String(status?.remote_device_count ?? 0)} />
            {status?.device_name && <StatItem label="本机" value={status.device_name} />}
          </div>
        )}

        <div style={{ fontSize: 11, color: 'var(--text-3)', marginTop: 8 }}>
          同步历史、标签、短语和部分设置。跳过已标记的敏感历史，短语仍会同步
        </div>
      </div>
    );
  };

  return (
    <>
      <div className="setting-row">
        <div>
          <div className="setting-label">坚果云账号</div>
          <div className="setting-sublabel">在坚果云「账户信息 → 安全选项」生成应用密码。只做备份时无需开启增量同步。</div>
        </div>
        <button type="button" className="win-btn" onClick={() => {
          if (settings.webdav_url && !window.confirm('切换到坚果云将替换当前 WebDAV 地址，是否继续？')) return;
          onUpdateSetting('webdav_url', 'https://dav.jianguoyun.com/dav/');
          setTestResult(null);
        }} disabled={settings.webdav_url === 'https://dav.jianguoyun.com/dav/' || settings.cloud_sync_enabled}>填入地址</button>
      </div>

      {/* WebDAV 配置 */}
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flex: '1 1 0', minWidth: 0 }}>
          <span className="setting-row-icon"><Link size={14} /></span>
          <div style={{ flexShrink: 0 }}>
            <div className="setting-label">服务器地址</div>
          </div>
        </div>
        <input
          className="win-input"
          type="text"
          placeholder="https://dav.jianguoyun.com/dav/"
          value={settings.webdav_url}
          onChange={e => { onUpdateSetting('webdav_url', e.target.value); setTestResult(null); }}
          style={{ ...inputStyle, maxWidth: 260 }}
        />
      </div>

      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          <span className="setting-row-icon"><User size={14} /></span>
          <div style={{ flexShrink: 0 }}>
            <div className="setting-label">账户</div>
          </div>
        </div>
        <div style={{ display: 'flex', gap: 6, flex: '1 1 0', minWidth: 0, justifyContent: 'flex-end', alignItems: 'center' }}>
          <input
            className="win-input"
            type="text"
            id="webdav-account" aria-label="WebDAV 账号" placeholder="账号邮箱"
            value={settings.webdav_username}
            onChange={e => { onUpdateSetting('webdav_username', e.target.value); setTestResult(null); }}
            style={{ ...inputStyle, maxWidth: 100 }}
          />
          <input
            className="win-input"
            type="password"
            aria-label="WebDAV 应用密码" placeholder="应用密码"
            value={settings.webdav_password}
            onChange={e => { onUpdateSetting('webdav_password', e.target.value); setTestResult(null); }}
            style={{ ...inputStyle, maxWidth: 100 }}
          />
          <button
            className={`win-btn${testResult === 'ok' ? ' accent' : ''}`}
            style={{ height: 28, fontSize: 11, padding: '0 8px', flexShrink: 0 }}
            onClick={handleTestConnection}
            disabled={testing}
          >
            {testing ? '...' : testResult === 'ok' ? '已连接' : '测试'}
          </button>
        </div>
      </div>

      {renderStatusCard()}
      {/* 同步目录 */}
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          <span className="setting-row-icon"><Folder size={14} /></span>
          <div style={{ flexShrink: 0 }}>
            <div className="setting-label">同步目录</div>
          </div>
        </div>
        <input
          className="win-input"
          type="text"
          placeholder="clipnote_sync"
          value={settings.cloud_sync_folder}
          onChange={e => onUpdateSetting('cloud_sync_folder', e.target.value)}
          style={{ ...inputStyle, maxWidth: 180 }}
        />
      </div>

      {/* ── 以下仅在启用后显示 ── */}
      {settings.cloud_sync_enabled && (
        <>
          {/* 立即同步 */}
          <div className="setting-row">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="setting-row-icon"><Zap size={14} /></span>
              <div>
                <div className="setting-label">手动同步</div>
                <div className="setting-sublabel">立即触发一次增量同步</div>
              </div>
            </div>
            <button className="win-btn" style={{ height: 28, fontSize: 11, padding: '0 10px' }}
              onClick={handleSyncNow} disabled={triggering}>
              <RefreshCw size={12} style={triggering ? { animation: 'spin 1s linear infinite' } : undefined} />
              {triggering ? '同步中...' : '立即同步'}
            </button>
          </div>

          {/* 同步间隔 */}
          <div className="setting-row">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="setting-row-icon"><Clock size={14} /></span>
              <div>
                <div className="setting-label">同步频率</div>
                <div className="setting-sublabel">增量同步新剪贴板条目（敏感条目仅保存在本机，不会上传）</div>
              </div>
            </div>
            <div style={{ display: 'flex', gap: 4 }}>
              {intervalOptions.map(opt => (
                <button key={opt.value}
                  className={`win-btn${String(settings.cloud_sync_interval) === opt.value ? ' accent' : ''}`}
                  style={{ height: 26, fontSize: 10, padding: '0 6px' }}
                  onClick={() => onUpdateSetting('cloud_sync_interval', opt.value)}>
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {/* 全量同步间隔 */}
          <div className="setting-row">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="setting-row-icon"><Tag size={14} /></span>
              <div>
                <div className="setting-label">全量同步</div>
                <div className="setting-sublabel">同步设置、标签、短语和文件收藏</div>
              </div>
            </div>
            <div style={{ display: 'flex', gap: 4 }}>
              {fullIntervalOptions.map(opt => (
                <button key={opt.value}
                  className={`win-btn${String(settings.cloud_sync_full_interval) === opt.value ? ' accent' : ''}`}
                  style={{ height: 26, fontSize: 10, padding: '0 6px' }}
                  onClick={() => onUpdateSetting('cloud_sync_full_interval', opt.value)}>
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {/* 同步图片 */}
          <div className="setting-row">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="setting-row-icon"><Image size={14} /></span>
              <div>
                <div className="setting-label">同步图片</div>
                <div className="setting-sublabel">
                  {settings.cloud_sync_images ? '截图也会同步到云端' : '仅同步文字（节省流量）'}
                </div>
              </div>
            </div>
            <button
              className={`toggle-switch ${settings.cloud_sync_images ? 'on' : 'off'}`}
              onClick={() => onUpdateSetting('cloud_sync_images', String(!settings.cloud_sync_images))}
              style={{ flexShrink: 0 }}>
              <div className="toggle-thumb" />
            </button>
          </div>
        </>
      )}
    </>
  );
}

function StatItem({ label, value, valueColor }: { label: string; value: string; valueColor?: string }) {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
      <div style={{ fontSize: 13, color: valueColor || 'var(--text)' }}>{value}</div>
      <div style={{ fontSize: 10, color: 'var(--text-3)' }}>{label}</div>
    </div>
  );
}

function formatInterval(seconds: number): string {
  if (seconds < 3600) return `${Math.round(seconds / 60)} 分钟`;
  if (seconds < 86400) return `${Math.round(seconds / 3600)} 小时`;
  return `${Math.round(seconds / 86400)} 天`;
}
