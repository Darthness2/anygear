import { useEffect, useRef, useState } from "react";

export interface ToastMessage {
  id: number;
  tone: "ok" | "fail";
  text: string;
  /** Shown as a button that reverses the change. */
  undo?: () => void;
}

const VISIBLE_MS = 5000;

/** A check that draws itself, or an exclamation mark for a failure. */
function Mark({ tone }: { tone: ToastMessage["tone"] }) {
  return (
    <svg className="toast-mark" data-tone={tone} viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
      <circle cx="10" cy="10" r="9" />
      {tone === "ok" ? (
        <path d="M6 10.4l2.6 2.6L14 7.6" pathLength={1} />
      ) : (
        <>
          <path d="M10 5.6v5.2" pathLength={1} />
          <path d="M10 14.1v.2" pathLength={1} />
        </>
      )}
    </svg>
  );
}

/**
 * One toast at a time, bottom of the content area. Polite to screen readers. A thin bar shows
 * how long it stays; pointing at it (or focusing its buttons) holds it open.
 */
export function Toast({ toast, onClose }: { toast: ToastMessage | null; onClose: () => void }) {
  const [held, setHeld] = useState(false);
  const left = useRef(0);
  const total = toast?.tone === "fail" ? VISIBLE_MS * 2 : VISIBLE_MS;

  useEffect(() => {
    left.current = total;
    setHeld(false);
  }, [toast?.id, total]);

  useEffect(() => {
    if (!toast || held) return;
    const started = performance.now();
    const timer = window.setTimeout(onClose, left.current);
    return () => {
      window.clearTimeout(timer);
      left.current -= performance.now() - started;
    };
  }, [toast, held, onClose]);

  return (
    <div className="toast-region" role="status" aria-live="polite">
      {toast && (
        <div
          key={toast.id}
          className="toast"
          data-tone={toast.tone}
          onPointerEnter={() => setHeld(true)}
          onPointerLeave={() => setHeld(false)}
          onFocus={() => setHeld(true)}
          onBlur={() => setHeld(false)}
        >
          <Mark tone={toast.tone} />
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
          <span
            className="toast-timer"
            aria-hidden="true"
            style={{ animationDuration: `${total}ms`, animationPlayState: held ? "paused" : "running" }}
          />
        </div>
      )}
    </div>
  );
}
