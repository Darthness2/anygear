import { Check, ChevronDown, Download, Pencil, Trash2, Upload, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { recentApps } from "./backend.ts";
import { GhubImport } from "./ghub.tsx";
import type { Device, ProfileInfo, ProfileList, RecentApps } from "./types.ts";

/** What the menu asks the page to do; the page runs it, shows the result and refreshes. */
export type ProfileAction =
  | { kind: "apply"; name: string }
  | { kind: "save"; name: string }
  | { kind: "rename"; name: string; to: string }
  | { kind: "delete"; name: string }
  | { kind: "export"; name: string }
  | { kind: "import" }
  | { kind: "ghub"; ids: string[]; link: boolean }
  | { kind: "link"; app: string; name: string }
  | { kind: "unlink"; app: string }
  | { kind: "fallback"; name: string };

/**
 * A device's saved setups, in its header: the one in use, switching between them, saving the
 * current settings, and moving them to and from files. "Original" is how the device was before
 * AnyGear first changed it.
 */
/** `ghub` is the device when it is one G HUB may have profiles for, on a computer that can look. */
export function ProfileMenu({ list, busy, perApp, rateRestarts, ghub, onAction }: { list: ProfileList; busy: boolean; perApp: boolean; rateRestarts: boolean; ghub?: Device; onAction: (a: ProfileAction) => Promise<boolean> }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null);
  const [fromGhub, setFromGhub] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        button.current?.focus();
      }
    };
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);

  useEffect(() => {
    if (!open) {
      setRenaming(null);
      setConfirm(null);
      setFromGhub(false);
    }
  }, [open]);

  const active = list.active;
  const run = async (a: ProfileAction, close = false) => {
    const ok = await onAction(a);
    if (ok && close) setOpen(false);
    return ok;
  };

  const choose = (p: ProfileInfo) => {
    // Switching away from edited settings, or back to how the profile was saved, loses them; ask once, in place.
    if (list.changed && active && confirm !== `apply:${p.name}`) {
      setConfirm(`apply:${p.name}`);
      return;
    }
    setConfirm(null);
    void run({ kind: "apply", name: p.name }, true);
  };

  const label = active ?? "Profiles";
  const typed = name.trim();
  // "Original" is how the device came; saving under a name that's taken replaces that profile.
  const reserved = typed.toLowerCase() === "original";
  const replaces = !reserved && list.profiles.some((p) => !p.original && p.name === typed);

  return (
    <div className="pm" ref={root}>
      <button
        ref={button}
        type="button"
        className="btn btn-secondary btn-small pm-button"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <span className="pm-label">{label}</span>
        {active && list.changed && (
          <span className="pm-edited" title="Changed since it was saved">
            edited
          </span>
        )}
        <ChevronDown size={14} aria-hidden="true" />
      </button>

      {open && fromGhub && ghub && (
        <div className="pm-panel" role="dialog" aria-label="Import from G HUB">
          <GhubImport
            device={ghub}
            busy={busy}
            canLink={perApp}
            onBack={() => setFromGhub(false)}
            onImport={async (ids, link) => {
              if (await run({ kind: "ghub", ids, link })) setFromGhub(false);
            }}
          />
        </div>
      )}

      {open && !(fromGhub && ghub) && (
        <div className="pm-panel" role="dialog" aria-label="Profiles">
          <div className="pm-head">
            <h2>Profiles</h2>
            <p>Whole setups, saved on this computer.</p>
          </div>

          {list.profiles.length === 0 ? (
            <p className="pm-empty">No profiles yet. Save the current settings to make one.</p>
          ) : (
            <ul className="pm-list">
              {list.profiles.map((p) => (
                <li key={p.name} className="pm-row" data-active={p.name === active || undefined}>
                  {renaming === p.name ? (
                    <form
                      className="pm-rename"
                      onSubmit={async (e) => {
                        e.preventDefault();
                        if (await run({ kind: "rename", name: p.name, to: newName })) setRenaming(null);
                      }}
                    >
                      <input
                        className="input"
                        aria-label={`New name for ${p.name}`}
                        value={newName}
                        maxLength={40}
                        autoFocus
                        onChange={(e) => setNewName(e.target.value)}
                      />
                      <button type="submit" className="btn btn-primary btn-small" disabled={busy || !newName.trim()}>
                        Rename
                      </button>
                      <button type="button" className="btn btn-ghost btn-small" onClick={() => setRenaming(null)}>
                        Cancel
                      </button>
                    </form>
                  ) : confirm === `apply:${p.name}` ? (
                    <div className="pm-confirm">
                      <span>Changes since you saved {active} will be lost.</span>
                      <button type="button" className="btn btn-primary btn-small" disabled={busy} onClick={() => choose(p)}>
                        {p.name === active ? `Go back to ${p.name}` : `Apply ${p.name}`}
                      </button>
                      <button type="button" className="btn btn-ghost btn-small" onClick={() => setConfirm(null)}>
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <>
                      <button type="button" className="pm-apply" disabled={busy} onClick={() => choose(p)} aria-current={p.name === active || undefined}>
                        <span className="pm-check" aria-hidden="true">
                          {p.name === active && <Check size={14} />}
                        </span>
                        <span className="pm-name">{p.name}</span>
                        {p.original && <span className="pm-note">before AnyGear</span>}
                      </button>
                      <span className="pm-tools">
                        <button type="button" className="icon-only" aria-label={`Export ${p.name}`} title="Export to a file" onClick={() => void run({ kind: "export", name: p.name })}>
                          <Download size={14} />
                        </button>
                        {!p.original && (
                          <>
                            <button
                              type="button"
                              className="icon-only"
                              aria-label={`Rename ${p.name}`}
                              title="Rename"
                              onClick={() => {
                                setRenaming(p.name);
                                setNewName(p.name);
                              }}
                            >
                              <Pencil size={14} />
                            </button>
                            {confirm === `delete:${p.name}` ? (
                              <button type="button" className="btn btn-danger btn-small" disabled={busy} onClick={() => void run({ kind: "delete", name: p.name })}>
                                Delete
                              </button>
                            ) : (
                              <button type="button" className="icon-only" aria-label={`Delete ${p.name}`} title="Delete" onClick={() => setConfirm(`delete:${p.name}`)}>
                                <Trash2 size={14} />
                              </button>
                            )}
                          </>
                        )}
                      </span>
                    </>
                  )}
                </li>
              ))}
            </ul>
          )}

          <form
            className="pm-save"
            onSubmit={async (e) => {
              e.preventDefault();
              if (await run({ kind: "save", name })) setName("");
            }}
          >
            <label className="pm-save-label" htmlFor="pm-new">
              Save current settings as
            </label>
            <div className="pm-save-row">
              <input id="pm-new" className="input" placeholder="Name, like Gaming" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
              <button type="submit" className="btn btn-primary btn-small" disabled={busy || !typed || reserved}>
                {replaces ? "Replace" : "Save"}
              </button>
            </div>
            {(reserved || replaces) && (
              <p className="pm-hint">
                {reserved ? "Original is kept for how the device was before AnyGear. Choose another name." : `This replaces the profile called ${typed}.`}
              </p>
            )}
            {active && active !== "Original" && list.changed && (
              <button type="button" className="btn btn-ghost btn-small pm-update" disabled={busy} onClick={() => void run({ kind: "save", name: active })}>
                Update {active} with the current settings
              </button>
            )}
          </form>

          <div className="pm-imports">
            <button type="button" className="btn btn-ghost btn-small" disabled={busy} onClick={() => void run({ kind: "import" })}>
              <Upload size={14} aria-hidden="true" />
              Import from a file
            </button>
            {ghub && (
              <button type="button" className="btn btn-ghost btn-small" disabled={busy} onClick={() => setFromGhub(true)}>
                Import from G HUB
              </button>
            )}
          </div>

          {perApp && list.profiles.length > 0 && <AppSwitching list={list} busy={busy} rateRestarts={rateRestarts} run={run} />}
        </div>
      )}
    </div>
  );
}

/**
 * Per-app profiles: apps that switch the device to a profile when they come to the front, and
 * what other apps get. The service does the switching, so it works with this window closed.
 */
function AppSwitching({ list, busy, rateRestarts, run }: { list: ProfileList; busy: boolean; rateRestarts: boolean; run: (a: ProfileAction) => Promise<boolean> }) {
  const [apps, setApps] = useState<RecentApps | null>(null);
  const [app, setApp] = useState("");
  const [profile, setProfile] = useState("");
  const links = list.apps ?? [];
  const names = list.profiles.map((p) => p.name);
  const chosen = names.includes(profile) ? profile : names.find((n) => n !== "Original") ?? names[0];

  useEffect(() => {
    let live = true;
    recentApps()
      .then((a) => live && setApps(a))
      .catch(() => live && setApps(null));
    return () => {
      live = false;
    };
  }, []);

  const typed = app.trim();
  const suggestions = (apps?.recent ?? []).filter((a) => !links.some((l) => l.app === a));

  return (
    <section className="pm-apps" aria-labelledby="pm-apps-title">
      <div className="pm-head">
        <h2 id="pm-apps-title">Switch by app</h2>
        <p>When one of these apps comes to the front, the profile switches by itself, even with AnyGear closed.</p>
      </div>
      {apps && !apps.watching && apps.reason && <p className="pm-hint">{apps.reason}</p>}

      {rateRestarts && <p className="pm-hint">The polling rate stays as it is, because changing it restarts the keyboard. Choose a profile above to change that too.</p>}

      {links.length > 0 && (
        <ul className="pm-links">
          {links.map((l) => (
            <li key={l.app} className="pm-link">
              <span className="pm-link-app" title={l.app}>
                {l.app}
              </span>
              <span className="pm-link-profile">{l.profile}</span>
              <button type="button" className="icon-only" aria-label={`Stop switching for ${l.app}`} title="Remove" disabled={busy} onClick={() => void run({ kind: "unlink", app: l.app })}>
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}

      <form
        className="pm-link-add"
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run({ kind: "link", app: typed, name: chosen })) setApp("");
        }}
      >
        <input className="input" list="pm-recent-apps" aria-label="App" placeholder="App, like game.exe" value={app} maxLength={100} onChange={(e) => setApp(e.target.value)} />
        <datalist id="pm-recent-apps">
          {suggestions.map((a) => (
            <option key={a} value={a} />
          ))}
        </datalist>
        <select className="select" aria-label="Profile for this app" value={chosen} onChange={(e) => setProfile(e.target.value)}>
          {names.map((n) => (
            <option key={n} value={n}>
              {n}
            </option>
          ))}
        </select>
        <button type="submit" className="btn btn-secondary btn-small" disabled={busy || !typed}>
          Add
        </button>
      </form>

      <label className="pm-fallback">
        <span>Other apps</span>
        <select className="select" value={list.fallback ?? ""} disabled={busy} onChange={(e) => void run({ kind: "fallback", name: e.target.value })}>
          <option value="">Keep the current profile</option>
          {names.map((n) => (
            <option key={n} value={n}>
              Switch to {n}
            </option>
          ))}
        </select>
      </label>

      {list.changed && list.active && (links.length > 0 || list.fallback) && (
        <p className="pm-hint">Switching waits until you save or undo your changes to {list.active}, so they aren’t lost.</p>
      )}
    </section>
  );
}
