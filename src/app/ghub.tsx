import { useCallback, useEffect, useState } from "react";
import { errorText, readGhub } from "./backend.ts";
import type { Device, GhubProfile } from "./types.ts";

/**
 * Picking which of G HUB's profiles to add to a device, in the Profiles menu. Each says what
 * comes over and what doesn't before anything is added; adding one changes nothing on the
 * device until it is applied.
 */
export function GhubImport({
  device,
  busy,
  canLink,
  onBack,
  onImport,
}: {
  device: Device;
  busy: boolean;
  canLink: boolean;
  onBack: () => void;
  onImport: (ids: string[], link: boolean) => Promise<void>;
}) {
  /** Undefined while looking; null when G HUB's settings aren't on this computer. */
  const [found, setFound] = useState<GhubProfile[] | null | undefined>(undefined);
  const [problem, setProblem] = useState<string | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const [link, setLink] = useState(false);

  const { vendor_id, product_id } = device;
  const look = useCallback(
    async (pick: boolean) => {
      setProblem(null);
      try {
        const profiles = await readGhub({ vendor_id, product_id } as Device, pick);
        // Cancelling the file picker leaves what was there.
        if (pick && !profiles) return;
        setFound(profiles);
        setChosen((profiles ?? []).filter((p) => p.brought.length > 0).map((p) => p.id));
      } catch (e) {
        setFound((was) => was ?? null);
        setProblem(errorText(e));
      }
    },
    [vendor_id, product_id],
  );

  useEffect(() => {
    void look(false);
  }, [look]);

  const toggle = (id: string) => setChosen((c) => (c.includes(id) ? c.filter((i) => i !== id) : [...c, id]));
  const apps = (found ?? []).filter((p) => p.app && chosen.includes(p.id));

  return (
    <>
      <div className="pm-head">
        <h2>Import from G HUB</h2>
        <p>Adds them to this list. Nothing changes on the device until you apply one.</p>
      </div>

      {problem && (
        <p className="pm-hint" role="alert">
          {problem}
        </p>
      )}
      {found === undefined && !problem && <p className="pm-empty">Looking for G HUB’s profiles…</p>}
      {found === null && !problem && (
        <p className="pm-empty">
          G HUB’s settings aren’t on this computer. If you have them from another one, choose the file called <span className="mono">settings.db</span>.
        </p>
      )}
      {found?.length === 0 && !problem && <p className="pm-empty">G HUB has no settings for this device.</p>}

      {found && found.length > 0 && (
        <ul className="gh-list">
          {found.map((p) => (
            <li key={p.id}>
              <label className="gh-row" data-empty={p.brought.length === 0 || undefined}>
                <input type="checkbox" checked={chosen.includes(p.id)} disabled={busy || p.brought.length === 0} onChange={() => toggle(p.id)} />
                <span className="gh-name">{p.name}</span>
                <span className="gh-facts">{p.brought.length > 0 ? p.brought.join(" · ") : "Nothing AnyGear can bring over"}</span>
                {p.left.length > 0 && (
                  <span className="gh-facts gh-left">
                    Left out:
                    {p.left.map((l) => (
                      <span key={l}>{l}</span>
                    ))}
                  </span>
                )}
              </label>
            </li>
          ))}
        </ul>
      )}

      {canLink && apps.length > 0 && (
        <label className="gh-link">
          <input type="checkbox" checked={link} disabled={busy} onChange={() => setLink((l) => !l)} />
          <span>
            Switch by app, as in G HUB
            <span className="gh-facts" style={{ display: "block" }}>
              {apps.map((p) => p.app).join(", ")}
            </span>
          </span>
        </label>
      )}

      <div className="gh-actions">
        {found && found.length > 0 ? (
          <button type="button" className="btn btn-primary btn-small" disabled={busy || chosen.length === 0} onClick={() => void onImport(chosen, link && apps.length > 0)}>
            {chosen.length > 1 ? `Import ${chosen.length} profiles` : "Import"}
          </button>
        ) : (
          found !== undefined && (
            <button type="button" className="btn btn-primary btn-small" disabled={busy} onClick={() => void look(true)}>
              Choose a file
            </button>
          )
        )}
        <button type="button" className="btn btn-ghost btn-small" disabled={busy} onClick={onBack}>
          Back
        </button>
      </div>
    </>
  );
}
