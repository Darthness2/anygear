import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorText, ffbBegin, ffbEnd, ffbStep, gameLuts, gamesCall, gamesFile, gamesList, gamesReveal, inTauri, makeLut, saveLut, useMock } from "./backend.ts";
import { Card } from "./cards.tsx";
import {
  type FfbLut,
  type FfbStep,
  type GameLut,
  type GameStatus,
  MODES,
  type Mode,
  type SavedLut,
  addSaved,
  curvePath,
  levels,
  lift,
  lutFileName,
  parseLut,
  readSaved,
  sameLut,
} from "./ffbRun.ts";
import { holdDevice } from "./held.ts";
import type { Device } from "./types.ts";

type Phase =
  | { step: "idle" }
  | { step: "running"; done: number; total: number }
  | { step: "ending" }
  | { step: "done"; lut: FfbLut }
  | { step: "failed"; message: string };

const SIZE = 200;
/** The desktop app (or its development mock) can find the games and write their settings. */
const canInstall = inTauri || useMock;
const STORE = "anygear.luts";

/** The LUTs AnyGear made, kept in this app (or browser) between visits. */
function useSaved(): [SavedLut[], (change: (list: SavedLut[]) => SavedLut[]) => void] {
  const [list, setList] = useState<SavedLut[]>(() => {
    try {
      return readSaved(localStorage.getItem(STORE));
    } catch {
      return [];
    }
  });
  const update = useCallback((change: (list: SavedLut[]) => SavedLut[]) => {
    setList((old) => {
      const next = change(old);
      try {
        localStorage.setItem(STORE, JSON.stringify(next));
      } catch {
        // Storage full or blocked: the list still works until the app closes.
      }
      return next;
    });
  }, []);
  return [list, update];
}

interface Games {
  list: GameStatus[] | null;
  luts: GameLut[];
  busy: boolean;
  error: string | null;
  refresh: () => Promise<void>;
  act: (method: "install" | "use" | "remove", game: GameStatus["game"], file: string, text?: string) => Promise<void>;
}

/** The games on this computer and the LUTs in their folders (desktop app only). */
function useGames(): Games {
  const [list, setList] = useState<GameStatus[] | null>(null);
  const [luts, setLuts] = useState<GameLut[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const refresh = useCallback(async () => {
    if (!canInstall) return;
    try {
      const [games, files] = await Promise.all([gamesList(), gameLuts()]);
      setList(games);
      setLuts(files);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => void refresh(), [refresh]);
  const act = useCallback(
    async (method: "install" | "use" | "remove", game: GameStatus["game"], file: string, text?: string) => {
      setBusy(true);
      try {
        await gamesCall(method, game, file, text);
        await refresh();
      } catch (e) {
        setError(errorText(e));
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );
  return { list, luts, busy, error, refresh, act };
}

/** The text of the LUT each game uses now, when AnyGear can read it. */
function activeTexts(games: Games): Partial<Record<GameStatus["game"], string>> {
  const out: Partial<Record<GameStatus["game"], string>> = {};
  for (const l of games.luts) if (l.active && l.text) out[l.game] = l.text;
  return out;
}

/**
 * Measures the wheel's force feedback and makes a correction file (LUT) that Assetto Corsa and
 * BeamNG.drive load; in the desktop app, puts it in the games too. The wheel turns by itself
 * during the test; leaving the tab stops it.
 */
export function FfbLutCard({ device, name }: { device: Device; name: string }) {
  const [phase, setPhase] = useState<Phase>({ step: "idle" });
  const [mode, setMode] = useState<Mode>("quick");
  const [saved, updateSaved] = useSaved();
  const [selected, setSelected] = useState<string | null>(null);
  const games = useGames();
  /** The wheel didn't reconnect after the last test, so the person has to restart it. */
  const [restart, setRestart] = useState(false);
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
    setRestart(false);
    // The wheel goes away for a moment at the end; its page, with the result, stays.
    const release = holdDevice(device);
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
      setPhase((p) => (p.step === "failed" ? p : { step: "ending" }));
      try {
        setRestart(!(await ffbEnd(device)));
      } catch (e) {
        setPhase({ step: "failed", message: `${errorText(e)} Unplug the wheel and plug it back in to reset it.` });
        stop.current = true;
      }
      release();
      running.current = false;
    }
    if (stop.current) {
      setPhase((p) => (p.step === "failed" ? p : { step: "idle" }));
      return;
    }
    try {
      const lut = await makeLut(device, steps);
      const id = new Date().toISOString();
      updateSaved((list) =>
        addSaved(list, { id, wheel: name, made: id, mode, dead_zone: lut.dead_zone, clipped: lut.clipped, noisy: lut.noisy, text: lut.text }),
      );
      setSelected(`saved:${id}`);
      setPhase({ step: "done", lut });
    } catch (e) {
      setPhase({ step: "failed", message: errorText(e) });
    }
  };

  const fileName = lutFileName(name);

  return (
    <>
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

      {phase.step === "ending" && (
        <p className="ffb-status" aria-live="polite">
          Finishing: restarting the wheel, so your games start fresh with it. Keep your hands off it for a moment.
        </p>
      )}

      {restart && phase.step !== "running" && phase.step !== "ending" && (
        <p className="card-hint ffb-warn" role="status">
          Turn the wheel off and on (or unplug it) before you play. Otherwise a game’s force feedback can feel wrong after
          the test.
        </p>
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
          <p className="card-note">Kept under Your LUTs, so you can come back to it, compare it and switch.</p>
          {canInstall ? <GamesPanel games={games} lut={phase.lut} fileName={fileName} /> : <ManualSave lut={phase.lut} fileName={fileName} />}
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
                If the wheel still feels wrong in the game after a test, close the game, turn the wheel off and on (or
                unplug it), then start the game again.
              </li>
              <li>
                BeamNG.drive shows the curve under your wheel’s force feedback settings once response correction is on (some
                versions show the graph blank even though the curve is used).
              </li>
            </ul>
          </details>
        </>
      )}
    </Card>
    <LutsCard
      saved={saved}
      updateSaved={updateSaved}
      games={games}
      selected={selected}
      setSelected={setSelected}
      wheel={name}
      fileName={fileName}
    />
    </>
  );
}

/** Desktop app: finds the games, puts the new LUT in each, says whether it will take effect. */
function GamesPanel({ games, lut, fileName }: { games: Games; lut: FfbLut; fileName: string }) {
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const texts = activeTexts(games);
  return (
    <div className="ffb-games">
      <div className="ffb-games-head">
        <h4>Use it in your games</h4>
        <button type="button" className="btn btn-ghost btn-small" disabled={games.busy} onClick={() => void games.refresh()}>
          Check again
        </button>
      </div>
      {games.list === null && !games.error && <p className="card-note">Looking for your games…</p>}
      {games.list?.map((g) => {
        const thisOne = !!texts[g.game] && sameLut(texts[g.game]!, lut.text);
        return (
          <div key={g.game} className="ffb-game" data-found={g.found || undefined}>
            <div className="ffb-game-main">
              <p className="ffb-game-name">
                <span className="status-dot" data-state={thisOne ? "ok" : g.found ? "idle" : "off"} aria-hidden="true" />
                {g.name}
              </p>
              <p className="ffb-game-state">{gameState(g, thisOne)}</p>
              {g.notes.map((n) => (
                <p key={n} className="card-note ffb-game-note">
                  {n}
                </p>
              ))}
              {g.folder && <p className="mono ffb-game-folder">{g.folder}</p>}
            </div>
            {g.found && (
              <div className="ffb-game-actions">
                {!thisOne && (
                  <button type="button" className="btn btn-primary btn-small" disabled={games.busy} onClick={() => void games.act("install", g.game, fileName, lut.text)}>
                    {games.busy ? "Working…" : "Use this LUT"}
                  </button>
                )}
                {g.can_remove && (
                  <button type="button" className="btn btn-ghost btn-small" disabled={games.busy} onClick={() => void games.act("remove", g.game, fileName)}>
                    Remove
                  </button>
                )}
              </div>
            )}
          </div>
        );
      })}
      {(error ?? games.error) && (
        <p className="card-hint" role="alert">
          {error ?? games.error}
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

function gameState(g: GameStatus, thisOne: boolean): string {
  if (!g.found) return "Not found on this computer.";
  if (!g.active) return "Not using a LUT.";
  if (thisOne) return `Uses this LUT (${g.active}).`;
  return g.ours ? `Uses an older AnyGear LUT (${g.active}).` : `Uses another LUT (${g.active}).`;
}

const GAME_NAMES: Record<GameStatus["game"], string> = { assetto_corsa: "Assetto Corsa", beamng: "BeamNG.drive" };

interface Row {
  key: string;
  title: string;
  detail: string;
  points: [number, number][] | null;
  /** Games that use this curve now. */
  inUse: GameStatus["game"][];
  warn?: string;
  saved?: SavedLut;
  file?: GameLut;
}

function when(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
}

/**
 * Every LUT there is to see: the ones AnyGear made (kept between visits), and in the desktop
 * app the ones already in Assetto Corsa's and BeamNG's folders, from any tool. Pick one to see
 * its curve over the others and put it in a game.
 */
function LutsCard({
  saved,
  updateSaved,
  games,
  selected,
  setSelected,
  wheel,
  fileName,
}: {
  saved: SavedLut[];
  updateSaved: (change: (list: SavedLut[]) => SavedLut[]) => void;
  games: Games;
  selected: string | null;
  setSelected: (key: string | null) => void;
  wheel: string;
  fileName: string;
}) {
  const [error, setError] = useState<string | null>(null);
  const texts = activeTexts(games);

  const rows = useMemo(() => {
    const using = (text: string) => (Object.keys(texts) as GameStatus["game"][]).filter((g) => sameLut(texts[g]!, text));
    const out: Row[] = saved.map((l) => ({
      key: `saved:${l.id}`,
      title: l.name || `${MODES[l.mode].label} test, ${when(l.made)}`,
      detail: [l.wheel && l.wheel !== wheel ? l.wheel : null, l.name ? `${MODES[l.mode].label} test, ${when(l.made)}` : null, `Made by AnyGear. Dead zone ${Math.round(l.dead_zone * 100)}%`].filter(Boolean).join(" · "),
      points: parseLut(l.text),
      inUse: using(l.text),
      warn: l.noisy ? "Disturbed while measuring" : l.clipped ? "Hit the end of the wheel's turn" : undefined,
      saved: l,
    }));
    for (const f of games.luts) {
      // A file AnyGear put in a game that is also kept above shows once, as the kept one.
      if (f.ours && !f.backup && f.text && saved.some((l) => sameLut(l.text, f.text!))) continue;
      const from = f.backup ? "The original AnyGear replaced; Remove puts it back" : f.ours ? "Made by AnyGear" : "From another tool";
      out.push({
        key: `game:${f.game}:${f.file}`,
        title: f.file,
        detail: `${GAME_NAMES[f.game]} · ${from}`,
        points: f.text ? parseLut(f.text) : null,
        inUse: f.active ? [f.game] : [],
        file: f,
      });
    }
    return out;
  }, [saved, games.luts, texts, wheel]);

  const pick = rows.find((r) => r.key === selected) ?? rows[0] ?? null;

  const save = (text: string, name: string) => void saveLut(text, name).catch((e) => setError(errorText(e)));
  const [renaming, setRenaming] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  useEffect(() => {
    setRenaming(null);
    setConfirmDelete(null);
  }, [pick?.key]);

  /** The file to show in its folder: the game file itself, or where a kept LUT is in use. */
  const shown = (r: Row): GameLut | undefined => r.file ?? games.luts.find((f) => f.active && r.inUse.includes(f.game));
  const canRename = (r: Row) => !!r.saved || (r.file?.game === "assetto_corsa" && !r.file.backup);
  const canDelete = (r: Row) => !!r.saved || (!!r.file && !(r.file.game === "assetto_corsa" && r.file.active));

  const fileAction = async (run: () => Promise<void>) => {
    try {
      await run();
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const rename = (r: Row) => {
    const name = newName.trim();
    setRenaming(null);
    if (!name) return;
    if (r.saved) {
      updateSaved((list) => list.map((l) => (l.id === r.saved!.id ? { ...l, name } : l)));
      return;
    }
    const f = r.file!;
    void fileAction(async () => {
      await gamesFile("rename", f.game, f.file, name);
      await games.refresh();
      setSelected(`game:${f.game}:${/\.lut$/i.test(name) ? name : `${name}.lut`}`);
    });
  };

  const remove = (r: Row) => {
    setConfirmDelete(null);
    if (r.saved) {
      updateSaved((list) => list.filter((l) => l.id !== r.saved!.id));
      setSelected(null);
      return;
    }
    const f = r.file!;
    void fileAction(async () => {
      await gamesFile("delete", f.game, f.file);
      await games.refresh();
      setSelected(null);
    });
  };

  return (
    <Card title="Your LUTs" wide>
      {rows.length === 0 ? (
        <p className="card-note">
          {canInstall
            ? "No LUTs yet: none in Assetto Corsa or BeamNG.drive, and none made here. Run the test above and yours appears here."
            : "No LUTs yet. Run the test above: every LUT you make is kept in this browser, so you can come back to it and compare."}
        </p>
      ) : (
        <div className="ffb-luts">
          <div className="ffb-luts-chart">
            <svg className="ffb-chart" viewBox={`0 0 ${SIZE} ${SIZE}`} role="img" aria-label={pick ? `${pick.title}, over the other LUTs` : "LUT curves"}>
              <path className="ffb-grid" d={`M0 ${SIZE / 2}H${SIZE}M${SIZE / 2} 0V${SIZE}`} />
              <path className="ffb-linear" d={`M0 ${SIZE}L${SIZE} 0`} />
              {rows
                .filter((r) => r !== pick && r.points)
                .map((r) => (
                  <path key={r.key} className="ffb-other" d={curvePath(r.points!, SIZE)} />
                ))}
              {pick?.points && <path className="ffb-correction" d={curvePath(pick.points, SIZE)} />}
            </svg>
            <p className="ffb-axes">
              <span>Game asks for →</span>
              <span>↑ Sent to the wheel</span>
            </p>
            {pick?.points && (
              <p className="card-note">
                At 10% the game’s force becomes <span className="mono">{Math.round(lift(pick.points) * 100)}%</span>. The more a
                curve bulges up and left, the more it lifts light forces.
              </p>
            )}
          </div>
          <div className="ffb-luts-list">
            <ul role="listbox" aria-label="LUTs">
              {rows.map((r) => (
                <li key={r.key}>
                  {renaming === r.key ? (
                    <form
                      className="ffb-lut ffb-lut-rename"
                      onSubmit={(e) => {
                        e.preventDefault();
                        rename(r);
                      }}
                    >
                      <label className="ffb-lut-detail" htmlFor="lut-name">
                        New name
                      </label>
                      <input
                        id="lut-name"
                        className="input"
                        value={newName}
                        maxLength={60}
                        autoFocus
                        onChange={(e) => setNewName(e.target.value)}
                        onKeyDown={(e) => e.key === "Escape" && setRenaming(null)}
                      />
                      <span className="ffb-lut-tags">
                        <button type="submit" className="btn btn-primary btn-small">
                          Save name
                        </button>
                        <button type="button" className="btn btn-ghost btn-small" onClick={() => setRenaming(null)}>
                          Cancel
                        </button>
                      </span>
                    </form>
                  ) : (
                  <button type="button" role="option" aria-selected={r === pick} className="ffb-lut" onClick={() => setSelected(r.key)}>
                    <span className="ffb-lut-title">{r.title}</span>
                    <span className="ffb-lut-detail">{r.detail}</span>
                    <span className="ffb-lut-tags">
                      {r.inUse.map((g) => (
                        <span key={g} className="badge-mini ffb-tag-on">
                          In {GAME_NAMES[g]}
                        </span>
                      ))}
                      {r.warn && <span className="badge-mini ffb-tag-warn">{r.warn}</span>}
                      {!r.points && <span className="badge-mini">Can’t read the curve</span>}
                    </span>
                  </button>
                  )}
                </li>
              ))}
            </ul>
            {pick && (
              <div className="ffb-actions ffb-lut-actions">
                {pick.saved &&
                  (canInstall
                    ? games.list
                        ?.filter((g) => g.found && !pick.inUse.includes(g.game))
                        .map((g) => (
                          <button
                            key={g.game}
                            type="button"
                            className="btn btn-primary btn-small"
                            disabled={games.busy}
                            onClick={() => void games.act("install", g.game, fileName, pick.saved!.text)}
                          >
                            Use in {g.name}
                          </button>
                        ))
                    : [
                        <button key="ac" type="button" className="btn btn-primary btn-small" onClick={() => save(pick.saved!.text, fileName)}>
                          Save for Assetto Corsa
                        </button>,
                        <button key="bng" type="button" className="btn btn-secondary btn-small" onClick={() => save(pick.saved!.text, "wheel.lut")}>
                          Save for BeamNG.drive
                        </button>,
                      ])}
                {pick.file?.game === "assetto_corsa" && !pick.file.active && !pick.file.backup && pick.points && (
                  <button type="button" className="btn btn-primary btn-small" disabled={games.busy} onClick={() => void games.act("use", "assetto_corsa", pick.file!.file)}>
                    Use in Assetto Corsa
                  </button>
                )}
                {pick.inUse.map((g) => {
                  const status = games.list?.find((s) => s.game === g);
                  return status?.can_remove ? (
                    <button key={g} type="button" className="btn btn-ghost btn-small" disabled={games.busy} onClick={() => void games.act("remove", g, fileName)}>
                      Remove from {GAME_NAMES[g]}
                    </button>
                  ) : null;
                })}
              </div>
            )}
            {pick && (
              <div className="ffb-actions ffb-lut-files">
                {canInstall && shown(pick) && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-small"
                    onClick={() => void fileAction(() => gamesReveal(shown(pick)!.game, shown(pick)!.file))}
                  >
                    Show in folder
                  </button>
                )}
                {canInstall && pick.saved && (
                  <button type="button" className="btn btn-ghost btn-small" onClick={() => save(pick.saved!.text, fileName)}>
                    Save a copy
                  </button>
                )}
                {canRename(pick) && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-small"
                    onClick={() => {
                      setNewName(pick.saved ? (pick.saved.name ?? pick.title) : pick.file!.file.replace(/\.lut$/i, ""));
                      setRenaming(pick.key);
                    }}
                  >
                    Rename
                  </button>
                )}
                {canDelete(pick) &&
                  (confirmDelete === pick.key ? (
                    <>
                      <button type="button" className="btn btn-danger btn-small" onClick={() => remove(pick)}>
                        {pick.file ? `Delete ${pick.file.file} for good` : "Delete for good"}
                      </button>
                      <button type="button" className="btn btn-ghost btn-small" onClick={() => setConfirmDelete(null)}>
                        Keep it
                      </button>
                    </>
                  ) : (
                    <button type="button" className="btn btn-ghost btn-small" onClick={() => setConfirmDelete(pick.key)}>
                      Delete
                    </button>
                  ))}
              </div>
            )}
            {pick?.file?.game === "assetto_corsa" && pick.file.active && (
              <p className="card-note">To delete this file, switch Assetto Corsa to another LUT or remove it first.</p>
            )}
            {pick?.file?.game === "beamng" && (
              <p className="card-note">BeamNG.drive only reads a file called wheel.lut, so its files keep their names.</p>
            )}
            {pick?.file && !pick.file.ours && !pick.file.backup && (
              <p className="card-note">
                {pick.file.game === "beamng"
                  ? "BeamNG.drive’s own curve file. Using one of yours moves it aside, and Remove puts it back."
                  : "Assetto Corsa only changes which file it reads; this file stays as it is."}
              </p>
            )}
          </div>
        </div>
      )}
      {(error ?? games.error) && (
        <p className="card-hint" role="alert">
          {error ?? games.error}
        </p>
      )}
      {canInstall && rows.length > 0 && (
        <p className="card-note">A game picks up a change the next time it starts (BeamNG.drive also on Ctrl+L).</p>
      )}
    </Card>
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
