// SPDX-License-Identifier: GPL-3.0-or-later
import { Component } from 'react';
import { AlertTriangle, RotateCw, Copy } from 'lucide-react';

interface Props {
  children: React.ReactNode;
}

interface State {
  error: Error | null;
  componentStack: string;
  copied: boolean;
  copyFailed: boolean;
}

/**
 * Last-resort guard around the whole app.
 *
 * A crash here used to show only `error.message` in a small, unselectable line,
 * which made a startup failure impossible to report without reproducing it in a
 * devtools console. The message, the stack and React's component stack are now
 * all on screen and copyable.
 */
export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null, componentStack: '', copied: false, copyFailed: false };

  static getDerivedStateFromError(error: Error): Partial<State> {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    // Keep the console copy: it is what a dev build prints, and the reload button
    // throws the rendered state away.
    console.error('[ErrorBoundary]', error, info.componentStack);
    this.setState({ componentStack: info.componentStack ?? '' });
  }

  handleReload = () => {
    this.setState({ error: null, componentStack: '', copied: false, copyFailed: false });
  };

  componentDidMount() {
    // A Vite hot update can leave the tree in a shape React cannot reconcile:
    // editing a hook file changes the hook order, and Fast Refresh then throws
    // instead of remounting. That lands here as a bogus "crash" on every code
    // change. It is a development-only artefact (production has no HMR), so drop
    // the error once the update settles; the console copy above still records it.
    if (import.meta.hot) {
      import.meta.hot.on('vite:afterUpdate', this.handleReload);
    }
  }

  componentWillUnmount() {
    if (import.meta.hot) {
      import.meta.hot.off('vite:afterUpdate', this.handleReload);
    }
  }

  handleCopy = () => {
    const { error, componentStack } = this.state;
    const text = [error?.message, error?.stack, componentStack].filter(Boolean).join('\n\n');
    // Report a rejected write instead of silently doing nothing: leaving this
    // page is the only way to get the error out, so a dead button reads as
    // "the click did not register".
    navigator.clipboard.writeText(text).then(
      () => this.setState({ copied: true, copyFailed: false }),
      () => this.setState({ copied: false, copyFailed: true }),
    );
  };

  render() {
    if (this.state.error) {
      const { error, componentStack, copied, copyFailed } = this.state;
      return (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          height: '100vh',
          gap: 12,
          padding: 32,
          textAlign: 'center',
        }}>
          <AlertTriangle size={32} style={{ color: 'var(--text-3)' }} />
          <div style={{ fontSize: 14, color: 'var(--text)' }}>出了点问题</div>
          <div style={{
            fontSize: 12,
            color: 'var(--text)',
            maxWidth: 520,
            userSelect: 'text',
            whiteSpace: 'pre-wrap',
            wordBreak: 'break-word',
          }}>
            {error.message}
          </div>
          <div style={{ display: 'flex', gap: 8, marginTop: 4 }}>
            <button className="win-btn" onClick={this.handleReload}>
              <RotateCw size={12} /> 重试
            </button>
            <button className="win-btn" onClick={this.handleCopy}>
              <Copy size={12} /> {copied ? '已复制' : copyFailed ? '复制失败' : '复制错误'}
            </button>
          </div>
          <details style={{ maxWidth: 640, width: '100%', marginTop: 8 }}>
            <summary style={{ fontSize: 11, color: 'var(--text-3)', cursor: 'pointer' }}>
              错误详情
            </summary>
            <pre style={{
              fontSize: 10,
              lineHeight: 1.5,
              color: 'var(--text-3)',
              textAlign: 'left',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
              userSelect: 'text',
              maxHeight: 220,
              overflow: 'auto',
              margin: '8px 0 0',
            }}>
              {[error.stack, componentStack].filter(Boolean).join('\n\n')}
            </pre>
          </details>
        </div>
      );
    }

    return this.props.children;
  }
}
