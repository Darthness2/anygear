import { useEffect, useState } from "react";
import { inTauri } from "./backend.ts";
import type { Prefs } from "./prefs.ts";
import { Updater } from "./Updater.tsx";

async function autostart() {
  if (!inTauri) return null;
  return import("@tauri-apps/plugin-autostart");
}

function Row({ title, note, children }: { title: string; note: string; children: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div>
        <p className="setting-title">{title}</p>
        <p className="setting-note">{note}</p>
      </div>
      {children}
    </div>
  );
}

function Switch({ on, label, onChange, disabled }: { on: boolean; label: string; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button type="button" role="switch" className="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)}>
      <span />
    </button>
  );
}

/** AnyGear's own settings. */
export function SettingsPage({ prefs, onPrefs, version }: { prefs: Prefs; onPrefs: (p: Prefs) => void; version: string | null }) {
  const [startup, setStartup] = useState<boolean | null>(null);

  useEffect(() => {
    void autostart().then((a) => a?.isEnabled().then(setStartup).catch(() => setStartup(null)));
  }, []);

  const toggleStartup = async (on: boolean) => {
    const a = await autostart();
    if (!a) return;
    await (on ? a.enable() : a.disable());
    setStartup(await a.isEnabled());
  };

  return (
    <div className="settings-page">
      <header className="page-head">
        <h1>Settings</h1>
      </header>

      <section className="card settings-card">
        <h3>General</h3>
        <Row
          title="Start AnyGear when you sign in"
          note="Opens quietly in the tray, so your devices keep their settings without you opening it."
        >
          <Switch on={startup ?? false} label="Start when you sign in" disabled={startup === null} onChange={(v) => void toggleStartup(v)} />
        </Row>
        <Row title="Keep running in the tray when closed" note="Closing the window leaves AnyGear in the tray. Quit it from the tray menu.">
          <Switch on={prefs.closeToTray} label="Keep running in the tray" onChange={(v) => onPrefs({ ...prefs, closeToTray: v })} />
        </Row>
      </section>

      <section className="card settings-card">
        <h3>Appearance</h3>
        <Row title="Theme" note="System follows your computer’s light or dark setting.">
          <div className="segmented segmented-inline" role="radiogroup" aria-label="Theme">
            {(["system", "dark", "light"] as const).map((t) => (
              <button key={t} type="button" role="radio" aria-checked={prefs.theme === t} onClick={() => onPrefs({ ...prefs, theme: t })}>
                {t === "system" ? "System" : t === "dark" ? "Dark" : "Light"}
              </button>
            ))}
          </div>
        </Row>
      </section>

      <section className="card settings-card">
        <h3>About</h3>
        <Row title="Version" note="AnyGear updates itself: it checks when it opens and every few hours.">
          <span className="mono setting-value">{version ?? "…"}</span>
        </Row>
        <div className="settings-updater">
          <Updater version={null} />
        </div>
        <p className="setting-note">
          Free software under the GPL 3.0 licence. Website: <span className="mono">anygear.app</span>
        </p>
      </section>
    </div>
  );
}
