/** Per-computer app preferences, kept in local storage (never needed by the service). */
export interface Prefs {
  theme: "system" | "dark" | "light";
  closeToTray: boolean;
  collapsed: string[];
  /** Devices always shown, even when unused. */
  pinned: string[];
  /** Devices hidden by hand. */
  hidden: string[];
  /** Show unused and hidden devices too. */
  showHidden: boolean;
}

const KEY = "anygear.prefs";
const DEFAULTS: Prefs = { theme: "system", closeToTray: true, collapsed: [], pinned: [], hidden: [], showHidden: false };

export function loadPrefs(): Prefs {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return DEFAULTS;
  }
}

export function savePrefs(p: Prefs): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    // Storage can be unavailable; preferences then last for this session only.
  }
}

export function applyTheme(theme: Prefs["theme"]): void {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}
