// SPDX-License-Identifier: GPL-3.0-or-later
import { useVisiblePolling } from '../../hooks/useVisiblePolling';
import { useState, useCallback, useRef } from 'react';
import { Radio, Link, KeyRound, RefreshCw } from 'lucide-react';
import * as api from '../../hooks/useApi';

const inputStyle: React.CSSProperties = {
  flex: 1, minWidth: 0, boxSizing: 'border-box',
  height: 28, fontSize: 12, padding: '0 10px',
};

/**
 * Live sync settings.
 *
 * The access key is write-only: the backend reports whether one is stored, never
 * the key itself. Leaving the field blank keeps the stored key, so changing only
 * the address does not force retyping it.
 */
export function LiveSyncGroup({ open }: { open: boolean }) {
  const [config, setConfig] = useState<api.LiveSyncConfig | null>(null);
  const [status, setStatus] = useState<api.LiveSyncStatus | null>(null);
  const [url, setUrl] = useState('');
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState<'test' | 'connect' | 'disconnect' | null>(null);
  const [notice, setNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);

  const initialized = useRef(false);
  const load = useCallback(async () => {
    try {
      const [cfg, st] = await Promise.all([api.liveSyncGetConfig(), api.liveSyncGetStatus()]);
      initialized.current = true;
      setConfig(cfg);
      setStatus(st);
      setUrl(prev => prev || cfg.url);
    } catch (e) {
      setNotice({ kind: 'error', text: e instanceof Error ? e.message : String(e) });
    }
  }, []);

  const refresh = useCallback(async () => {
    if (!initialized.current) return load();
    try {
      setStatus(await api.liveSyncGetStatus());
    } catch (e) {
      setNotice({ kind: 'error', text: e instanceof Error ? e.message : String(e) });
    }
  }, [load]);

  useVisiblePolling(open, refresh, 3000);

  const handleTest = useCallback(async () => {
    if (!url.trim()) { setNotice({ kind: 'error', text: '请填写服务器地址' }); return; }
    setBusy('test');
    setNotice(null);
    try {
      const version = await api.liveSyncTestConnection(url, key);
      setNotice({ kind: 'ok', text: `连接成功，服务端版本 ${version}` });
    } catch (e) {
      setNotice({ kind: 'error', text: e instanceof Error ? e.message : '连接失败' });
    }
    setBusy(null);
  }, [url, key]);

  const handleConnect = useCallback(async () => {
    if (!url.trim()) { setNotice({ kind: 'error', text: '请填写服务器地址' }); return; }
    setBusy('connect');
    setNotice(null);
    try {
      const version = await api.liveSyncConnect(url, key);
      setKey('');
      setNotice({ kind: 'ok', text: `已连接（服务端 ${version}）` });
      await load();
    } catch (e) {
      setNotice({ kind: 'error', text: e instanceof Error ? e.message : String(e) });
    }
    setBusy(null);
  }, [url, key, load]);

  const handleDisconnect = useCallback(async () => {
    setBusy('disconnect');
    try {
      await api.liveSyncDisconnect();
      await load();
    } catch (e) {
      setNotice({ kind: 'error', text: e instanceof Error ? e.message : String(e) });
    }
    setBusy(null);
  }, [load]);

  const enabled = status?.enabled ?? false;
  const stateText = (() => {
    if (!status) return '读取状态…';
    if (!status.configured) return '未配置';
    if (status.error) return status.error;
    switch (status.state) {
      case 'connected': return status.error ? '已连接' : '已连接';
      case 'connecting': return '正在连接…';
      case 'retrying': return '连接中断，正在重试';
      case 'idle': return '已停止';
      default: return status.state;
    }
  })();

  const stateColor = !status?.configured
    ? 'var(--text-3)'
    : status?.error
      ? 'var(--danger, #e55)'
      : enabled
        ? 'var(--accent)'
        : 'var(--text-3)';

  return (
    <>
      {/* 状态卡片 */}
      <div style={{
        background: enabled ? 'rgba(var(--accent-rgb), 0.06)' : 'var(--surface-hover)',
        border: `1px solid ${enabled ? 'rgba(var(--accent-rgb), 0.15)' : 'var(--border-s)'}`,
        borderRadius: 'var(--radius)',
        padding: '12px 14px',
        marginBottom: 4,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
            <div style={{
              width: 32, height: 32, borderRadius: '50%',
              background: enabled ? 'rgba(var(--accent-rgb), 0.12)' : 'var(--bg-2)',
              display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0,
            }}>
              <Radio size={16} style={{ color: enabled ? 'var(--accent)' : 'var(--text-3)' }} />
            </div>
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 500, color: 'var(--text)' }}>实时同步</div>
              <div style={{ fontSize: 11, color: stateColor, marginTop: 2, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {status?.state === 'connecting' && (
                  <RefreshCw size={10} style={{ display: 'inline', verticalAlign: -1, animation: 'spin 1s linear infinite', marginRight: 4 }} />
                )}
                {stateText}
              </div>
            </div>
          </div>
          <button
            className={`win-btn${enabled ? '' : ' accent'}`}
            style={{ height: 28, fontSize: 11, padding: '0 12px', flexShrink: 0 }}
            onClick={enabled ? handleDisconnect : handleConnect}
            disabled={busy !== null}
          >
            {busy === 'disconnect' ? '...' : busy === 'connect' ? '连接中…' : enabled ? '断开' : '连接'}
          </button>
        </div>

        {enabled && status && (
          <div style={{
            display: 'flex', gap: 16, marginTop: 10, paddingTop: 10,
            borderTop: '1px solid var(--border)',
          }}>
            <StatItem label="待发送" value={String(status.pending)} valueColor={status.pending > 20 ? '#e8a23d' : undefined} />
            <StatItem label="已应用" value={status.cursor == null ? '—' : `#${status.cursor}`} />
            <StatItem label="上次同步" value={formatTime(status.last_sync_ts)} />
            <StatItem label="其他设备" value={String(status.other_devices.length)} />
            {status.other_devices.slice(0, 2).map(d => (
              <StatItem
                key={d.name}
                label={d.name}
                value={d.online ? '在线' : '离线'}
                valueColor={d.online ? 'var(--accent)' : undefined}
              />
            ))}
          </div>
        )}

        <div style={{ fontSize: 11, color: 'var(--text-3)', marginTop: 8 }}>
          改动会立刻推送到你自己的同步服务器，其他设备随即收到。敏感条目只留在本机。
        </div>
      </div>

      {/* 服务器地址 */}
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
          placeholder="sync.example.com"
          value={url}
          onChange={e => { setUrl(e.target.value); setNotice(null); }}
          style={{ ...inputStyle, maxWidth: 260 }}
        />
      </div>

      {/* 访问密钥 */}
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          <span className="setting-row-icon"><KeyRound size={14} /></span>
          <div style={{ flexShrink: 0 }}>
            <div className="setting-label">访问密钥</div>
            <div className="setting-sublabel">
              {config?.has_key ? '已保存，留空则继续使用' : '与服务端配置一致'}
            </div>
          </div>
        </div>
        <div style={{ display: 'flex', gap: 6, flex: '1 1 0', minWidth: 0, justifyContent: 'flex-end', alignItems: 'center' }}>
          <input
            className="win-input"
            type="password"
            placeholder={config?.has_key ? '••••••••' : '访问密钥'}
            value={key}
            onChange={e => { setKey(e.target.value); setNotice(null); }}
            style={{ ...inputStyle, maxWidth: 160 }}
          />
          <button
            className="win-btn"
            style={{ height: 28, fontSize: 11, padding: '0 8px', flexShrink: 0 }}
            onClick={handleTest}
            disabled={busy !== null}
          >
            {busy === 'test' ? '...' : '测试'}
          </button>
        </div>
      </div>

      {notice && (
        <div style={{
          fontSize: 11, marginTop: 6,
          color: notice.kind === 'ok' ? 'var(--accent)' : 'var(--danger, #e55)',
        }}>
          {notice.text}
        </div>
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

function formatTime(ts: number): string {
  if (!ts) return '从未';
  const diff = Date.now() - ts;
  if (diff < 60000) return '刚刚';
  if (diff < 3600000) return `${Math.floor(diff / 60000)} 分钟前`;
  if (diff < 86400000) return `${Math.floor(diff / 3600000)} 小时前`;
  return new Date(ts).toLocaleString('zh-CN', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}
