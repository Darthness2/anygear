import { useEffect, useState } from "react";
import { inTauri } from "./backend.ts";
import { onWeb } from "./platform.ts";
import { Card } from "./cards.tsx";
import type { Prefs } from "./prefs.ts";
import { Updater } from "./Updater.tsx";
import { SITE, openExternal, reportBug } from "./report.ts";

async function autostart() {
  if (!inTauri) return null;
  return import("@tauri-apps/plugin-autostart");
}

function Row({ title, note, children }: { title: string; note: React.ReactNode; children: React.ReactNode }) {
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

/** One of the website's pages: a plain link on the website, the browser from the desktop app. */
function PageLink({ path, children }: { path: string; children: React.ReactNode }) {
  if (onWeb) {
    return (
      <a className="btn btn-ghost" href={path} target="_blank" rel="noopener">
        {children}
      </a>
    );
  }
  return (
    <button type="button" className="btn btn-ghost" onClick={() => openExternal(`${SITE}${path}`)}>
      {children}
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

      {onWeb ? (
        <Card title="This browser" className="settings-card">
          <Row
            title="Where your settings are kept"
            note="Profiles and remembered settings are saved in this browser, for this site only. Clearing the site’s data removes them, so export a profile to keep a copy."
          >
            <span />
          </Row>
          <Row
            title="Devices this site may use"
            note="Your browser remembers each device you add. To take one back, open the site’s settings from the icon left of the address bar."
          >
            <span />
          </Row>
        </Card>
      ) : (
      <Card title="General" className="settings-card">
        <Row
          title="Start AnyGear when you sign in"
          note="Opens quietly in the tray, so your devices keep their settings without you opening it."
        >
          <Switch on={startup ?? false} label="Start when you sign in" disabled={startup === null} onChange={(v) => void toggleStartup(v)} />
        </Row>
        <Row title="Keep running in the tray when closed" note="Closing the window leaves AnyGear in the tray. Quit it from the tray menu.">
          <Switch on={prefs.closeToTray} label="Keep running in the tray" onChange={(v) => onPrefs({ ...prefs, closeToTray: v })} />
        </Row>
      </Card>
      )}

      <Card title="Appearance" className="settings-card">
        <Row title="Theme" note="System follows your computer’s light or dark setting.">
          <div className="segmented segmented-inline" role="radiogroup" aria-label="Theme">
            {(["system", "dark", "light"] as const).map((t) => (
              <button key={t} type="button" role="radio" aria-checked={prefs.theme === t} onClick={() => onPrefs({ ...prefs, theme: t })}>
                {t === "system" ? "System" : t === "dark" ? "Dark" : "Light"}
              </button>
            ))}
          </div>
        </Row>
      </Card>

      <Card title="About" className="settings-card">
        <Row
          title="Version"
          note={
            <>
              Free software under the GPL 3.0 licence. Website: <span className="mono">anygear.app</span>
            </>
          }
        >
          <span className="mono setting-value">{version ?? "…"}</span>
        </Row>
        <Row
          title="Found a problem?"
          note="Opens a short form on GitHub with the app version filled in. Sending it needs a GitHub account, and reports are public."
        >
          <button type="button" className="btn btn-secondary" onClick={() => reportBug({ version })}>
            Report a bug
          </button>
        </Row>
        <Row
          title="Privacy and licences"
          note="AnyGear has no accounts and sends nothing about your devices anywhere. It’s free software with no warranty."
        >
          <div className="setting-links">
            <PageLink path="/privacy">Privacy</PageLink>
            <PageLink path="/legal">Terms and licences</PageLink>
          </div>
        </Row>
        {onWeb ? (
          <Row
            title="The desktop app"
            note="Applies your settings in the background, remembers sleeping wireless devices and adds sound devices. Free, like this page."
          >
            <a className="btn btn-secondary" href="/download">
              Download
            </a>
          </Row>
        ) : (
          <Updater version={null} inSettings />
        )}
      </Card>
    </div>
  );
}
