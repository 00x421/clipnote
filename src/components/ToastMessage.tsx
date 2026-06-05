import { Check } from 'lucide-react';

interface ToastMessageProps {
  text: string;
  visible: boolean;
}

export default function ToastMessage({ text, visible }: ToastMessageProps) {
  return (
    <div className={`toast ${visible ? 'show' : ''}`} role="status" aria-live="polite">
      <Check size={14} />
      <span>{text}</span>
    </div>
  );
}
