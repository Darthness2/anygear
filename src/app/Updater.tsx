import { useCallback, useEffect, useState } from "react";
import { cancelUpdate, errorText, inTauri, prepareUpdate, useMock } from "./backend.ts";

/** Check again this often while the app is open. */
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

type State =
  | { step: "idle" }
  | { step: "checking" }
  | { step: "current" }
  | { step: "available"; version: string; notes: string | null }
  | { step: "downloading"; version: string; done: number; total: number | null }
  | { step: "restarting"; version: string }
  | { step: "error"; message: string };

interface Found {
  version: string;
  notes: string | null;
  install: (progress: (done: number, total: number | null) => void) => Promise<void>;
}

async function findUpdate(): Promise<Found | null> {
  if (useMock) {
    if (new URLSearchParams(location.search).get("update") !== "1") return null;
    return {
      version: "0.3.0",
      notes: "Mock update for checking the interface.",
      install: async (progress) => {
        for (let i = 1; i <= 20; i++) {
          await new Promise((r) => setTimeout(r, 80));
          progress(i * 50_000, 1_000_000);
        }
      },
    };
  }
  if (!inTauri) return null;
  const { check } = await import("@tauri-apps/plugin-updater");
  const update = await check();
  if (!update) return null;
  return {
    version: update.version,
    notes: update.body ?? null,
    install: async (progress) => {
      let done = 0;
      let total: number | null = null;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") total = event.data.contentLength ?? null;
        if (event.event === "Progress") done += event.data.chunkLength;
        progress(done, total);
      });
    },
  };
}

async function restart() {
  if (useMock) return location.reload();
  const { relaunch } = await import("@tauri-apps/plugin-process");
  await relaunch();
}

/**
 * Checking for and installing updates. In the sidebar it is a quiet line at the bottom; in
 * Settings (`inSettings`) it is a settings row with a proper button.
 */
export function Updater({ version, inSettings }: { version: string | null; inSettings?: boolean }) {
  const [state, setState] = useState<State>({ step: "idle" });
  const [found, setFound] = useState<Found | null>(null);

  const runCheck = useCallback(async (quiet: boolean) => {
    if (!quiet) setState({ step: "checking" });
    try {
      const update = await findUpdate();
      setFound(update);
      setState(update ? { step: "available", version: update.version, notes: update.notes } : { step: quiet ? "idle" : "current" });
    } catch (error) {
      // A quiet background check that fails (offline) shouldn't nag.
      setState(quiet ? { step: "idle" } : { step: "error", message: errorText(error) });
    }
  }, []);

  useEffect(() => {
    void runCheck(true);
    const timer = window.setInterval(() => void runCheck(true), CHECK_EVERY_MS);
    return () => window.clearInterval(timer);
  }, [runCheck]);

  const install = async () => {
    if (!found) return;
    const v = found.version;
    setState({ step: "downloading", version: v, done: 0, total: null });
    try {
      await prepareUpdate();
      await found.install((done, total) => setState({ step: "downloading", version: v, done, total }));
      setState({ step: "restarting", version: v });
      await restart();
    } catch (error) {
      // The app keeps working: let it start the service again.
      await cancelUpdate().catch(() => {});
      setState({ step: "error", message: errorText(error) });
    }
  };

  const pct =
    state.step === "downloading" && state.total ? Math.min(100, (state.done / state.total) * 100) : state.step === "restarting" ? 100 : 0;
  const progress = (state.step === "downloading" || state.step === "restarting") && (
    <div className="progress" role="progressbar" aria-label="Update progress" aria-valuenow={Math.round(pct)} aria-valuemin={0} aria-valuemax={100}>
      <span style={{ width: `${pct}%` }} data-indeterminate={(state.step === "downloading" && !state.total) || undefined} />
    </div>
  );

  if (inSettings) {
    return (
      <div className="setting-row">
        <div>
          <p className="setting-title">Updates</p>
          <p className="setting-note" aria-live="polite">
            {state.step === "idle" && "AnyGear checks when it opens and every few hours."}
            {state.step === "checking" && "Checking for updates…"}
            {state.step === "current" && "AnyGear is up to date."}
            {state.step === "error" && <span className="version-error">{state.message}</span>}
            {state.step === "available" && <>AnyGear {state.version} is available.</>}
            {state.step === "downloading" && <>Downloading {state.version}…</>}
            {state.step === "restarting" && <>Restarting to finish…</>}
          </p>
        </div>
        {state.step === "available" ? (
          <button type="button" className="btn btn-primary btn-small" onClick={() => void install()}>
            Update and restart
          </button>
        ) : progress ? (
          <div className="setting-progress">{progress}</div>
        ) : (
          <button
            type="button"
            className="btn btn-secondary btn-small"
            onClick={() => void runCheck(false)}
            disabled={state.step === "checking"}
          >
            {state.step === "checking" ? "Checking…" : state.step === "error" ? "Try again" : "Check for updates"}
          </button>
        )}
      </div>
    );
  }

  if (state.step === "available" || state.step === "downloading" || state.step === "restarting") {
    return (
      <div className="update" data-step={state.step}>
        <p className="update-title">
          {state.step === "available" && <>AnyGear {state.version} is available</>}
          {state.step === "downloading" && <>Downloading {state.version}…</>}
          {state.step === "restarting" && <>Restarting to finish…</>}
        </p>
        {state.step === "available" ? (
          <button type="button" className="btn btn-primary btn-small update-button" onClick={() => void install()}>
            Update and restart
          </button>
        ) : (
          progress
        )}
      </div>
    );
  }

  return (
    <button
      type="button"
      className="version-line"
      onClick={() => void runCheck(false)}
      disabled={state.step === "checking"}
      title="Check for updates"
    >
      <span>
        {state.step === "checking" && "Checking for updates…"}
        {state.step === "current" && "AnyGear is up to date"}
        {state.step === "error" && <span className="version-error">{state.message}</span>}
        {state.step === "idle" && "Check for updates"}
      </span>
      {version && <span className="mono">{version}</span>}
    </button>
  );
}
