import { useEffect, useState } from "react";
import { closeRival, errorText, rivalApps } from "./backend.ts";
import type { RivalApp } from "./types.ts";

/** How often to look again for G HUB, Synapse and iCUE. */
const EVERY_MS = 15_000;

/**
 * Says when G HUB, Logitech Gaming Software, Synapse or iCUE is running, because they put their own
 * settings back over AnyGear's, and offers to close them. Desktop app only.
 */
export function RivalsNotice() {
  const [running, setRunning] = useState<RivalApp[]>([]);
  const [dismissed, setDismissed] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    const look = () =>
      rivalApps()
        .then((r) => live && setRunning(r))
        .catch(() => undefined);
    void look();
    const timer = setInterval(look, EVERY_MS);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, []);

  const shown = running.filter((r) => !dismissed.includes(r.name));
  if (shown.length === 0) {
    // After closing one, say how to stop it starting again.
    if (!message) return null;
    return (
      <div className="notice panel rivals" role="status">
        <p className="rivals-message">{message}</p>
        <div className="notice-actions">
          <button type="button" className="btn btn-ghost" onClick={() => setMessage(null)}>
            OK
          </button>
        </div>
      </div>
    );
  }
  const rival = shown[0];

  const close = async () => {
    setBusy(rival.name);
    setMessage(null);
    try {
      const left = await closeRival(rival.name);
      setMessage(
        left.length === 0
          ? `${rival.name} is closed. ${rival.startup}`
          : `Some of ${rival.name} kept running (${left.join(", ")}): its background service needs administrator rights to stop. ${rival.startup}`,
      );
      setRunning(await rivalApps());
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="notice panel rivals" role="status">
      <h2>{rival.name} is running</h2>
      <p>
        It talks to the same devices and puts its own settings back over AnyGear’s, so changes may not stick. Close it while you use AnyGear.
      </p>
      {message && <p className="rivals-message">{message}</p>}
      <div className="notice-actions">
        <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={() => void close()}>
          {busy ? "Closing…" : `Close ${rival.name}`}
        </button>
        <button type="button" className="btn btn-ghost" onClick={() => setDismissed([...dismissed, rival.name])}>
          Keep it running
        </button>
      </div>
    </div>
  );
}
