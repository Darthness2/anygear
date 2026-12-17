import { useEffect, useState } from "react";
import { Card, type Apply, useDraft } from "./cards.tsx";
import type { CapabilityState } from "./types.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

const AUTO_OFF: [number, string][] = [
  [0, "Never"],
  [5, "5 min"],
  [15, "15 min"],
  [30, "30 min"],
  [60, "1 hour"],
];

/** "125 Hz", "2 kHz". */
export function hzLabel(hz: number): string {
  return hz >= 1000 ? `${Number((hz / 1000).toFixed(1))} kHz` : `${hz} Hz`;
}

/** How loud the headset plays your own voice back to you. */
export function SidetoneCard({ cap, busy, apply }: { cap: Cap<"sidetone">; busy: boolean; apply: Apply }) {
  const { draft, setDraft, dragging } = useDraft(cap.percent);
  const commit = () => {
    dragging.current = false;
    if (draft !== cap.percent)
      apply({ kind: "sidetone", value: draft }, draft === 0 ? "Sidetone off" : `Sidetone set to ${draft}%`, { kind: "sidetone", value: cap.percent });
  };
  return (
    <Card title="Hear yourself">
      <div className="readout">
        <span className="mono readout-value">{draft === 0 ? "Off" : draft}</span>
        {draft !== 0 && <span className="readout-unit">%</span>}
      </div>
      <p className="card-note">Plays your microphone back in the headset, so you don’t shout on calls. Called sidetone in G HUB.</p>
      <div className="slider-wrap">
        <input
          className="slider"
          type="range"
          min={0}
          max={100}
          value={draft}
          disabled={busy}
          aria-label="Sidetone"
          aria-valuetext={draft === 0 ? "Off" : `${draft}%`}
          style={{ "--fill": `${draft}%` } as React.CSSProperties}
          onChange={(e) => {
            dragging.current = true;
            setDraft(Number(e.target.value));
          }}
          onPointerUp={commit}
          onKeyUp={commit}
        />
      </div>
    </Card>
  );
}

/** The headset's own equaliser: one slider per band, saved in the headset. */
export function EqualizerCard({ cap, busy, apply }: { cap: Cap<"equalizer">; busy: boolean; apply: Apply }) {
  const current = cap.bands.map((b) => b.db);
  const [draft, setDraft] = useState(current);
  const key = current.join(",");
  useEffect(() => setDraft(key.split(",").map(Number)), [key]);
  const send = (gains: number[], done: string) => {
    setDraft(gains);
    if (gains.join(",") !== key) apply({ kind: "equalizer", value: gains }, done, { kind: "equalizer", value: current });
  };
  const flat = current.every((g) => g === 0);
  return (
    <Card
      title="Equaliser"
      wide
      aside={
        <button type="button" className="link-button" disabled={busy || flat} onClick={() => send(current.map(() => 0), "Equaliser set flat")}>
          Flat
        </button>
      }
    >
      <p className="card-note">Saved in the headset, so it sounds the same on every computer and console.</p>
      <div className="eq" role="group" aria-label="Equaliser bands">
        {cap.bands.map((band, i) => (
          <label key={band.hz} className="eq-band">
            <span className="mono eq-db">{draft[i] > 0 ? `+${draft[i]}` : draft[i]}</span>
            <input
              className="slider eq-slider"
              type="range"
              min={cap.min}
              max={cap.max}
              value={draft[i]}
              disabled={busy}
              aria-label={hzLabel(band.hz)}
              aria-valuetext={`${draft[i]} dB`}
              onChange={(e) => setDraft(draft.map((g, j) => (j === i ? Number(e.target.value) : g)))}
              onPointerUp={() => send(draft, `${hzLabel(band.hz)} set to ${draft[i]} dB`)}
              onKeyUp={() => send(draft, `${hzLabel(band.hz)} set to ${draft[i]} dB`)}
            />
            <span className="mono eq-hz">{hzLabel(band.hz)}</span>
          </label>
        ))}
      </div>
    </Card>
  );
}

/** Minutes without sound before the headset turns itself off. */
export function AutoOffCard({ cap, busy, apply }: { cap: Cap<"auto_off">; busy: boolean; apply: Apply }) {
  const choices = AUTO_OFF.some(([m]) => m === cap.minutes) ? AUTO_OFF : [...AUTO_OFF, [cap.minutes, `${cap.minutes} min`] as [number, string]].sort((a, b) => a[0] - b[0]);
  const set = (m: number) =>
    m !== cap.minutes &&
    apply({ kind: "auto_off", value: m }, m === 0 ? "The headset now stays on" : `The headset turns off after ${m} minutes`, { kind: "auto_off", value: cap.minutes });
  return (
    <Card title="Turn off when idle">
      <p className="card-note">Saves battery when you walk away.</p>
      <div className="segmented" role="radiogroup" aria-label="Turn off after">
        {choices.map(([m, name]) => (
          <button key={m} type="button" role="radio" aria-checked={m === cap.minutes} disabled={busy} onClick={() => set(m)}>
            {name}
          </button>
        ))}
      </div>
    </Card>
  );
}
