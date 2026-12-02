import { useEffect, useState } from "react";
import { deviceInputs } from "./backend.ts";
import { Card } from "./cards.tsx";
import type { Device, LiveInputs } from "./types.ts";

/** How often the live view asks the wheel for its state. */
const EVERY_MS = 60;

/** The wheel's live state while `on`; null until the first reading, or when it can't be read. */
export function useLiveInputs(device: Device, on: boolean): LiveInputs | null {
  const [live, setLive] = useState<LiveInputs | null>(null);
  useEffect(() => {
    if (!on) return;
    let stopped = false;
    let busy = false;
    const tick = async () => {
      if (busy || document.hidden) return;
      busy = true;
      try {
        const next = await deviceInputs(device);
        if (!stopped) setLive(next);
      } catch {
        // The live view is a nicety; the next tick tries again.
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
  return live;
}

const HAT = ["Up", "Up right", "Right", "Down right", "Down", "Down left", "Left", "Up left"];

/** The wheel drawn turning with yours, with the angle and the buttons held. */
export function WheelLiveCard({ live, range }: { live: LiveInputs | null; range: number }) {
  const steering = live?.steering ?? 0;
  const degrees = Math.round((steering * range) / 2);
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
            <span className="mono readout-value">{live ? `${degrees > 0 ? "+" : ""}${degrees}` : "–"}</span>
            <span className="readout-unit">°</span>
          </div>
          <p className="card-note">
            {live ? "Turn the wheel: the picture follows it, within the rotation range you set." : "Waiting for the wheel…"}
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

/** Each pedal as a bar that fills as it's pressed. */
export function PedalsCard({ live, names }: { live: LiveInputs | null; names: string[] }) {
  return (
    <Card title="Pedals" wide>
      <p className="card-note">Press each pedal. The bars follow it live, so you can check it reaches the top and returns fully.</p>
      <div className="pedals">
        {names.map((name) => {
          const value = live?.pedals.find((p) => p.name === name)?.value ?? 0;
          const pct = Math.round(value * 100);
          return (
            <div key={name} className="pedal">
              <div className="pedal-track" role="meter" aria-label={name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
                <span className="pedal-fill" style={{ transform: `scaleY(${value})` }} />
              </div>
              <span className="mono pedal-value">{live ? `${pct}%` : "–"}</span>
              <span className="pedal-name">{name}</span>
            </div>
          );
        })}
      </div>
    </Card>
  );
}
