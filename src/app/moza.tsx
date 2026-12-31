import { useEffect, useId, useState } from "react";
import { wheelAction } from "./backend.ts";
import { Card, type Apply, useDraft } from "./cards.tsx";
import { css, toHex, type Rgb } from "./color.ts";
import { ColorPicker } from "./ColorPicker.tsx";
import type { CapabilityState, Device, PedalRange, RimLights, RimMode, TuningSetting } from "./types.ts";
import {
  CURVE_INPUTS,
  LIMIT_ROWS,
  MAX_COMPENSATION,
  SHIFT_PRESETS,
  TUNING_GROUPS,
  compensated,
  compensationOf,
  present,
  shiftPreset,
  tuningText,
  withColor,
  withEnd,
  type TuningRow,
} from "./wheelTuning.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

/** A setting's name and value over its slider. The value is also a field, for exact numbers. */
function SliderRow({
  title,
  note,
  value,
  min,
  max,
  step = 1,
  unit,
  say,
  label = title,
  busy,
  onCommit,
}: {
  title: string;
  note?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  /** The value in words, for a screen reader. */
  say?: (v: number) => string;
  /** What a screen reader calls it, when the title alone isn't enough. */
  label?: string;
  busy: boolean;
  onCommit: (v: number) => void;
}) {
  const { draft, setDraft, dragging } = useDraft(value);
  const [typed, setTyped] = useState<string | null>(null);
  const noteId = useId();
  const commit = (to: number) => {
    dragging.current = false;
    const v = Math.min(max, Math.max(min, min + Math.round((to - min) / step) * step));
    setDraft(v);
    if (v !== value) onCommit(v);
  };
  const commitTyped = () => {
    if (typed !== null && /^\d+$/.test(typed.trim())) commit(Number(typed));
    setTyped(null);
  };
  return (
    <div className="tuning-row">
      <div className="tuning-head">
        <span className="setting-title">{title}</span>
        <span className="tuning-value">
          <input
            className="input mono"
            inputMode="numeric"
            aria-label={`${label}, exact value`}
            value={typed ?? String(draft)}
            disabled={busy}
            onFocus={(e) => e.target.select()}
            onChange={(e) => setTyped(e.target.value)}
            onBlur={commitTyped}
            onKeyDown={(e) => {
              if (e.key === "Enter") commitTyped();
              if (e.key === "Escape") setTyped(null);
            }}
          />
          <span className="tuning-unit">{unit}</span>
        </span>
      </div>
      <input
        className="slider"
        type="range"
        min={min}
        max={max}
        step={step}
        value={draft}
        disabled={busy}
        aria-label={label}
        aria-valuetext={say?.(draft) ?? `${draft}${unit ? ` ${unit}` : ""}`}
        aria-describedby={note ? noteId : undefined}
        style={{ "--fill": `${((draft - min) / (max - min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => {
          dragging.current = true;
          setDraft(Number(e.target.value));
        }}
        onPointerUp={() => commit(draft)}
        onKeyUp={() => commit(draft)}
      />
      {note && (
        <p className="setting-note" id={noteId}>
          {note}
        </p>
      )}
    </div>
  );
}

function Tuning({ row, setting, busy, apply }: { row: TuningRow; setting: TuningSetting; busy: boolean; apply: Apply }) {
  const { id, value, min, max, step } = setting;
  const set = (to: number) =>
    to !== value &&
    apply({ kind: "wheel_tuning", value: { id, value: to } }, `${row.title}: ${tuningText(row, to)}`, { kind: "wheel_tuning", value: { id, value } });
  if (row.control === "slider")
    return (
      <SliderRow title={row.title} note={row.note} value={value} min={min} max={max} step={step} unit={row.unit} say={(v) => tuningText(row, v)} busy={busy} onCommit={set} />
    );
  return (
    <div className="setting-row">
      <div>
        <div className="setting-title">{row.title}</div>
        <div className="setting-note">{row.note}</div>
      </div>
      {row.control === "switch" ? (
        <button type="button" role="switch" className="switch" aria-checked={value === 1} aria-label={row.title} disabled={busy} onClick={() => set(value ? 0 : 1)}>
          <span />
        </button>
      ) : (
        <div className="segmented segmented-inline" role="radiogroup" aria-label={row.title}>
          {row.choices.map((name, i) => (
            <button key={name} type="button" role="radio" aria-checked={i === value} disabled={busy} onClick={() => set(i)}>
              {name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** The base's response, its own effects and how much of a game's effects get through. */
export function WheelTuningCards({ cap, busy, apply }: { cap: Cap<"wheel_tuning">; busy: boolean; apply: Apply }) {
  return TUNING_GROUPS.map((g) => {
    const rows = present(g.rows, cap.settings);
    if (rows.length === 0) return null;
    return (
      <Card key={g.title} title={g.title} wide>
        <p className="card-note">{g.note}</p>
        <div className="tuning">
          {rows.map(({ row, setting }) => (
            <Tuning key={row.id} row={row} setting={setting} busy={busy} apply={apply} />
          ))}
        </div>
      </Card>
    );
  });
}

/** The end stop, the centre and restarting the base. */
export function WheelBaseCard({
  device,
  cap,
  busy,
  apply,
  onAction,
}: {
  device: Device;
  cap: Cap<"wheel_tuning">;
  busy: boolean;
  apply: Apply;
  onAction: (work: () => Promise<void>, done: string) => void;
}) {
  return (
    <Card title="Centre and limits" wide>
      <div className="tuning">
        <div className="setting-row">
          <div>
            <div className="setting-title">Centre</div>
            <div className="setting-note">Hold the wheel straight, then make that its middle.</div>
          </div>
          <button
            type="button"
            className="btn btn-secondary btn-small"
            disabled={busy}
            onClick={() => onAction(() => wheelAction(device, "center"), "The wheel is centred where it is now")}
          >
            Centre here
          </button>
        </div>
        {present(LIMIT_ROWS, cap.settings).map(({ row, setting }) => (
          <Tuning key={row.id} row={row} setting={setting} busy={busy} apply={apply} />
        ))}
        <div className="setting-row">
          <div>
            <div className="setting-title">Restart the base</div>
            <div className="setting-note">Turns it off and on again. It disappears for a few seconds and keeps its settings. Not while you’re driving.</div>
          </div>
          <button
            type="button"
            className="btn btn-secondary btn-small"
            disabled={busy}
            onClick={() => onAction(() => wheelAction(device, "restart"), "The base is restarting. It’s back in a few seconds")}
          >
            Restart
          </button>
        </div>
      </div>
    </Card>
  );
}

/** How a game's forces come out, as five points, with centre dead zone compensation as a shortcut to them. */
export function ForceCurveCard({ cap, busy, apply }: { cap: Cap<"ffb_curve">; busy: boolean; apply: Apply }) {
  const key = cap.points.join();
  const [draft, setDraft] = useState(cap.points);
  useEffect(() => setDraft(key.split(",").map(Number)), [key]);
  const send = (points: number[], done: string) => {
    setDraft(points);
    if (points.join() !== key) apply({ kind: "ffb_curve", value: points }, done, { kind: "ffb_curve", value: cap.points });
  };
  const n = compensationOf(cap.points);
  return (
    <Card title="Force curve" wide>
      <p className="card-note">
        How strongly the base pushes when a game asks for a fifth of its force, two fifths and so on. Raising the small
        forces makes them easier to feel around the middle.
      </p>
      <div className="tuning">
        <SliderRow
          title={n === null ? "Centre dead zone compensation (custom curve)" : "Centre dead zone compensation"}
          note={n === null ? "The curve below has a shape of its own. Moving this replaces it." : "Raises the small forces. At 0 the curve is a straight line."}
          value={n ?? 0}
          min={0}
          max={MAX_COMPENSATION}
          say={(v) => (n === null && v === 0 ? "Custom" : String(v))}
          busy={busy}
          onCommit={(to) => send(compensated(to, cap.points), `Centre dead zone compensation: ${to}`)}
        />
      </div>
      <div className="eq" role="group" aria-label="Force curve">
        {CURVE_INPUTS.map((x, i) => {
          const commit = () => send(draft, `Force curve at ${x}% set to ${draft[i]}%`);
          return (
            <label key={x} className="eq-band">
              <span className="mono eq-db">{draft[i]}%</span>
              <input
                className="slider eq-slider"
                type="range"
                min={0}
                max={100}
                value={draft[i]}
                disabled={busy}
                aria-label={`When a game asks for ${x}%`}
                aria-valuetext={`${draft[i]}%`}
                onChange={(e) => setDraft(draft.map((p, j) => (j === i ? Number(e.target.value) : p)))}
                onPointerUp={commit}
                onKeyUp={commit}
              />
              <span className="mono eq-hz">{x}%</span>
            </label>
          );
        })}
      </div>
    </Card>
  );
}

/** Where each pedal's travel starts and ends counting. */
export function PedalRangesCard({ cap, busy, apply }: { cap: Cap<"pedal_ranges">; busy: boolean; apply: Apply }) {
  const set = (from: PedalRange, to: PedalRange, done: string) =>
    apply({ kind: "pedal_range", value: to }, done, from.start < from.end ? { kind: "pedal_range", value: from } : undefined);
  return (
    <Card title="Pedal range" wide>
      <p className="card-note">
        Raise the minimum if a pedal counts as pressed when your foot only rests on it. Lower the maximum to reach 100%
        without pushing it all the way. Saved in the pedals, so it works in every game.
      </p>
      <div className="pedal-ranges">
        {cap.pedals.map((p) => (
          <fieldset key={p.pedal} className="pedal-range">
            <legend>{p.pedal}</legend>
            {(["start", "end"] as const).map((end) => {
              const name = end === "start" ? "Minimum" : "Maximum";
              return (
                <SliderRow
                  key={end}
                  title={name}
                  label={`${p.pedal} ${name.toLowerCase()}`}
                  value={p[end]}
                  min={0}
                  max={100}
                  unit="%"
                  busy={busy}
                  onCommit={(v) => {
                    const to = withEnd(p, end, v);
                    if (to[end] !== p[end]) set(p, to, `${p.pedal} ${name.toLowerCase()} set to ${to[end]}%`);
                  }}
                />
              );
            })}
            <div className="setting-row">
              <span className="setting-title">Reversed</span>
              <button
                type="button"
                role="switch"
                className="switch"
                aria-checked={p.reversed}
                aria-label={`${p.pedal} reversed`}
                disabled={busy}
                onClick={() => set(p, { ...p, reversed: !p.reversed }, `${p.pedal} ${p.reversed ? "no longer reversed" : "reversed"}`)}
              >
                <span />
              </button>
            </div>
          </fieldset>
        ))}
      </div>
    </Card>
  );
}

const MODES: [RimMode, string][] = [
  ["revs", "With the revs"],
  ["on", "Always on"],
  ["off", "Off"],
];

/** The steering wheel's rev lights: when they light, how bright, and each one's colour. */
export function RimLightsCard({ cap, busy, apply }: { cap: Cap<"rim_lights">; busy: boolean; apply: Apply }) {
  const { lights } = cap;
  const [at, setAt] = useState<number | null>(0);
  const [preview, setPreview] = useState<Rgb | null>(null);
  const picked = at !== null && at < lights.colors.length ? at : null;
  const color = lights.colors[picked ?? 0];
  const key = JSON.stringify(lights);
  // The device answered (or another light was picked): show what is saved again.
  useEffect(() => setPreview(null), [key, picked]);
  const set = (to: RimLights, done: string) => {
    if (JSON.stringify(to) !== key) apply({ kind: "rim_lights", value: to }, done, { kind: "rim_lights", value: lights });
  };
  const shown = preview ? withColor(lights, picked, preview) : lights;
  const which = picked === null ? "All lights" : `Light ${picked + 1}`;
  const preset = shiftPreset(lights.shift_points);
  return (
    <Card title="RPM lights" wide>
      <p className="card-note">
        Kept in the steering wheel. AnyGear sets how the lights look; the game, or a program such as MOZA Pit House or
        SimHub, tells the wheel how high the engine is revving.
      </p>
      <div className="rim-lights" role="group" aria-label="Lights, first to last">
        {shown.colors.map((c, i) => (
          <button
            key={i}
            type="button"
            className="rim-light"
            aria-pressed={picked === null || picked === i}
            aria-label={`Light ${i + 1}, ${toHex(c)}`}
            onClick={() => setAt(i)}
          >
            <span style={{ background: css(c) }} data-off={lights.mode === "off" || undefined} />
            <span className="mono">{i + 1}</span>
          </button>
        ))}
      </div>
      <div className="rim-columns">
        <div className="tuning">
          <div className="setting-row setting-stack">
            <div className="setting-title">When they light</div>
            <div className="segmented" role="radiogroup" aria-label="When the lights light">
              {MODES.map(([mode, name]) => (
                <button key={mode} type="button" role="radio" aria-checked={mode === lights.mode} disabled={busy} onClick={() => set({ ...lights, mode }, `RPM lights: ${name.toLowerCase()}`)}>
                  {name}
                </button>
              ))}
            </div>
          </div>
          <SliderRow
            title="Brightness"
            label="RPM light brightness"
            value={lights.brightness}
            min={0}
            max={cap.brightness_max}
            unit={cap.brightness_max === 100 ? "%" : `of ${cap.brightness_max}`}
            busy={busy}
            onCommit={(brightness) => set({ ...lights, brightness }, `RPM light brightness set to ${brightness}`)}
          />
          {lights.shift_points.length > 0 && (
            <>
              <div className="setting-row setting-stack">
                <div>
                  <div className="setting-title">Shift timing</div>
                  <div className="setting-note">How far up the rev range the lights come on.{preset === null && " Yours is a mix of its own."}</div>
                </div>
                <div className="segmented" role="radiogroup" aria-label="Shift timing">
                  {SHIFT_PRESETS.map(([name, points]) => (
                    <button key={name} type="button" role="radio" aria-checked={name === preset} disabled={busy} onClick={() => set({ ...lights, shift_points: points }, `Shift timing: ${name.toLowerCase()}`)}>
                      {name}
                    </button>
                  ))}
                </div>
              </div>
              {picked !== null && picked < lights.shift_points.length && (
                <SliderRow
                  key={picked}
                  title={`${which} comes on at`}
                  value={lights.shift_points[picked]}
                  min={0}
                  max={100}
                  unit="%"
                  busy={busy}
                  onCommit={(v) =>
                    set({ ...lights, shift_points: lights.shift_points.map((p, i) => (i === picked ? v : p)) }, `${which} comes on at ${v}%`)
                  }
                />
              )}
            </>
          )}
        </div>
        <div className="rim-color">
          <div className="tuning-head">
            <span className="setting-title">Colour of {picked === null ? "all lights" : `light ${picked + 1}`}</span>
            <button type="button" className="link-button" aria-pressed={picked === null} onClick={() => setAt(picked === null ? 0 : null)}>
              {picked === null ? "One at a time" : "Pick all"}
            </button>
          </div>
          <ColorPicker
            key={String(picked)}
            value={color}
            disabled={busy}
            onChange={setPreview}
            onCommit={(c) => set(withColor(lights, picked, c), `${which} set to ${toHex(c)}`)}
          />
        </div>
      </div>
    </Card>
  );
}
