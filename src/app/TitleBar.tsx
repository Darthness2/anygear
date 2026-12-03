import { Copy, Minus, Search, Square, X } from "lucide-react";
import { useEffect, useState, type RefObject } from "react";
import { inTauri } from "./backend.ts";
import { onWeb } from "./platform.ts";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

async function appWindow() {
  if (!inTauri) return null;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

function Mark() {
  return (
    <svg viewBox="0 0 32 32" width="18" height="18" aria-hidden="true">
      <rect width="32" height="32" rx="7" fill="var(--fg)" />
      <path d="M9.5 23 16 9l6.5 14M12 17.6h8" fill="none" stroke="var(--bg)" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/**
 * The app's own title bar: drag to move, double-click to maximise, with search in the middle
 * and window buttons on the right (macOS keeps its own buttons on the left).
 */
export function TitleBar({
  query,
  onQuery,
  searchRef,
}: {
  query: string;
  onQuery: (q: string) => void;
  searchRef: RefObject<HTMLInputElement | null>;
}) {
  const [maximised, setMaximised] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void appWindow().then(async (w) => {
      if (!w) return;
      setMaximised(await w.isMaximized());
      unlisten = await w.onResized(async () => setMaximised(await w.isMaximized()));
    });
    return () => unlisten?.();
  }, []);

  const act = (fn: (w: NonNullable<Awaited<ReturnType<typeof appWindow>>>) => Promise<void>) => () =>
    void appWindow().then((w) => w && fn(w));

  return (
    <header className="titlebar" data-tauri-drag-region data-mac={isMac || undefined}>
      {onWeb ? (
        // On the website, the name leads back to the rest of the site.
        <a className="titlebar-brand" href="/">
          <Mark />
          <span>AnyGear</span>
        </a>
      ) : (
        <div className="titlebar-brand" data-tauri-drag-region>
          <Mark />
          <span data-tauri-drag-region>AnyGear</span>
        </div>
      )}
      <label className="titlebar-search">
        <Search size={14} aria-hidden="true" />
        <input
          ref={searchRef}
          type="search"
          placeholder="Search devices"
          aria-label="Search devices"
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              onQuery("");
              e.currentTarget.blur();
            }
          }}
        />
        {!query && <kbd>{isMac ? "⌘K" : "Ctrl K"}</kbd>}
      </label>
      <div className="titlebar-fill" data-tauri-drag-region />
      {onWeb ? (
        <a className="btn btn-ghost btn-small titlebar-get" href="/download">
          Get the app
        </a>
      ) : !isMac && (
        <div className="window-controls">
          <button type="button" aria-label="Minimise" onClick={act((w) => w.minimize())}>
            <Minus size={15} strokeWidth={1.5} />
          </button>
          <button type="button" aria-label={maximised ? "Restore" : "Maximise"} onClick={act((w) => w.toggleMaximize())}>
            {maximised ? <Copy size={13} strokeWidth={1.5} /> : <Square size={12} strokeWidth={1.5} />}
          </button>
          <button type="button" className="window-close" aria-label="Close" onClick={act((w) => w.close())}>
            <X size={16} strokeWidth={1.5} />
          </button>
        </div>
      )}
    </header>
  );
}
