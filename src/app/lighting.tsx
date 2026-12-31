import { Paintbrush } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import type { Binding } from "./advanced.tsx";
import { Card, type Apply } from "./cards.tsx";
import { css, sameRgb, type Rgb } from "./color.ts";
import { ColorPicker } from "./ColorPicker.tsx";
import { groupEffects } from "./effects.ts";
import { keyLabel, keyName, layoutKeys, posKey } from "./keys.ts";
import type { CapabilityState, KeyColor, KeyDepth, LightEffect, LightZone } from "./types.ts";
import { keyStyle, type Board } from "./viaLayout.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

const ZONE_NAMES: Record<string, string> = {
  keys: "Keys",
  logo: "Logo",
  side: "Side light",
  underglow: "Underglow",
  backlight: "Backlight",
  scroll: "Scroll wheel",
  left: "Left side",
  right: "Right side",
  primary: "Main light",
  combined: "All lights",
  ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((n) => [`primary${n}`, `Light ${n}`])),
};

/** A mouse's zones, drawn on a mouse seen from above. */
const MOUSE_ZONES = ["backlight", "combined", "primary", "left", "right", "scroll", "logo"];

/** How a zone looks right now, for the preview. */
type Look =
  | { kind: "off" }
  | { kind: "solid"; color: Rgb }
  | { kind: "rainbow" }
  | { kind: "per_key"; colors: Map<string, Rgb> };

/** How the preview moves: a breath, a wave across the board, or still. */
type Motion = "breathe" | "wave" | "still";

const BREATHING = new Set(["Breathing", "Spectrum breathing", "Breathing 1", "Breathing 2", "Breathing 3", "Breathing 4", "Hue breathing"]);
const STILL = new Set(["Off", "Steady", "Solid color", "Custom", "Static", "Focus", "Up-down rainbow", "Left-right rainbow", "Light up on press", "Cross", "Ripple on press", "Rainbow on press"]);

function lookOf(zone: LightZone, effect: LightEffect | undefined, colors: Map<string, Rgb>): Look {
  if (!effect || effect.name === "Off") return { kind: "off" };
  if (effect.per_key) return { kind: "per_key", colors };
  if ((effect.colorful && zone.colorful) || !effect.color) return { kind: "rainbow" };
  return { kind: "solid", color: zone.color };
}

function motionOf(effect: LightEffect | undefined): Motion {
  if (!effect) return "still";
  if (BREATHING.has(effect.name)) return "breathe";
  return STILL.has(effect.name) ? "still" : "wave";
}

/** Seconds per cycle: faster effects cycle quicker. */
const cycle = (zone: LightZone) => 1.2 + (1 - zone.speed / Math.max(1, zone.speed_max)) * 5;

/** Glow strength from brightness, never fully dark so a dim setting is still visible. */
const glow = (zone: LightZone) => 0.25 + 0.75 * (zone.brightness / Math.max(1, zone.brightness_max));

/** The keyboard lit as it is: keys, logo and side strips. Paints keys in per-key mode. */
function LightPreview({
  keys,
  board,
  bindings,
  zones,
  selected,
  looks,
  paint,
  kind,
}: {
  /** "keyboard" draws a keyboard even when its keys aren't known. */
  kind?: string;
  keys: KeyDepth[];
  /** Where keys are drawn, when the keyboard has its own layout (VIA keyboards). */
  board?: Board | null;
  bindings: Map<string, Binding>;
  zones: LightZone[];
  selected: string;
  looks: Map<string, { look: Look; motion: Motion }>;
  paint?: { brush: Rgb; onPaint: (painted: Map<string, Rgb>) => void };
}) {
  const signature = keys.map((k) => `${k.row}:${k.col}:${k.code}`).join(",");
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const layout = useMemo(() => board ?? layoutKeys(keys), [signature, board]);
  const stroke = useRef<Map<string, Rgb> | null>(null);
  const [, redraw] = useState(0);

  useEffect(() => {
    const done = () => {
      if (stroke.current && stroke.current.size > 0 && paint) paint.onPaint(stroke.current);
      stroke.current = null;
      redraw((n) => n + 1);
    };
    window.addEventListener("pointerup", done);
    return () => window.removeEventListener("pointerup", done);
  }, [paint]);

  const zone = (id: string) => zones.find((z) => z.id === id);
  // A single-colour backlight lights the keys too.
  const keysId = zone("keys") ? "keys" : "backlight";
  const keysZone = zone(keysId);
  const keysLook = looks.get(keysId);
  const dab = (id: string) => {
    if (!paint || !stroke.current) return;
    stroke.current.set(id, paint.brush);
    redraw((n) => n + 1);
  };

  const strip = (id: string) => {
    const z = zone(id);
    const l = looks.get(id);
    if (!z || !l) return null;
    return (
      <span
        className={`lp-strip lp-${id}`}
        data-selected={selected === id || undefined}
        data-look={l.look.kind}
        data-motion={l.motion}
        style={
          {
            "--c": l.look.kind === "solid" ? css(l.look.color) : undefined,
            "--glow": glow(z),
            "--cycle": `${cycle(z)}s`,
          } as React.CSSProperties
        }
        aria-hidden="true"
      />
    );
  };

  // No keys known: a keyboard is drawn as a plain board lit by its backlight, a mouse from above.
  if (keys.length === 0 && !board) {
    const keyboard = kind === "keyboard";
    return (
      <div className="lp lp-mouse" role="img" aria-label="Lighting preview">
        <div className={keyboard ? "lpk" : "lpm"}>
          {MOUSE_ZONES.map((id) => {
            const z = zone(id);
            const l = looks.get(id);
            if (!z || !l) return null;
            return (
              <span
                key={id}
                className={`lp-strip ${keyboard ? "lpk" : "lpm"}-${id}`}
                data-selected={selected === id || undefined}
                data-look={l.look.kind}
                data-motion={l.motion}
                style={
                  {
                    "--c": l.look.kind === "solid" ? css(l.look.color) : undefined,
                    "--glow": glow(z),
                    "--cycle": `${cycle(z)}s`,
                  } as React.CSSProperties
                }
              />
            );
          })}
        </div>
      </div>
    );
  }

  return (
    <div className="lp" data-painting={paint ? "" : undefined}>
      {strip("logo")}
      {strip("side")}
      {strip("underglow")}
      <div className="kb lp-kb" role="group" aria-label={paint ? "Keyboard: click or drag across keys to paint them" : "Lighting preview"}>
        <div className="kb-board" style={{ "--units": layout.width, "--rows": layout.rows } as React.CSSProperties}>
          {layout.keys.map((k) => {
            const id = posKey(k);
            const code = bindings.get(id)?.code ?? k.code;
            const look = keysLook?.look ?? { kind: "off" };
            const painted = stroke.current?.get(id);
            const color =
              painted ?? (look.kind === "solid" ? look.color : look.kind === "per_key" ? look.colors.get(id) ?? [0, 0, 0] : null);
            const lit = look.kind === "rainbow" || (color !== null && !sameRgb(color as Rgb, [0, 0, 0]));
            const style = {
              ...keyStyle(k),
              // Position across the board, 0 to 1, for waves.
              "--fx": k.x / layout.width,
              "--c": color ? css(color as Rgb) : undefined,
              "--glow": keysZone ? glow(keysZone) : 0,
              "--cycle": keysZone ? `${cycle(keysZone)}s` : undefined,
            } as React.CSSProperties;
            return paint ? (
              <button
                key={id}
                type="button"
                className="kb-key lp-key"
                data-lit={lit || undefined}
                data-look={look.kind}
                aria-label={`${keyName(code)}${color ? `, ${css(color as Rgb)}` : ""}`}
                style={style}
                onPointerDown={(e) => {
                  if (e.button !== 0) return;
                  stroke.current = new Map();
                  dab(id);
                }}
                onPointerEnter={(e) => e.buttons & 1 && dab(id)}
                onClick={(e) => {
                  // Keyboard activation paints one key.
                  if (e.detail === 0) paint.onPaint(new Map([[id, paint.brush]]));
                }}
              >
                <span className="kb-label">{keyLabel(code)}</span>
              </button>
            ) : (
              <span
                key={id}
                className="kb-key lp-key"
                data-lit={lit || undefined}
                data-look={look.kind}
                data-motion={keysLook?.motion}
                style={style}
              >
                <span className="kb-label">{keyLabel(code)}</span>
              </span>
            );
          })}
        </div>
      </div>
    </div>
  );
}

/** A 0 to max value as a percentage slider, sent when released. */
function PercentSlider({
  label,
  value,
  max,
  disabled,
  onCommit,
}: {
  label: string;
  value: number;
  max: number;
  disabled?: boolean;
  onCommit: (v: number) => void;
}) {
  const [draft, setDraft] = useState(value);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setDraft(value);
  }, [value]);
  const pct = Math.round((draft / Math.max(1, max)) * 100);
  const commit = () => {
    dragging.current = false;
    if (draft !== value) onCommit(draft);
  };
  return (
    <div className="lc-slider">
      <div className="kb-rapid-row">
        <span className="quality-label">{label}</span>
        <span className="mono lc-value">{pct}%</span>
      </div>
      <input
        className="slider"
        type="range"
        min={0}
        max={max}
        value={draft}
        disabled={disabled}
        aria-label={label}
        aria-valuetext={`${pct}%`}
        style={{ "--fill": `${pct}%` } as React.CSSProperties}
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

/** Lighting for every zone, with a live preview, effects, colour and per-key painting. */
export function LightingPanel({
  lighting,
  keyColors,
  keys,
  board,
  bindings,
  busy,
  apply,
  kind,
}: {
  kind?: string;
  lighting: Cap<"lighting">;
  keyColors?: Cap<"key_colors">;
  keys: KeyDepth[];
  board?: Board | null;
  bindings: Map<string, Binding>;
  busy: boolean;
  apply: Apply;
}) {
  const [zoneId, setZoneId] = useState(lighting.zones[0]?.id ?? "keys");
  const zone = lighting.zones.find((z) => z.id === zoneId) ?? lighting.zones[0];
  const effect = zone.effects.find((e) => e.id === zone.effect);
  const [draftColor, setDraftColor] = useState<Rgb | null>(null);
  const [brush, setBrush] = useState<Rgb>([255, 255, 255]);

  const colors = useMemo(
    () => new Map((keyColors?.keys ?? []).map((k) => [posKey(k), k.color] as [string, Rgb])),
    [keyColors],
  );

  const looks = new Map(
    lighting.zones.map((z) => {
      const e = z.effects.find((x) => x.id === z.effect);
      const shown = z.id === zone.id && draftColor ? { ...z, color: draftColor } : z;
      return [z.id, { look: lookOf(shown, e, colors), motion: motionOf(e) }];
    }),
  );

  const current = { zone: zone.id, effect: zone.effect, brightness: zone.brightness, speed: zone.speed, color: zone.color, colorful: zone.colorful };
  const send = (patch: Partial<typeof current>, text: string) =>
    apply({ kind: "lighting", value: { ...current, ...patch } }, text, { kind: "lighting", value: current });

  const name = ZONE_NAMES[zone.id] ?? zone.id;
  const perKey = !!effect?.per_key && !!keyColors;

  const paintKeys = (painted: Map<string, Rgb>) => {
    const changed: KeyColor[] = [];
    const before: KeyColor[] = [];
    for (const [id, color] of painted) {
      const [row, col] = id.split(":").map(Number);
      const old = colors.get(id) ?? [0, 0, 0];
      if (sameRgb(old, color)) continue;
      changed.push({ row, col, color });
      before.push({ row, col, color: old });
    }
    if (changed.length === 0) return;
    apply(
      { kind: "key_colors", value: changed },
      changed.length === 1 ? "Key painted" : `${changed.length} keys painted`,
      { kind: "key_colors", value: before },
    );
  };

  const groups = groupEffects(zone.effects);
  const groupId = useId();

  // A device that can only be dimmed: its colours are its own, so none are drawn.
  if (lighting.zones.every((z) => z.effects.length === 0)) {
    return (
      <Card title="Lighting" wide>
        <p className="card-note">AnyGear can’t change this device’s colours or effects yet, only how bright they are.</p>
        <PercentSlider
          label="Brightness"
          value={zone.brightness}
          max={zone.brightness_max}
          disabled={busy}
          onCommit={(v) => send({ brightness: v }, `Brightness ${Math.round((v / zone.brightness_max) * 100)}%`)}
        />
      </Card>
    );
  }

  const fillAll = (color: Rgb) => paintKeys(new Map(keys.map((k) => [posKey(k), color] as [string, Rgb])));

  return (
    <Card
      title="Lighting"
      wide
      aside={
        lighting.zones.length > 1 && (
          <div className="segmented segmented-small" role="radiogroup" aria-label="Lighting zone">
            {lighting.zones.map((z) => (
              <button key={z.id} type="button" role="radio" aria-checked={z.id === zone.id} onClick={() => setZoneId(z.id)}>
                {ZONE_NAMES[z.id] ?? z.id}
              </button>
            ))}
          </div>
        )
      }
    >
      <div className="lt">
        <div className="lt-main">
          <LightPreview
            keys={keys}
            board={board}
            bindings={bindings}
            zones={lighting.zones}
            selected={zone.id}
            looks={looks}
            kind={kind}
            paint={zone.id === "keys" && perKey ? { brush, onPaint: paintKeys } : undefined}
          />

          <section className="lc-effects" aria-labelledby={`${groupId}-title`}>
            <h4 id={`${groupId}-title`} className="lt-heading">
              {name} effect
            </h4>
            <div className="lc-effect-list" role="radiogroup" aria-labelledby={`${groupId}-title`}>
              {groups.map((g) => (
                <div key={g.id} className="lc-group" role="group" aria-labelledby={`${groupId}-${g.id}`}>
                  <h5 id={`${groupId}-${g.id}`} className="lc-group-title">
                    {g.title}
                  </h5>
                  <div className="lc-effect-grid">
                    {g.effects.map((e) => (
                      <button
                        key={e.id}
                        type="button"
                        role="radio"
                        className="lc-effect"
                        aria-checked={e.id === zone.effect}
                        disabled={busy}
                        onClick={() => e.id !== zone.effect && send({ effect: e.id }, `${name}: ${e.name.toLowerCase()}`)}
                      >
                        <span className="lc-effect-dot" data-kind={e.name === "Off" ? "off" : e.per_key ? "per-key" : e.color ? "color" : "rainbow"} />
                        {e.name}
                      </button>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </section>
        </div>

        <section className="lt-side lc-controls" aria-label={`${name} settings`}>
          <header className="kb-panel-head">
            <h4>{perKey ? "Paint keys" : "Colour and motion"}</h4>
            {effect?.colorful && (
              <label className="check">
                <input
                  type="checkbox"
                  checked={zone.colorful}
                  disabled={busy}
                  onChange={(e) => send({ colorful: e.target.checked }, e.target.checked ? `${name}: full colour` : `${name}: one colour`)}
                />
                Full colour
              </label>
            )}
          </header>

          {effect?.name !== "Off" && (
            <PercentSlider
              label="Brightness"
              value={zone.brightness}
              max={zone.brightness_max}
              disabled={busy}
              onCommit={(v) => send({ brightness: v }, `${name} brightness ${Math.round((v / zone.brightness_max) * 100)}%`)}
            />
          )}
          {effect?.speed && (
            <PercentSlider
              label="Speed"
              value={zone.speed}
              max={zone.speed_max}
              disabled={busy}
              onCommit={(v) => send({ speed: v }, `${name} speed ${Math.round((v / zone.speed_max) * 100)}%`)}
            />
          )}

          {effect?.name === "Off" && <p className="card-hint">Lighting is off. Pick an effect to turn it on.</p>}

          {perKey ? (
            <>
              <p className="card-hint">
                <Paintbrush size={13} aria-hidden="true" /> Pick a colour, then click or drag across keys on the keyboard.
              </p>
              <ColorPicker value={brush} onCommit={setBrush} onChange={setBrush} />
              <div className="chips">
                <button type="button" className="chip" disabled={busy} onClick={() => fillAll(brush)}>
                  Fill every key
                </button>
                <button type="button" className="chip" disabled={busy} onClick={() => fillAll([0, 0, 0])}>
                  Clear every key
                </button>
              </div>
            </>
          ) : effect?.color && !(effect.colorful && zone.colorful) ? (
            <ColorPicker
              value={zone.color}
              disabled={busy}
              onChange={setDraftColor}
              onCommit={(c) => {
                setDraftColor(null);
                if (!sameRgb(c, zone.color)) send({ color: c }, `${name} colour changed`);
              }}
            />
          ) : (
            effect?.name !== "Off" && (
              <p className="card-hint">
                {effect?.colorful ? "Full colour cycles through every colour. Turn it off to pick one." : "This effect makes its own colours."}
              </p>
            )
          )}
        </section>
      </div>
    </Card>
  );
}
