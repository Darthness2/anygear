import { useCallback, useEffect, useRef, useState } from "react";
import { errorText, ffbBegin, ffbEnd, ffbStep, gamesCall, gamesList, inTauri, makeLut, saveLut, useMock } from "./backend.ts";
import { Card } from "./cards.tsx";
import { type FfbLut, type FfbStep, type GameStatus, MODES, type Mode, curvePath, levels, lutFileName } from "./ffbRun.ts";
import type { Device } from "./types.ts";

type Phase =
  | { step: "idle" }
  | { step: "running"; done: number; total: number }
  | { step: "done"; lut: FfbLut }
  | { step: "failed"; message: string };

const SIZE = 200;
/** The desktop app (or its development mock) can find the games and write their settings. */
const canInstall = inTauri || useMock;

/**
 * Measures the wheel's force feedback and makes a correction file (LUT) that Assetto Corsa and
 * BeamNG.drive load; in the desktop app, puts it in the games too. The wheel turns by itself
 * during the test; leaving the tab stops it.
 */
export function FfbLutCard({ device, name }: { device: Device; name: string }) {
  const [phase, setPhase] = useState<Phase>({ step: "idle" });
  const [mode, setMode] = useState<Mode>("quick");
  const stop = useRef(false);
  const running = useRef(false);

  // Leaving the tab mid-run stops at the next step and gives the wheel its settings back.
  useEffect(
    () => () => {
      stop.current = true;
    },
    [],
  );

  const run = async () => {
    if (running.current) return;
    running.current = true;
    stop.current = false;
    const plan = levels(MODES[mode].strengths);
    const steps: FfbStep[] = [];
    setPhase({ step: "running", done: 0, total: plan.length });
    try {
      await ffbBegin(device);
      for (const level of plan) {
        if (stop.current) break;
        steps.push(await ffbStep(device, level));
        setPhase({ step: "running", done: steps.length, total: plan.length });
      }
    } catch (e) {
      stop.current = true;
      setPhase({ step: "failed", message: errorText(e) });
    } finally {
      try {
        await ffbEnd(device);
      } catch (e) {
        setPhase({ step: "failed", message: `${errorText(e)} Unplug the wheel and plug it back in to reset it.` });
        stop.current = true;
      }
      running.current = false;
    }
    if (stop.current) {
      setPhase((p) => (p.step === "failed" ? p : { step: "idle" }));
      return;
    }
    try {
      setPhase({ step: "done", lut: await makeLut(device, steps) });
    } catch (e) {
      setPhase({ step: "failed", message: errorText(e) });
    }
  };

  const fileName = lutFileName(name);

  return (
    <Card title="Force feedback LUT" wide>
      <p className="card-note">
        Gear-driven wheels barely react to light forces and grow unevenly above that, so small details get lost. AnyGear
        measures how your wheel responds and makes a correction file (LUT) for Assetto Corsa and BeamNG.drive, so what
        the game asks for is what you feel.
      </p>

      {phase.step === "idle" && (
        <>
          <ul className="ffb-before">
            <li>Close any game that uses the wheel.</li>
            <li>Make room around it: the wheel turns by itself, in both directions, until the test ends.</li>
            <li>Keep your hands off the wheel and don’t knock the desk.</li>
          </ul>
          <div className="segmented ffb-modes" role="radiogroup" aria-label="How thorough">
            {(Object.keys(MODES) as Mode[]).map((m) => (
              <button key={m} type="button" role="radio" aria-checked={mode === m} onClick={() => setMode(m)}>
                {MODES[m].label} <span className="ffb-mode-time">{MODES[m].time}</span>
              </button>
            ))}
          </div>
          <div className="ffb-actions">
            <button type="button" className="btn btn-primary" onClick={() => void run()}>
              Start the test
            </button>
          </div>
        </>
      )}

      {phase.step === "running" && (
        <>
          <p className="ffb-status" aria-live="polite">
            Measuring <span className="mono">{phase.done}</span> of <span className="mono">{phase.total}</span>. Hands off the
            wheel.
          </p>
          <div className="progress" role="progressbar" aria-label="Test progress" aria-valuenow={phase.done} aria-valuemin={0} aria-valuemax={phase.total}>
            <span style={{ width: `${(phase.done / phase.total) * 100}%` }} />
          </div>
          <div className="ffb-actions">
            <button type="button" className="btn btn-secondary" onClick={() => (stop.current = true)}>
              Stop
            </button>
          </div>
        </>
      )}

      {phase.step === "failed" && (
        <>
          <p className="card-hint" role="alert">
            {phase.message}
          </p>
          <div className="ffb-actions">
            <button type="button" className="btn btn-secondary" onClick={() => setPhase({ step: "idle" })}>
              Try again
            </button>
          </div>
        </>
      )}

      {phase.step === "done" && (
        <>
          <div className="ffb-result">
            <svg className="ffb-chart" viewBox={`0 0 ${SIZE} ${SIZE}`} role="img" aria-label="Your wheel's measured response and the correction">
              <path className="ffb-grid" d={`M0 ${SIZE / 2}H${SIZE}M${SIZE / 2} 0V${SIZE}`} />
              <path className="ffb-linear" d={`M0 ${SIZE}L${SIZE} 0`} />
              <path className="ffb-response" d={curvePath(phase.lut.response, SIZE)} />
              <path className="ffb-correction" d={curvePath(phase.lut.points, SIZE)} />
            </svg>
            <div className="ffb-facts">
              <p>
                <span className="ffb-key ffb-key-response" /> Your wheel, as measured
              </p>
              <p>
                <span className="ffb-key ffb-key-correction" /> The correction
              </p>
              <p className="card-note">
                Forces under <span className="mono">{Math.round(phase.lut.dead_zone * 100)}%</span> didn’t move the wheel at
                all. The correction lifts light forces past that point, so you feel them.
              </p>
            </div>
          </div>
          {phase.lut.noisy && (
            <p className="card-hint ffb-warn" role="status">
              The measurements disagree more than they should, as if something touched the wheel. Measure again with your
              hands off and the desk still; Precise averages out more.
            </p>
          )}
          {phase.lut.clipped && (
            <p className="card-hint ffb-warn" role="status">
              The strongest pushes reached the end of the wheel’s turn, so they read low. Check nothing stops the wheel turning,
              then measure again.
            </p>
          )}
          {canInstall ? <GamesPanel lut={phase.lut} fileName={fileName} /> : <ManualSave lut={phase.lut} fileName={fileName} />}
          <div className="ffb-actions">
            <button type="button" className="btn btn-ghost" onClick={() => setPhase({ step: "idle" })}>
              Measure again
            </button>
          </div>
          <details className="ffb-howto">
            <summary>For the best result</summary>
            <ul>
              <li>
                In Logitech G HUB, leave the wheel’s force feedback strength at 100%. AnyGear measured the wheel at full
                strength, so a lower setting shifts the curve.
              </li>
              <li>Set the game’s own minimum force (or dead zone removal) to 0: the LUT already does that job, and both together overshoot.</li>
              <li>Measure again if you change the wheel, its firmware or its mounting.</li>
            </ul>
          </details>
          <details className="ffb-howto">
            <summary>How to tell it’s working</summary>
            <ul>
              <li>
                Drive slowly in a straight line and make small movements around the centre. With the LUT you feel the tyres
                straight away; without it the centre feels dead until you turn further.
              </li>
              <li>Compare: remove the LUT, drive the same corner, and put it back.</li>
              <li>
                BeamNG.drive shows the curve under your wheel’s force feedback settings once response correction is on (some
                versions show the graph blank even though the curve is used).
              </li>
            </ul>
          </details>
        </>
      )}
    </Card>
  );
}

/** Desktop app: finds the games, puts the LUT in each, says whether it will take effect. */
function GamesPanel({ lut, fileName }: { lut: FfbLut; fileName: string }) {
  const [games, setGames] = useState<GameStatus[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setGames(await gamesList());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => void refresh(), [refresh]);

  const act = async (method: "install" | "remove", game: GameStatus["game"]) => {
    setBusy(game);
    try {
      const updated = await gamesCall(method, game, fileName, method === "install" ? lut.text : undefined);
      setGames((all) => all?.map((g) => (g.game === game ? updated : g)) ?? [updated]);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="ffb-games">
      <div className="ffb-games-head">
        <h4>Use it in your games</h4>
        <button type="button" className="btn btn-ghost btn-small" disabled={!!busy} onClick={() => void refresh()}>
          Check again
        </button>
      </div>
      {games === null && !error && <p className="card-note">Looking for your games…</p>}
      {games?.map((g) => (
        <div key={g.game} className="ffb-game" data-found={g.found || undefined}>
          <div className="ffb-game-main">
            <p className="ffb-game-name">
              <span className="status-dot" data-state={g.active && g.ours ? "ok" : g.found ? "idle" : "off"} aria-hidden="true" />
              {g.name}
            </p>
            <p className="ffb-game-state">
              {!g.found
                ? "Not found on this computer."
                : g.active
                  ? g.ours
                    ? `Uses AnyGear’s LUT (${g.active}).`
                    : `Uses another LUT (${g.active}).`
                  : "Not using a LUT."}
            </p>
            {g.notes.map((n) => (
              <p key={n} className="card-note ffb-game-note">
                {n}
              </p>
            ))}
            {g.folder && <p className="mono ffb-game-folder">{g.folder}</p>}
          </div>
          {g.found && (
            <div className="ffb-game-actions">
              <button type="button" className="btn btn-primary btn-small" disabled={!!busy} onClick={() => void act("install", g.game)}>
                {busy === g.game ? "Working…" : g.active && g.ours ? "Update" : "Use this LUT"}
              </button>
              {g.can_remove && (
                <button type="button" className="btn btn-ghost btn-small" disabled={!!busy} onClick={() => void act("remove", g.game)}>
                  Remove
                </button>
              )}
            </div>
          )}
        </div>
      ))}
      {error && (
        <p className="card-hint" role="alert">
          {error}
        </p>
      )}
      <p className="card-note">
        AnyGear only changes the games’ settings files, and keeps a copy of anything it replaces: Remove puts it back.{" "}
        <button
          type="button"
          className="link-button"
          onClick={() => void saveLut(lut.text, fileName).then((ok) => ok && setSaved(true), (e) => setError(errorText(e)))}
        >
          Save the file yourself
        </button>
        {saved && " (saved)"}
      </p>
    </div>
  );
}

/** Website: the file to download, and where to put it in each game. */
function ManualSave({ lut, fileName }: { lut: FfbLut; fileName: string }) {
  const [error, setError] = useState<string | null>(null);
  const save = (name: string) => void saveLut(lut.text, name).catch((e) => setError(errorText(e)));
  return (
    <>
      <div className="ffb-actions">
        <button type="button" className="btn btn-primary" onClick={() => save(fileName)}>
          Save for Assetto Corsa
        </button>
        <button type="button" className="btn btn-secondary" onClick={() => save("wheel.lut")}>
          Save for BeamNG.drive
        </button>
      </div>
      <p className="card-note">The desktop app finds your games and puts the LUT in them for you.</p>
      {error && (
        <p className="card-hint" role="alert">
          {error}
        </p>
      )}
      <details className="ffb-howto">
        <summary>Assetto Corsa</summary>
        <ol>
          <li>
            Put <span className="mono">{fileName}</span> in <span className="mono">Documents\Assetto Corsa\cfg</span>.
          </li>
          <li>
            In that folder, open <span className="mono">ff_post_process.ini</span> and set <span className="mono">TYPE=LUT</span>{" "}
            and <span className="mono">ENABLED=1</span> under <span className="mono">[HEADER]</span>, and{" "}
            <span className="mono">CURVE={fileName}</span> under <span className="mono">[LUT]</span>.
          </li>
          <li>If you use Content Manager, it may write that file over: check its force feedback post-processing uses the LUT.</li>
        </ol>
      </details>
      <details className="ffb-howto">
        <summary>BeamNG.drive</summary>
        <ol>
          <li>
            The file must be called <span className="mono">wheel.lut</span>. Put it in your user folder under{" "}
            <span className="mono">settings\inputmaps</span> (the launcher’s Manage User Folder opens it), and move away any
            other <span className="mono">wheel.*</span> file there.
          </li>
          <li>In Options, Controls, open your wheel’s force feedback settings and turn on “Use response correction curve”.</li>
          <li>
            Press <kbd>Ctrl</kbd> <kbd>L</kbd> or restart the game.
          </li>
        </ol>
      </details>
    </>
  );
}
