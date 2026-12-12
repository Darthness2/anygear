import { useEffect, useRef, useState } from "react";
import { errorText, ffbBegin, ffbEnd, ffbStep, makeLut, saveLut } from "./backend.ts";
import { Card } from "./cards.tsx";
import { type FfbLut, type FfbStep, curvePath, levels, lutFileName } from "./ffbRun.ts";
import type { Device } from "./types.ts";

type Phase =
  | { step: "idle" }
  | { step: "running"; done: number; total: number }
  | { step: "done"; lut: FfbLut }
  | { step: "failed"; message: string };

const SIZE = 200;

/**
 * Measures the wheel's force feedback and makes a correction file (LUT) that Assetto Corsa and
 * BeamNG.drive load. The wheel turns by itself during the test; leaving the tab stops it.
 */
export function FfbLutCard({ device, name }: { device: Device; name: string }) {
  const [phase, setPhase] = useState<Phase>({ step: "idle" });
  const [saved, setSaved] = useState<string | null>(null);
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
    setSaved(null);
    const plan = levels();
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
  const save = async (lut: FfbLut) => {
    try {
      if (await saveLut(lut.text, fileName)) setSaved(fileName);
    } catch (e) {
      setPhase({ step: "failed", message: errorText(e) });
    }
  };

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
            <li>Close any game or app that uses the wheel.</li>
            <li>Make room around it: the wheel turns by itself, in both directions, for about 45 seconds.</li>
            <li>Keep your hands off the wheel until the test ends.</li>
          </ul>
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
          <div className="ffb-actions">
            <button type="button" className="btn btn-primary" onClick={() => void save(phase.lut)}>
              Save {fileName}
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => void run()}>
              Measure again
            </button>
          </div>
          {saved && (
            <p className="card-hint" role="status">
              Saved. Now tell your game to use it:
            </p>
          )}
          <details className="ffb-howto" open={!!saved}>
            <summary>Assetto Corsa</summary>
            <ol>
              <li>
                Put <span className="mono">{fileName}</span> in <span className="mono">Documents\Assetto Corsa\cfg</span>.
              </li>
              <li>
                In that folder, open <span className="mono">ff_post_process.ini</span> and set{" "}
                <span className="mono">TYPE=LUT</span> and <span className="mono">ENABLED=1</span> under{" "}
                <span className="mono">[HEADER]</span>, and <span className="mono">CURVE={fileName}</span> under{" "}
                <span className="mono">[LUT]</span>.
              </li>
              <li>If you use Content Manager, it may write that file over: pick the LUT in its force feedback settings instead.</li>
            </ol>
          </details>
          <details className="ffb-howto" open={!!saved}>
            <summary>BeamNG.drive</summary>
            <ol>
              <li>
                Put <span className="mono">{fileName}</span> in your BeamNG user folder, under{" "}
                <span className="mono">settings\inputmaps</span> (the launcher opens the user folder).
              </li>
              <li>In Options, Controls, open your wheel’s force feedback settings and turn on response correction curves.</li>
              <li>
                Load the file there (<kbd>Ctrl</kbd> <kbd>L</kbd>), then Apply.
              </li>
            </ol>
          </details>
        </>
      )}
    </Card>
  );
}
