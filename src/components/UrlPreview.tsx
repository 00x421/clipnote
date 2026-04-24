import { useState, useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';

interface UrlMetadata {
  url: string;
  title: string;
  description: string;
  image: string;
  favicon: string;
  site_name: string;
  domain: string;
}

interface UrlPreviewProps {
  url: string;
}

export default function UrlPreview({ url }: UrlPreviewProps) {
  const [meta, setMeta] = useState<UrlMetadata | null>(null);
  const [loading, setLoading] = useState(true);
  const [iframeFailed, setIframeFailed] = useState(false);
  const [iframeLoaded, setIframeLoaded] = useState(false);
  const iframeRef = useRef<HTMLIFrameElement>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setIframeFailed(false);
    setIframeLoaded(false);

    invoke<UrlMetadata>('fetch_url_metadata', { url })
      .then((data) => {
        if (!cancelled) setMeta(data);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => { cancelled = true; };
  }, [url]);

  useEffect(() => {
    if (loading || iframeFailed || iframeLoaded) return;
    const timer = setTimeout(() => {
      if (!iframeLoaded) setIframeFailed(true);
    }, 3000);
    return () => clearTimeout(timer);
  }, [loading, iframeFailed, iframeLoaded]);

  if (loading) {
    return (
      <div className="url-browser">
        <div className="url-browser-toolbar">
          <div className="url-browser-address">
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none"
                 stroke="currentColor" strokeWidth="2">
              <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
              <path d="M7 11V7a5 5 0 0 1 10 0v4" />
            </svg>
            <span>{url}</span>
          </div>
          <button className="url-browser-btn" disabled title="刷新">
            <svg viewBox="0 0 24 24" width="14" height="14" fill="none"
                 stroke="currentColor" strokeWidth="2">
              <polyline points="23 4 23 10 17 10" />
              <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" />
            </svg>
          </button>
        </div>
        <div className="url-browser-loading">
          <div className="url-preview-spinner" />
          <span>正在加载网页...</span>
        </div>
      </div>
    );
  }

  return (
    <div className="url-browser">
      <div className="url-browser-toolbar">
        <div className="url-browser-address">
          <svg viewBox="0 0 24 24" width="12" height="12" fill="none"
               stroke="currentColor" strokeWidth="2">
            <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
            <path d="M7 11V7a5 5 0 0 1 10 0v4" />
          </svg>
          <span>{url}</span>
        </div>
        {!iframeFailed && (
          <button
            className="url-browser-btn"
            title="刷新"
            onClick={() => {
              setIframeFailed(false);
              setIframeLoaded(false);
              if (iframeRef.current) {
                iframeRef.current.src = url;
              }
            }}
          >
            <svg viewBox="0 0 24 24" width="14" height="14" fill="none"
                 stroke="currentColor" strokeWidth="2">
              <polyline points="23 4 23 10 17 10" />
              <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" />
            </svg>
          </button>
        )}
      </div>

      <div className="url-browser-content">
        {!iframeFailed ? (
          <iframe
            ref={iframeRef}
            src={url}
            className="url-browser-iframe"
            sandbox="allow-scripts allow-same-origin allow-forms allow-popups"
            onLoad={() => setIframeLoaded(true)}
            onError={() => setIframeFailed(true)}
          />
        ) : meta ? (
          <div className="url-fallback">
            {meta.image && (
              <img
                src={meta.image}
                alt={meta.title}
                className="url-fallback-image"
                onError={(e) => {
                  (e.target as HTMLImageElement).style.display = 'none';
                }}
              />
            )}
            <div className="url-fallback-info">
              <div className="url-fallback-site">
                <img
                  src={meta.favicon}
                  alt=""
                  className="url-fallback-favicon"
                  onError={(e) => {
                    (e.target as HTMLImageElement).style.display = 'none';
                  }}
                />
                {meta.site_name}
              </div>
              {meta.title && (
                <div className="url-fallback-title">{meta.title}</div>
              )}
              {meta.description && (
                <div className="url-fallback-desc">{meta.description}</div>
              )}
            </div>
          </div>
        ) : (
          <div className="url-fallback">
            <div className="url-fallback-info">
              <span className="url-fallback-desc">{url}</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
