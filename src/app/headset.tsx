import { useEffect, useState } from "react";
import { Card, type Apply, unreported, useDraft } from "./cards.tsx";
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
  // A headset with a few levels gets a slider with just those, shown as percentages.
  const levels = cap.levels || 100;
  const { draft: level, setDraft, dragging } = useDraft(Math.round(((cap.percent ?? 0) * levels) / 100));
  const draft = Math.round((level * 100) / levels);
  const commit = () => {
    dragging.current = false;
    if (draft !== cap.percent)
      apply(
        { kind: "sidetone", value: draft },
        draft === 0 ? "Sidetone off" : `Sidetone set to ${draft}%`,
        cap.percent === null ? undefined : { kind: "sidetone", value: cap.percent },
      );
  };
  const unset = cap.percent === null && !dragging.current;
  return (
    <Card title="Hear yourself">
      <div className="readout">
        {unset ? <span className="readout-unset">Not set</span> : <span className="mono readout-value">{draft === 0 ? "Off" : draft}</span>}
        {!unset && draft !== 0 && <span className="readout-unit">%</span>}
      </div>
      <p className="card-note">Plays your microphone back in the headset, so you don’t shout on calls. Also called sidetone.</p>
      <div className="slider-wrap">
        <input
          className="slider"
          type="range"
          min={0}
          max={levels}
          value={level}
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
      {cap.percent === null && <p className="card-hint">{unreported("headset")}</p>}
    </Card>
  );
}

/** The headset's own equaliser: one slider per band, saved in the headset. */
export function EqualizerCard({ cap, busy, apply }: { cap: Cap<"equalizer">; busy: boolean; apply: Apply }) {
  // Unknown gains start flat; there is nothing to undo to.
  const known = cap.bands.every((b) => b.db !== null);
  const current = cap.bands.map((b) => b.db ?? 0);
  const [draft, setDraft] = useState(current);
  const key = current.join(",");
  useEffect(() => setDraft(key.split(",").map(Number)), [key]);
  const send = (gains: number[], done: string) => {
    setDraft(gains);
    if (!known || gains.join(",") !== key) apply({ kind: "equalizer", value: gains }, done, known ? { kind: "equalizer", value: current } : undefined);
  };
  const flat = known && current.every((g) => g === 0);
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
      {!known && <p className="card-hint">{unreported("headset")} Moving one band sets all of them, the rest to 0.</p>}
    </Card>
  );
}

/** Minutes without sound before the headset turns itself off. */
export function AutoOffCard({ cap, busy, apply }: { cap: Cap<"auto_off">; busy: boolean; apply: Apply }) {
  const name = (m: number) => AUTO_OFF.find(([v]) => v === m)?.[1] ?? `${m} min`;
  const values = cap.choices?.length ? cap.choices : AUTO_OFF.map(([m]) => m);
  const choices = [...new Set(cap.minutes === null ? values : [...values, cap.minutes])].sort((a, b) => a - b).map((m) => [m, name(m)] as const);
  const set = (m: number) =>
    m !== cap.minutes &&
    apply({ kind: "auto_off", value: m }, m === 0 ? "The headset now stays on" : `The headset turns off after ${m} minutes`, cap.minutes === null ? undefined : { kind: "auto_off", value: cap.minutes });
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
      {cap.minutes === null && <p className="card-hint">{unreported("headset")}</p>}
    </Card>
  );
}
