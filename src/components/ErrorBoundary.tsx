import { Component } from 'react';
import { AlertTriangle, RotateCw } from 'lucide-react';

interface Props {
  children: React.ReactNode;
}

interface State {
  error: Error | null;
}

export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  handleReload = () => {
    this.setState({ error: null });
  };

  render() {
    if (this.state.error) {
      return (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          height: '100vh',
          gap: 16,
          padding: 32,
          textAlign: 'center',
        }}>
          <AlertTriangle size={32} style={{ color: 'var(--text-3)' }} />
          <div style={{ fontSize: 14, color: 'var(--text)' }}>出了点问题</div>
          <div style={{ fontSize: 12, color: 'var(--text-3)', maxWidth: 400 }}>
            {this.state.error.message}
          </div>
          <button
            className="win-btn"
            onClick={this.handleReload}
            style={{ marginTop: 8 }}
          >
            <RotateCw size={12} /> 重试
          </button>
        </div>
      );
    }

    return this.props.children;
  }
}
