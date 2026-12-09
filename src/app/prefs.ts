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
  /** The welcome screen has been shown (it appears once, on first open). */
  welcomed: boolean;
}

const KEY = "anygear.prefs";
const DEFAULTS: Prefs = { theme: "system", closeToTray: true, collapsed: [], pinned: [], hidden: [], showHidden: false, welcomed: false };

/** Preferences from what local storage holds (`null` on first open). Someone who already has
 *  saved preferences has used AnyGear before the welcome screen existed, so they skip it. */
export function prefsFrom(saved: string | null): Prefs {
  if (saved === null) return DEFAULTS;
  try {
    return { ...DEFAULTS, welcomed: true, ...JSON.parse(saved) };
  } catch {
    return DEFAULTS;
  }
}

export function loadPrefs(): Prefs {
  try {
    return prefsFrom(localStorage.getItem(KEY));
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
