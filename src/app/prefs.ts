/** Per-computer app preferences, kept in local storage (never needed by the service). */
export interface Prefs {
  theme: "system" | "dark" | "light";
  closeToTray: boolean;
  collapsed: string[];
}

const KEY = "anygear.prefs";
const DEFAULTS: Prefs = { theme: "system", closeToTray: true, collapsed: ["other"] };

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
