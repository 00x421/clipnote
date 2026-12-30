// SPDX-License-Identifier: GPL-3.0-or-later
import { backupNow } from '../../hooks/useApi';
import { useState, useEffect } from 'react';
import { Download, RefreshCw, CheckCircle2, AlertCircle, Info } from 'lucide-react';
import { check, Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { getVersion } from '@tauri-apps/api/app';

type UpdateState = 'idle' | 'checking' | 'downloading' | 'ready' | 'error';

export function AboutGroup() {
  const [state, setState] = useState<UpdateState>('idle');
  const [message, setMessage] = useState<string>('');
  const [progress, setProgress] = useState<number>(0);
  const [update, setUpdate] = useState<Update | null>(null);
  const [version, setVersion] = useState<string>('');

  useEffect(() => {
    getVersion().then(setVersion).catch(() => setVersion('0.0.0'));
  }, []);

  async function handleCheck() {
    setState('checking');
    setMessage('');
    try {
      const upd = await check();
      if (upd) {
        setUpdate(upd);
        setMessage(`发现新版本 ${upd.version}：${upd.body ?? ''}`);
        setState('ready');
      } else {
        setMessage('当前已是最新版本');
        setState('idle');
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setMessage(`检查失败：${msg}`);
      setState('error');
    }
  }

  async function handleDownload() {
    if (!update) return;
    setState('downloading');
    setProgress(0);
    setMessage('正在创建升级前保护备份…');
    try {
      await backupNow('upgrade');
      setMessage('备份已校验，正在下载更新…');
      let total = 0;
      let downloaded = 0;
      await update.downloadAndInstall((event) => {
        switch (event.event) {
          case 'Started':
            total = event.data.contentLength ?? 0;
            break;
          case 'Progress':
            downloaded += event.data.chunkLength;
            setProgress(total > 0 ? Math.floor((downloaded / total) * 100) : 0);
            break;
          case 'Finished':
            setProgress(100);
            break;
        }
      });
      setMessage('安装完成，即将重启…');
      await relaunch();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setMessage(`安装失败：${msg}`);
      setState('error');
    }
  }

  return (
    <>
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="setting-row-icon"><Info size={14} /></span>
          <div>
            <div className="setting-label">当前版本</div>
            <div className="setting-sublabel">ClipNote {version || '—'}</div>
          </div>
        </div>
        <button
          className="win-btn"
          disabled={state === 'checking' || state === 'downloading'}
          onClick={handleCheck}
        >
          {(state === 'checking' || state === 'downloading') ? (
            <><RefreshCw size={12} className="spin" /> 检查中…</>
          ) : (
            <>检查更新</>
          )}
        </button>
      </div>

      {(state === 'ready' || state === 'downloading' || state === 'error') && message && (
        <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }}>
          <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
            {state === 'error' ? (
              <AlertCircle size={14} style={{ color: 'var(--danger)', marginTop: 2, flexShrink: 0 }} />
            ) : state === 'ready' ? (
              <CheckCircle2 size={14} style={{ color: 'var(--accent)', marginTop: 2, flexShrink: 0 }} />
            ) : (
              <Download size={14} style={{ marginTop: 2, flexShrink: 0 }} />
            )}
            <div style={{ flex: 1, fontSize: 12, lineHeight: 1.5 }}>{message}</div>
          </div>
          {state === 'downloading' && (
            <div style={{ height: 4, background: 'var(--bg-2)', borderRadius: 2, overflow: 'hidden' }}>
              <div style={{
                height: '100%',
                width: `${progress}%`,
                background: 'var(--accent)',
                transition: 'width 0.15s ease-out',
              }} />
            </div>
          )}
          {state === 'ready' && (
            <button className="win-btn accent" onClick={handleDownload}>
              备份并安装更新
            </button>
          )}
        </div>
      )}

      {state === 'idle' && message && (
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12 }}>
            <CheckCircle2 size={14} style={{ color: 'var(--text-dim)' }} />
            <span>{message}</span>
          </div>
        </div>
      )}
    </>
  );
}
