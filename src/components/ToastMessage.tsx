// SPDX-License-Identifier: GPL-3.0-or-later
import { Check, CircleAlert } from 'lucide-react';

interface ToastMessageProps {
  text: string;
  visible: boolean;
  error: boolean;
}

export default function ToastMessage({ text, visible, error }: ToastMessageProps) {
  return (
    <div className={`toast ${error ? "error" : ""} ${visible ? 'show' : ''}`} role={error ? "alert" : "status"}>
      {error ? <CircleAlert size={16} /> : <Check size={16} />}
      <span>{text}</span>
    </div>
  );
}
