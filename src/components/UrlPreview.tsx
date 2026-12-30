// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, useEffect } from 'react';
import { Lock } from 'lucide-react';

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
            <Lock size={12} />
          )}
          <span>{url}</span>
        </div>
      </div>

      <div className="url-browser-content">
        {webPreview ? (
          <iframe
            ref={iframeRef}
            className="url-browser-iframe"
            sandbox="allow-scripts allow-forms allow-popups"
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
