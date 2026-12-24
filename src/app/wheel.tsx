import { useCallback, useEffect, useRef, useState } from "react";
import { deviceInputs, deviceLights, errorText } from "./backend.ts";
import { Card } from "./cards.tsx";
import type { Device, LiveInputs } from "./types.ts";
import { type Arm, type Reach, fullTravel, hatArms, lightsForGas, widen } from "./wheelTest.ts";

/** How often the live view asks the wheel for its state. */
const EVERY_MS = 60;

/** The wheel's live state while `on`, null until the first reading; and why it can't be read, if it can't. */
export function useLiveInputs(device: Device, on: boolean): { live: LiveInputs | null; problem: string | null } {
  const [live, setLive] = useState<LiveInputs | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (!on) return;
    let stopped = false;
    let busy = false;
    const tick = async () => {
      if (busy || document.hidden) return;
      busy = true;
      try {
        const next = await deviceInputs(device);
        if (!stopped) {
          setLive(next);
          setProblem(null);
        }
      } catch (e) {
        // The next tick tries again; meanwhile a frozen picture would look like a broken wheel.
        if (!stopped) {
          setLive(null);
          setProblem(errorText(e));
        }
      } finally {
        busy = false;
      }
    };
    void tick();
    const timer = window.setInterval(() => void tick(), EVERY_MS);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [device, on]);
  return { live, problem };
}

const HAT = ["Up", "Up right", "Right", "Down right", "Down", "Down left", "Left", "Up left"];

/**
 * The wheel drawn turning with yours, with the angle and the buttons held. Without a known rotation
 * range it says how far the wheel is from the middle in percent, as the angle would be a guess.
 */
export function WheelLiveCard({ live, problem, range }: { live: LiveInputs | null; problem: string | null; range: number | null }) {
  const steering = live?.steering ?? 0;
  const degrees = Math.round((steering * (range ?? 900)) / 2);
  const shown = range === null ? Math.round(steering * 100) : degrees;
  return (
    <Card title="Live" wide>
      <div className="live-wheel">
        <svg className="live-wheel-art" viewBox="0 0 200 200" aria-hidden="true" style={{ transform: `rotate(${degrees}deg)` }}>
          <circle className="art-rim" cx="100" cy="100" r="78" />
          <path className="art-spoke" d="M26 108c24-6 44-6 54 4M174 108c-24-6-44-6-54 4M100 126v52" />
          <circle className="art-hub" cx="100" cy="106" r="24" />
          <rect className="live-mark" x="95" y="16" width="10" height="18" rx="2" />
        </svg>
        <div className="live-wheel-side">
          <div className="readout" aria-live="off">
            <span className="mono readout-value">{live ? `${shown > 0 ? "+" : ""}${shown}` : "–"}</span>
            <span className="readout-unit">{range === null ? "%" : "°"}</span>
          </div>
          <p className="card-note">
            {live ? "Turn the wheel: the picture follows it, within the rotation range you set." : (problem ?? "Waiting for the wheel…")}
          </p>
          {live && (
            <div className="live-buttons" aria-label="Buttons held">
              {live.buttons.length === 0 && live.hat === null ? (
                <span className="card-hint">No buttons held.</span>
              ) : (
                <>
                  {live.hat !== null && <kbd>{HAT[live.hat]}</kbd>}
                  {live.buttons.map((b) => (
                    <kbd key={b}>{b}</kbd>
                  ))}
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </Card>
  );
}

const pct = (v: number) => Math.round(v * 100);

/** Each pedal as a bar that fills as it's pressed, with how far it has gone since the tab opened. */
export function PedalsCard({ live, problem, names }: { live: LiveInputs | null; problem: string | null; names: string[] }) {
  const [reach, setReach] = useState<Record<string, Reach>>({});
  useEffect(() => {
    if (live) setReach((r) => widen(r, live.pedals));
  }, [live]);
  const touched = Object.values(reach).some((r) => r.high - r.low > 0.02);
  return (
    <Card
      title="Pedals"
      wide
      aside={
        touched && (
          <button type="button" className="btn btn-ghost btn-small" onClick={() => setReach({})}>
            Start over
          </button>
        )
      }
    >
      <p className="card-note">
        Press each pedal all the way down and let it go. The bar follows the pedal; the line marks the furthest it has
        gone. A pedal that stops short of 100% or doesn’t come back to 0% will feel the same way in games.
      </p>
      {problem && <p className="card-hint">{problem}</p>}
      <div className="pedals">
        {names.map((name) => {
          const value = live?.pedals.find((p) => p.name === name)?.value ?? 0;
          const r = reach[name];
          const moved = !!r && r.high - r.low > 0.02;
          const full = fullTravel(r);
          return (
            <div key={name} className="pedal">
              <div className="pedal-track" role="meter" aria-label={name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct(value)}>
                <span className="pedal-fill" style={{ transform: `scaleY(${value})` }} />
                {moved && <span className="pedal-peak" style={{ bottom: `${r.high * 100}%` }} aria-hidden="true" />}
              </div>
              <span className="mono pedal-value">{live ? `${pct(value)}%` : "–"}</span>
              <span className="pedal-name">{name}</span>
              <span className="mono pedal-reach" data-full={full || undefined}>
                {moved ? `${pct(r.low)}–${pct(r.high)}%` : "Not pressed yet"}
              </span>
            </div>
          );
        })}
      </div>
    </Card>
  );
}

const ARMS: { arm: Arm; d: string }[] = [
  { arm: "up", d: "M40 6h20v28l-10 10-10-10z" },
  { arm: "right", d: "M94 40v20H66l-10-10 10-10z" },
  { arm: "down", d: "M60 94H40V66l10-10 10 10z" },
  { arm: "left", d: "M6 60V40h28l10 10-10 10z" },
];

/** Every button on the wheel, lit while held and marked once it has worked, beside the D-pad. */
export function WheelButtonsCard({ live, problem }: { live: LiveInputs | null; problem: string | null }) {
  const count = live?.button_count ?? 0;
  const [seen, setSeen] = useState<ReadonlySet<number>>(new Set());
  const [armsSeen, setArmsSeen] = useState<ReadonlySet<Arm>>(new Set());
  const held = new Set(live?.buttons ?? []);
  const arms = hatArms(live?.hat ?? null);
  useEffect(() => {
    if (!live) return;
    setSeen((s) => (live.buttons.every((b) => s.has(b)) ? s : new Set([...s, ...live.buttons])));
    const pressed = hatArms(live.hat);
    setArmsSeen((s) => (pressed.every((a) => s.has(a)) ? s : new Set([...s, ...pressed])));
  }, [live]);
  const worked = seen.size + armsSeen.size;
  return (
    <Card
      title="Buttons"
      wide
      aside={
        worked > 0 && (
          <button
            type="button"
            className="btn btn-ghost btn-small"
            onClick={() => {
              setSeen(new Set());
              setArmsSeen(new Set());
            }}
          >
            Start over
          </button>
        )
      }
    >
      <p className="card-note">
        Press each button on the wheel. It lights while you hold it and keeps a mark once it has worked. Games list the
        buttons by these numbers.
      </p>
      {!live ? (
        <p className="card-hint">{problem ?? "Waiting for the wheel…"}</p>
      ) : (
        <div className="wheel-test">
          <svg className="dpad" viewBox="0 0 100 100" role="img" aria-label={arms.length ? `D-pad: ${arms.join(" and ")}` : "D-pad"}>
            {ARMS.map(({ arm, d }) => (
              <path key={arm} d={d} className="dpad-arm" data-held={arms.includes(arm) || undefined} data-seen={armsSeen.has(arm) || undefined} />
            ))}
          </svg>
          <div>
            <ul className="wheel-buttons" aria-label="Buttons">
              {Array.from({ length: count }, (_, i) => i + 1).map((n) => (
                <li
                  key={n}
                  className="wheel-button mono"
                  data-held={held.has(n) || undefined}
                  data-seen={seen.has(n) || undefined}
                  aria-label={`Button ${n}${held.has(n) ? ", held" : seen.has(n) ? ", worked" : ""}`}
                >
                  {n}
                </li>
              ))}
            </ul>
            <p className="card-hint" aria-live="polite">
              {seen.size} of {count} buttons and {armsSeen.size} of 4 D-pad directions pressed so far.
            </p>
          </div>
        </div>
      )}
    </Card>
  );
}

/**
 * Keeps the wheel's rev lights at `count`: sends only changes, one at a time, and turns them off
 * when the card goes away.
 */
function useRevLights(device: Device, count: number, onError: (message: string | null) => void) {
  const sent = useRef(0);
  const want = useRef(count);
  const sending = useRef(false);
  const report = useRef(onError);
  report.current = onError;
  const flush = useCallback(async () => {
    if (sending.current) return;
    sending.current = true;
    try {
      while (want.current !== sent.current) {
        const next = want.current;
        try {
          await deviceLights(device, next);
          sent.current = next;
          report.current(null);
        } catch (e) {
          report.current(errorText(e));
          break;
        }
      }
    } finally {
      sending.current = false;
    }
  }, [device]);
  useEffect(() => {
    want.current = count;
    void flush();
  }, [count, flush]);
  useEffect(
    () => () => {
      // Leaving the tab: the lights go back off (after any change still on its way).
      want.current = 0;
      void flush();
    },
    [flush],
  );
}

/** Lights the wheel's rev lights to check each one works, by hand or following the gas pedal. */
export function RevLightsCard({ device, leds, live }: { device: Device; leds: number; live: LiveInputs | null }) {
  const [picked, setPicked] = useState(0);
  const [follow, setFollow] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const gas = live?.pedals.find((p) => /gas|throttle/i.test(p.name)) ?? live?.pedals[0];
  const count = follow ? lightsForGas(gas?.value ?? 0, leds) : picked;
  useRevLights(device, count, setError);
  return (
    <Card title="Rev lights" wide>
      <p className="card-note">
        Games light these as the engine revs. Light them here to check each one works; they go off again when you leave
        this tab.
      </p>
      <div className="rev-lights" aria-hidden="true">
        {Array.from({ length: leds }, (_, i) => (
          <span key={i} className="rev-light" data-on={i < count || undefined} />
        ))}
      </div>
      <div className="rev-controls">
        <div className="segmented" role="radiogroup" aria-label="Rev lights lit">
          {Array.from({ length: leds + 1 }, (_, n) => (
            <button key={n} type="button" role="radio" aria-checked={!follow && n === picked} disabled={follow} onClick={() => setPicked(n)}>
              {n === 0 ? "Off" : <span className="mono">{n}</span>}
            </button>
          ))}
        </div>
        <label className="rev-follow">
          <span>Follow the gas pedal</span>
          <button
            type="button"
            role="switch"
            className="switch"
            aria-checked={follow}
            aria-label="Follow the gas pedal"
            disabled={!gas}
            onClick={() => setFollow(!follow)}
          >
            <span />
          </button>
        </label>
      </div>
      {error && (
        <p className="card-hint" role="alert">
          {error}
        </p>
      )}
    </Card>
  );
}
