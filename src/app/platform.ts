/**
 * Where the app is running. The desktop window talks to the AnyGear service; the website runs
 * the same device code inside the page and reaches devices through the browser (WebHID). The
 * page's HTML says which (`<html data-platform="web">`), so this is known before anything loads.
 */
export const onWeb = typeof document !== "undefined" && document.documentElement.dataset.platform === "web";

/** What the website version provides in place of the service (see src/web/app/bridge.ts). */
export interface WebBackend {
  /** One request, in the same shape the desktop app sends the service. Rejects with a message. */
  call<T>(method: string, params?: unknown): Promise<T>;
  /** Asks the browser to let AnyGear use a device; true when one was chosen. */
  addDevice(): Promise<boolean>;
  /** Why this browser can't run AnyGear, or null when it can. */
  unsupported(): string | null;
  /** Calls `f` when a device the site may use is plugged in or out; returns how to stop. */
  onChange(f: () => void): () => void;
}

let web: WebBackend | null = null;

/** Called once by the website's app page, before the app starts. */
export function setWebBackend(backend: WebBackend) {
  web = backend;
}

export function webBackend(): WebBackend {
  if (!web) throw "AnyGear hasn’t finished loading in this browser yet.";
  return web;
}
