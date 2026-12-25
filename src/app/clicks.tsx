import { useState } from "react";
import { Card, type Apply, useDraft } from "./cards.tsx";
import type { CapabilityState, ClickButton } from "./types.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

type Level = "actuation" | "rapid_trigger" | "haptics";

const LEVELS: { id: Level; title: string; note: string; min: number }[] = [
  { id: "actuation", title: "Click point", note: "How far down it clicks. 1 is the lightest press.", min: 1 },
  { id: "rapid_trigger", title: "Rapid trigger", note: "How far up it lets go. 1 is the quickest to click again.", min: 1 },
  { id: "haptics", title: "Click strength", note: "How strong the click feels under your finger.", min: 0 },
];

function LevelSlider({
  button,
  level,
  value,
  max,
  busy,
  onSet,
}: {
  button: string;
  level: (typeof LEVELS)[number];
  value: number;
  max: number;
  busy: boolean;
  onSet: (v: number) => void;
}) {
  const { draft, setDraft, dragging } = useDraft(value);
  const text = level.min === 0 && draft === 0 ? "Off" : `${draft} of ${max}`;
  const commit = () => {
    dragging.current = false;
    if (draft !== value) onSet(draft);
  };
  return (
    <div className="click-level">
      <div className="click-level-head">
        <span className="setting-title">{level.title}</span>
        <span className="mono">{text}</span>
      </div>
      <p className="setting-note">{level.note}</p>
      <input
        className="slider"
        type="range"
        min={level.min}
        max={max}
        value={draft}
        disabled={busy}
        aria-label={`${button} button: ${level.title.toLowerCase()}`}
        aria-valuetext={text}
        style={{ "--fill": `${((draft - level.min) / (max - level.min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => {
          dragging.current = true;
          setDraft(Number(e.target.value));
        }}
        onPointerUp={commit}
        onKeyUp={commit}
      />
    </div>
  );
}

/** When each analog mouse button clicks and lets go, and how the click feels. */
export function ClickFeelCard({ cap, busy, apply }: { cap: Cap<"click_feel">; busy: boolean; apply: Apply }) {
  const [picked, setPicked] = useState(0);
  const selected = cap.buttons[picked] ? picked : 0;
  const now = cap.buttons[selected];
  if (!now) return null;
  const max: Record<Level, number> = { actuation: cap.actuation_max, rapid_trigger: cap.rapid_trigger_max, haptics: cap.haptics_max };
  const levels = ({ actuation, rapid_trigger, haptics }: ClickButton) => ({ actuation, rapid_trigger, haptics });
  const set = (level: (typeof LEVELS)[number], v: number) =>
    apply(
      { kind: "click_feel", value: { button: selected, ...levels(now), [level.id]: v } },
      `${now.name} button: ${level.title.toLowerCase()} ${level.min === 0 && v === 0 ? "off" : `set to ${v}`}`,
      { kind: "click_feel", value: { button: selected, ...levels(now) } },
    );
  return (
    <Card title="Click feel" wide>
      <p className="card-note">Saved in the mouse for each button. The numbers are the mouse’s own steps.</p>
      <div className="segmented" role="radiogroup" aria-label="Button to set">
        {cap.buttons.map((b, i) => (
          <button key={b.name} type="button" role="radio" aria-checked={i === selected} onClick={() => setPicked(i)}>
            {b.name}
          </button>
        ))}
      </div>
      <div className="click-levels">
        {LEVELS.filter((level) => max[level.id] > level.min).map((level) => (
          <LevelSlider key={`${selected}-${level.id}`} button={now.name} level={level} value={now[level.id]} max={max[level.id]} busy={busy} onSet={(v) => set(level, v)} />
        ))}
      </div>
    </Card>
  );
}
