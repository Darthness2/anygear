/**
 * Catches a screen that fails to draw, so a bug shows a way out instead of an empty window: what
 * went wrong, Restart, and Report a bug with the message filled in. The desktop window has no
 * system title bar, so it also offers Close there.
 */

import { Component, type ErrorInfo, type ReactNode } from "react";
import { inTauri } from "./backend.ts";
import { reportBug } from "./report.ts";

async function closeWindow() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}

interface State {
  error: Error | null;
}

/** One line for a person and a bug report: the error's message, kept short. */
export function crashMessage(error: unknown): string {
  const text = error instanceof Error ? error.message || error.name : String(error);
  const line = text.split("\n")[0].trim() || "Unknown error";
  return line.length > 300 ? `${line.slice(0, 299)}…` : line;
}

export class Crashed extends Component<{ children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("AnyGear screen crashed", error, info.componentStack);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const message = crashMessage(error);
    return (
      <div className="web-unsupported" data-tauri-drag-region>
        <div className="notice panel" role="alert">
          <h2>Something went wrong</h2>
          <p>
            This screen stopped working. Your devices keep their settings. Restart AnyGear to carry on, and please report it so
            it can be fixed.
          </p>
          <p className="crash-message">{message}</p>
          <div className="web-unsupported-actions">
            <button type="button" className="btn btn-primary" onClick={() => window.location.reload()}>
              Restart
            </button>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => reportBug({ problem: `The screen crashed: ${message}` })}
            >
              Report a bug
            </button>
            {inTauri ? (
              <button type="button" className="btn btn-ghost" onClick={() => void closeWindow()}>
                Close window
              </button>
            ) : null}
          </div>
        </div>
      </div>
    );
  }
}
