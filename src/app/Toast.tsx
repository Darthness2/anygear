import { useEffect } from "react";

export interface ToastMessage {
  id: number;
  tone: "ok" | "fail";
  text: string;
  /** Shown as a button that reverses the change. */
  undo?: () => void;
}

const VISIBLE_MS = 5000;

/** One toast at a time, bottom of the content area. Polite to screen readers. */
export function Toast({ toast, onClose }: { toast: ToastMessage | null; onClose: () => void }) {
  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(onClose, toast.tone === "fail" ? VISIBLE_MS * 2 : VISIBLE_MS);
    return () => window.clearTimeout(timer);
  }, [toast, onClose]);

  return (
    <div className="toast-region" role="status" aria-live="polite">
      {toast && (
        <div key={toast.id} className="toast" data-tone={toast.tone}>
          <span className="status-dot" data-state={toast.tone === "ok" ? "ok" : "fail"} />
          <span className="toast-text">{toast.text}</span>
          {toast.undo && (
            <button
              type="button"
              className="toast-action"
              onClick={() => {
                toast.undo?.();
                onClose();
              }}
            >
              Undo
            </button>
          )}
          <button type="button" className="toast-close" aria-label="Dismiss" onClick={onClose}>
            ×
          </button>
        </div>
      )}
    </div>
  );
}
