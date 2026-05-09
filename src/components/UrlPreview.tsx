import { useRef, useEffect } from 'react';

interface UrlPreviewProps {
  url: string;
  linkTitle?: string;
  faviconUrl?: string;
  webPreview?: boolean;
}

export default function UrlPreview({ url, linkTitle, faviconUrl, webPreview }: UrlPreviewProps) {
  const iframeRef = useRef<HTMLIFrameElement>(null);

  useEffect(() => {
    if (!webPreview || !iframeRef.current) return;
    iframeRef.current.src = url;
  }, [url, webPreview]);

  let domain = '';
  try { domain = new URL(url).hostname; } catch { domain = url; }

  return (
    <div className="url-browser">
      <div className="url-browser-toolbar">
        <div className="url-browser-address">
          {faviconUrl ? (
            <img
              src={faviconUrl}
              alt=""
              style={{ width: 12, height: 12, borderRadius: 1 }}
              onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }}
            />
          ) : (
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none"
                 stroke="currentColor" strokeWidth="2">
              <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
              <path d="M7 11V7a5 5 0 0 1 10 0v4" />
            </svg>
          )}
          <span>{url}</span>
        </div>
      </div>

      <div className="url-browser-content">
        {webPreview ? (
          <iframe
            ref={iframeRef}
            className="url-browser-iframe"
            sandbox="allow-scripts allow-same-origin allow-forms allow-popups"
          />
        ) : (
          <div className="url-fallback">
            <div className="url-fallback-info">
              <div className="url-fallback-site">
                {faviconUrl && (
                  <img
                    src={faviconUrl}
                    alt=""
                    className="url-fallback-favicon"
                    onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }}
                  />
                )}
                {domain}
              </div>
              {linkTitle && (
                <div className="url-fallback-title">{linkTitle}</div>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
