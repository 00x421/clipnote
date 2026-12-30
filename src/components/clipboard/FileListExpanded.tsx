// SPDX-License-Identifier: GPL-3.0-or-later
import { ExternalLink } from 'lucide-react';
import * as api from '../../hooks/useApi';
import { basename } from './helpers';

export function FileListExpanded({ paths }: { paths: string[] }) {
  return (
    <div>
      <div className="expanded-files-header">{paths.length} 个文件</div>
      <ul className="expanded-files-list">
        {paths.map((p, i) => (
          <li key={i} className="expanded-file-chip" title={p}>
            <span className="expanded-file-name">{basename(p)}</span>
            <button
              className="icon-btn expanded-file-open"
              title="打开此文件"
              onClick={e => {
                e.stopPropagation();
                api.openFile(p).catch(err => console.error('打开失败:', err));
              }}
            >
              <ExternalLink size={11} />
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
