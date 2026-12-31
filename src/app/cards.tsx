import { useEffect, useRef, useState, type ReactNode } from "react";
import { SCALE, fromPosition, nearest, stepFrom, toPosition } from "./scale.ts";
import type { CapabilityState, CapabilityValue } from "./types.ts";
import { useTween } from "./useTween.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

/** Applies a change. `undo` is the value that reverses it, offered in the toast. */
export type Apply = (value: CapabilityValue, done: string, undo?: CapabilityValue) => void;

const DPI_PRESETS = [400, 800, 1600, 3200];
const RANGE_PRESETS = [270, 360, 540, 720, 900, 1080, 1440];
const CENTERING_PRESETS: [number, string][] = [
  [0, "Off"],
  [25, "Light"],
  [50, "Medium"],
  [100, "Strong"],
];
/** Shown while a setting the device can't report hasn't been set by AnyGear. */
export const unreported = (device: string) => `The ${device} doesn’t report this, so AnyGear shows the last value it set.`;
const UNREPORTED = unreported("wheel");

export function Card({
  title,
  children,
  aside,
  wide,
  className,
}: {
  title: string;
  children: ReactNode;
  aside?: ReactNode;
  wide?: boolean;
  /** Extra classes for a card with its own layout, such as a card of settings rows. */
  className?: string;
}) {
  return (
    <section className={className ? `card ${className}` : "card"} data-wide={wide || undefined}>
      <header className="card-head">
        <h3>{title}</h3>
        {aside}
      </header>
      {children}
    </section>
  );
}

/** A large instrument-style number that glides to new values. */
export function Readout({ value, unit, muted }: { value: number | null; unit?: string; muted?: boolean }) {
  const shown = useTween(value ?? 0);
  return (
    <div className="readout" data-muted={muted || undefined}>
      {value === null ? (
        <span className="readout-unset">Not set</span>
      ) : (
        <>
          <span className="mono readout-value">{Math.round(shown)}</span>
          {unit && <span className="readout-unit">{unit}</span>}
        </>
      )}
    </div>
  );
}

/** Ruler ticks under a slider; `marks` are 0..1 positions that get a taller tick. */
export function Ruler({ marks = [] }: { marks?: number[] }) {
  return (
    <div className="ruler" aria-hidden="true">
      {Array.from({ length: 41 }, (_, i) => (
        <span key={i} data-major={i % 10 === 0 || undefined} />
      ))}
      {marks.map((m) => (
        <i key={m} style={{ left: `calc(9px + ${m} * (100% - 18px))` }} />
      ))}
    </div>
  );
}

function Locked({ onUnlock, busy }: { onUnlock: () => void; busy: boolean }) {
  return (
    <div className="locked">
      <p>Set by the mouse’s onboard memory.</p>
      <button type="button" className="btn btn-secondary btn-small" disabled={busy} onClick={onUnlock}>
        Let AnyGear control it
      </button>
    </div>
  );
}

/** Commits a dragged value when the pointer or key is released, not on every move. */
export function useDraft(current: number) {
  const [draft, setDraft] = useState(current);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setDraft(current);
  }, [current]);
  return { draft, setDraft, dragging };
}

export function BatteryPill({ cap }: { cap: Cap<"battery"> }) {
  if (cap.percent === null) return null;
  const low = cap.percent <= 15;
  return (
    <span className="battery" data-low={low || undefined} title={`Battery ${cap.percent}%`}>
      <span className="battery-body" aria-hidden="true">
        <span style={{ width: `${cap.percent}%` }} />
      </span>
      <span className="mono">{cap.percent}%</span>
      {cap.charging && <span className="battery-charging">Charging</span>}
    </span>
  );
}

export function DpiCard({
  cap,
  busy,
  apply,
}: {
  cap: Cap<"dpi">;
  busy: boolean;
  apply: Apply;
}) {
  const { draft, setDraft, dragging } = useDraft(cap.value);
  const [typing, setTyping] = useState<string | null>(null);
  const locked = !cap.changeable;
  const disabled = busy || locked;

  const commit = (value: number) => {
    dragging.current = false;
    const v = nearest(value, cap.choices);
    setDraft(v);
    if (v !== cap.value) apply({ kind: "dpi", value: v }, `DPI set to ${v}`, { kind: "dpi", value: cap.value });
  };

  const presets = DPI_PRESETS.filter((p) => cap.choices.includes(p));

  return (
    <Card title="Sensitivity" wide>
      <div className="readout-row">
        {typing === null ? (
          <button
            type="button"
            className="readout-button"
            disabled={disabled}
            title="Type an exact DPI"
            onClick={() => setTyping(String(draft))}
          >
            <Readout value={draft} unit="DPI" muted={locked} />
          </button>
        ) : (
          <form
            className="readout-edit"
            onSubmit={(e) => {
              e.preventDefault();
              const n = Number(typing);
              setTyping(null);
              if (Number.isFinite(n) && n > 0) commit(n);
            }}
          >
            <input
              className="mono"
              autoFocus
              inputMode="numeric"
              aria-label="DPI"
              value={typing}
              onChange={(e) => setTyping(e.target.value.replace(/[^0-9]/g, ""))}
              onBlur={() => setTyping(null)}
              onKeyDown={(e) => e.key === "Escape" && setTyping(null)}
            />
            <span className="readout-unit">DPI</span>
          </form>
        )}
        <div className="stepper">
          <button
            type="button"
            aria-label="Lower DPI"
            disabled={disabled || draft <= cap.choices[0]}
            onClick={() => commit(stepFrom(draft, -1, cap.choices))}
          >
            −
          </button>
          <button
            type="button"
            aria-label="Raise DPI"
            disabled={disabled || draft >= cap.choices[cap.choices.length - 1]}
            onClick={() => commit(stepFrom(draft, 1, cap.choices))}
          >
            +
          </button>
        </div>
      </div>

      <div className="slider-wrap">
        <input
          className="slider"
          type="range"
          min={0}
          max={SCALE}
          value={toPosition(draft, cap.choices)}
          disabled={disabled}
          aria-label="DPI"
          aria-valuetext={`${draft} DPI`}
          style={{ "--fill": `${toPosition(draft, cap.choices) / 10}%` } as React.CSSProperties}
          onChange={(e) => {
            dragging.current = true;
            setDraft(fromPosition(Number(e.target.value), cap.choices));
          }}
          onPointerUp={() => commit(draft)}
          onKeyUp={() => commit(draft)}
        />
        <Ruler marks={presets.map((p) => toPosition(p, cap.choices) / SCALE)} />
        <div className="scale-labels mono" aria-hidden="true">
          <span>{cap.choices[0]}</span>
          <span>{cap.choices[cap.choices.length - 1]}</span>
        </div>
      </div>

      <div className="chips" role="group" aria-label="DPI presets">
        {presets.map((p) => (
          <button
            key={p}
            type="button"
            className="chip mono"
            aria-pressed={p === cap.value}
            disabled={disabled}
            onClick={() => commit(p)}
          >
            {p}
          </button>
        ))}
      </div>
      {locked && <Locked busy={busy} onUnlock={() => apply({ kind: "onboard_memory", value: false }, "AnyGear now controls DPI and polling rate", { kind: "onboard_memory", value: true })} />}
    </Card>
  );
}

export function PollingCard({ cap, busy, apply, note }: { cap: Cap<"polling_rate">; busy: boolean; apply: Apply; note?: string }) {
  const locked = !cap.changeable;
  return (
    <Card title="Polling rate">
      <Readout value={cap.hz} unit="Hz" muted={locked} />
      <p className="card-note">
        {cap.hz !== null && `Reports ${cap.hz >= 1000 ? "every millisecond" : `every ${Math.round(1000 / cap.hz)} ms`}. `}
        Higher feels more responsive and uses a little more battery.
      </p>
      <div className="segmented" role="radiogroup" aria-label="Polling rate">
        {cap.choices.map((hz) => (
          <button
            key={hz}
            type="button"
            role="radio"
            aria-checked={hz === cap.hz}
            disabled={busy || locked}
            onClick={() =>
              hz !== cap.hz &&
              apply(
                { kind: "polling_rate", value: hz },
                `Polling rate set to ${hz} Hz`,
                cap.hz === null ? undefined : { kind: "polling_rate", value: cap.hz },
              )
            }
          >
            <span className="mono">{hz}</span>
          </button>
        ))}
      </div>
      {cap.hz === null && <p className="card-hint">{unreported("mouse")}</p>}
      {locked && note && <p className="card-hint">{note}</p>}
    </Card>
  );
}

export function OnboardCard({ cap, busy, apply }: { cap: Cap<"onboard_memory">; busy: boolean; apply: Apply }) {
  return (
    <Card
      title="Onboard memory"
      aside={
        <button
          type="button"
          role="switch"
          className="switch"
          aria-checked={cap.enabled}
          aria-label="Onboard memory"
          disabled={busy}
          onClick={() =>
            apply(
              { kind: "onboard_memory", value: !cap.enabled },
              cap.enabled ? "Onboard memory off: AnyGear controls the mouse" : "Onboard memory on: the mouse uses its saved settings",
              { kind: "onboard_memory", value: cap.enabled },
            )
          }
        >
          <span />
        </button>
      }
    >
      <p className="card-note">
        {cap.enabled
          ? "The mouse uses the settings saved inside it, wherever you plug it in: its DPI steps, buttons and polling rate. AnyGear changes those saved settings."
          : "AnyGear sets the sensitivity directly, and the buttons do what they always do. Turn this on to use the DPI steps and buttons saved in the mouse."}
      </p>
    </Card>
  );
}

/** A 270° arc showing how much of the wheel's maximum rotation is in use. */
function RangeGauge({ degrees, max }: { degrees: number | null; max: number }) {
  const shown = useTween(degrees ?? 0);
  const r = 46;
  const sweep = 270;
  const circumference = 2 * Math.PI * r;
  const track = (sweep / 360) * circumference;
  const fill = track * Math.min(1, shown / max);
  return (
    <svg className="gauge" viewBox="0 0 120 120" aria-hidden="true">
      <g transform="rotate(135 60 60)">
        <circle cx="60" cy="60" r={r} className="gauge-track" strokeDasharray={`${track} ${circumference}`} />
        <circle cx="60" cy="60" r={r} className="gauge-fill" strokeDasharray={`${fill} ${circumference}`} />
      </g>
    </svg>
  );
}

export function RangeCard({ cap, busy, apply }: { cap: Cap<"wheel_range">; busy: boolean; apply: Apply }) {
  const { draft, setDraft, dragging } = useDraft(cap.degrees ?? cap.max);
  const commit = (value: number) => {
    dragging.current = false;
    const v = Math.min(cap.max, Math.max(cap.min, Math.round(value / 10) * 10));
    setDraft(v);
    if (v !== cap.degrees)
      apply(
        { kind: "wheel_range", value: v },
        `Rotation set to ${v}°`,
        cap.degrees === null ? undefined : { kind: "wheel_range", value: cap.degrees },
      );
  };
  const shownValue = cap.degrees === null && !dragging.current ? null : draft;
  return (
    <Card title="Rotation range" wide>
      <div className="gauge-row">
        <div className="gauge-wrap">
          <RangeGauge degrees={shownValue} max={cap.max} />
          <div className="gauge-center">
            <Readout value={shownValue} unit="°" />
          </div>
        </div>
        <div className="gauge-side">
          <p className="card-note">
            How far the wheel turns from lock to lock. Most racing games use {Math.min(cap.max, 900)}°; formula cars feel right at 270° to 360°.
          </p>
          <div className="chips" role="group" aria-label="Rotation presets">
            {RANGE_PRESETS.filter((p) => p >= cap.min && p <= cap.max).map((p) => (
              <button key={p} type="button" className="chip mono" aria-pressed={p === cap.degrees} disabled={busy} onClick={() => commit(p)}>
                {p}°
              </button>
            ))}
          </div>
        </div>
      </div>
      <div className="slider-wrap">
        <input
          className="slider"
          type="range"
          min={cap.min}
          max={cap.max}
          step={10}
          value={draft}
          disabled={busy}
          aria-label="Rotation range"
          aria-valuetext={`${draft} degrees`}
          style={{ "--fill": `${((draft - cap.min) / (cap.max - cap.min)) * 100}%` } as React.CSSProperties}
          onChange={(e) => {
            dragging.current = true;
            setDraft(Number(e.target.value));
          }}
          onPointerUp={() => commit(draft)}
          onKeyUp={() => commit(draft)}
        />
        <Ruler />
        <div className="scale-labels mono" aria-hidden="true">
          <span>{cap.min}°</span>
          <span>{cap.max}°</span>
        </div>
      </div>
      {cap.degrees === null && <p className="card-hint">{UNREPORTED}</p>}
    </Card>
  );
}

export function CenteringCard({ cap, busy, apply }: { cap: Cap<"wheel_centering">; busy: boolean; apply: Apply }) {
  const label = (p: number) => (p === 0 ? "Off" : `${p}%`);
  const set = (p: number) =>
    p !== cap.percent &&
    apply(
      { kind: "wheel_centering", value: p },
      p === 0 ? "Centring spring off" : `Centring spring set to ${p}%`,
      cap.percent === null ? undefined : { kind: "wheel_centering", value: cap.percent },
    );
  return (
    <Card title="Centring spring">
      <div className="readout">
        {cap.percent === null ? (
          <span className="readout-unset">Not set</span>
        ) : (
          <span className="mono readout-value">{label(cap.percent)}</span>
        )}
      </div>
      <p className="card-note">
        Pulls the wheel back to the middle when you let go. Games usually add their own force feedback, so most people leave this off.
      </p>
      <div className="segmented" role="radiogroup" aria-label="Centring strength">
        {CENTERING_PRESETS.map(([p, name]) => (
          <button key={p} type="button" role="radio" aria-checked={p === cap.percent} disabled={busy} onClick={() => set(p)}>
            {name}
          </button>
        ))}
      </div>
      {cap.percent === null && <p className="card-hint">{UNREPORTED}</p>}
    </Card>
  );
}

/** A wheel's overall force feedback strength, kept in the wheel. */
export function StrengthCard({ cap, busy, apply }: { cap: Cap<"ffb_strength">; busy: boolean; apply: Apply }) {
  const { draft, setDraft, dragging } = useDraft(cap.percent);
  const commit = () => {
    dragging.current = false;
    if (draft !== cap.percent)
      apply({ kind: "ffb_strength", value: draft }, `Force feedback strength set to ${draft}%`, { kind: "ffb_strength", value: cap.percent });
  };
  return (
    <Card title="Force feedback strength">
      <Readout value={draft} unit="%" />
      <p className="card-note">Scales every force games send. Lower it if the wheel clips or feels too heavy.</p>
      <div className="slider-wrap">
        <input
          className="slider"
          type="range"
          min={0}
          max={100}
          value={draft}
          disabled={busy}
          aria-label="Force feedback strength"
          aria-valuetext={`${draft}%`}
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
