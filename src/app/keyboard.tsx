import { X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Binding } from "./advanced.tsx";
import { Card, Ruler, type Apply } from "./cards.tsx";
import { ARROWS, WASD, keyLabel, keyName, layoutKeys, listOf, mm, mostCommon, pairPartners, posKey } from "./keys.ts";
import { SCALE, fromPosition, toPosition } from "./scale.ts";
import type { CapabilityState, KeyDepth, KeyPair, KeyPos, KeyRapid, PairMode } from "./types.ts";
import { useTween } from "./useTween.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

/** A depth in millimetres that glides to new values; `null` reads "Mixed". */
function MmReadout({ um, small }: { um: number | null; small?: boolean }) {
  const shown = useTween(um ?? 0);
  return (
    <div className="readout">
      {um === null ? (
        <span className="readout-unset">Mixed</span>
      ) : (
        <>
          <span className={`mono readout-value${small ? " readout-small" : ""}`}>{(shown / 1000).toFixed(um % 10 === 0 ? 2 : 3)}</span>
          <span className="readout-unit">mm</span>
        </>
      )}
    </div>
  );
}

/** Keeps a slider's value while it is dragged, and follows the device otherwise. */
function useDraft(current: number) {
  const [draft, setDraft] = useState(current);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setDraft(current);
  }, [current]);
  return { draft, setDraft, dragging };
}

/** The one value every item shares, or null when they differ. */
function common<T>(items: T[]): T | null {
  return items.length > 0 && items.every((x) => x === items[0]) ? items[0] : null;
}

/** Rapid trigger distances, dense where they matter (a few hundredths of a millimetre). */
function rapidChoices(min: number, max: number): number[] {
  const out: number[] = [];
  const add = (from: number, to: number, step: number) => {
    for (let v = from; v <= to; v += step) if (v >= min && v <= max && out[out.length - 1] !== v) out.push(v);
  };
  add(1, 10, 1);
  add(15, 100, 5);
  add(110, 1000, 10);
  add(1050, max, 50);
  if (out[out.length - 1] !== max) out.push(max);
  return out;
}

function MmSlider({
  label,
  value,
  min,
  max,
  disabled,
  log,
  onDraft,
  onCommit,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  disabled?: boolean;
  /** Logarithmic: fine steps near the minimum. */
  log?: number[];
  onDraft: (v: number) => void;
  onCommit: () => void;
}) {
  const position = log ? toPosition(value, log) : value;
  const fill = log ? position / SCALE : (value - min) / (max - min);
  return (
    <div className="slider-wrap">
      <input
        className="slider"
        type="range"
        min={log ? 0 : min}
        max={log ? SCALE : max}
        step={log ? 1 : 10}
        value={position}
        disabled={disabled}
        aria-label={label}
        aria-valuetext={`${mm(value)} millimetres`}
        style={{ "--fill": `${fill * 100}%` } as React.CSSProperties}
        onChange={(e) => onDraft(log ? fromPosition(Number(e.target.value), log) : Number(e.target.value))}
        onPointerUp={onCommit}
        onKeyUp={onCommit}
      />
      <Ruler />
      <div className="scale-labels mono" aria-hidden="true">
        <span>{mm(min)}</span>
        <span>{mm(max)} mm</span>
      </div>
    </div>
  );
}

type View = "actuation" | "rapid";

/** What a key shows on the map in this view: its actuation point, or its rapid trigger distance or "Off". */
function shownValue(view: View, depth: number, rapid: KeyRapid | undefined): string {
  if (view === "actuation") return mm(depth);
  return rapid?.enabled ? mm(rapid.press) : "Off";
}

/** The keyboard drawn from its own matrix. Click a key to select it; drag to paint a selection. */
function KeyboardMap({
  keys,
  rapid,
  max,
  view,
  usual,
  selected,
  onSelected,
  bindings,
}: {
  keys: KeyDepth[];
  rapid: Map<string, KeyRapid>;
  max: number;
  view: View;
  /** The value most keys share: stated once beside the map, so only keys that differ show theirs. */
  usual: string | null;
  selected: Set<string>;
  onSelected: (next: Set<string>) => void;
  bindings: Map<string, Binding>;
}) {
  const signature = keys.map((k) => `${k.row}:${k.col}:${k.code}`).join(",");
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const layout = useMemo(() => layoutKeys(keys), [signature]);
  const depth = new Map(keys.map((k) => [posKey(k), k.depth]));
  const painting = useRef<boolean | null>(null);
  const latest = useRef(selected);
  latest.current = selected;

  useEffect(() => {
    const stop = () => (painting.current = null);
    window.addEventListener("pointerup", stop);
    return () => window.removeEventListener("pointerup", stop);
  }, []);

  const paint = (id: string, on: boolean) => {
    const next = new Set(latest.current);
    if (on) next.add(id);
    else next.delete(id);
    latest.current = next;
    onSelected(next);
  };

  return (
    <div className="kb" role="group" aria-label="Keyboard: select keys to change">
      <div className="kb-board" style={{ "--units": layout.width, "--rows": layout.rows } as React.CSSProperties}>
        {layout.keys.map((k) => {
          const id = posKey(k);
          const bound = bindings.get(id);
          const code = bound?.code ?? k.code;
          const d = depth.get(id) ?? 0;
          const r = rapid.get(id);
          const on = selected.has(id);
          const value = shownValue(view, d, r);
          return (
            <button
              key={id}
              type="button"
              className="kb-key"
              aria-pressed={on}
              aria-label={`${keyName(code)}${bound ? ` (${bound.badge})` : ""}, ${view === "actuation" ? `${mm(d)} millimetres` : r?.enabled ? `rapid trigger ${mm(r.press)} millimetres` : "rapid trigger off"}`}
              title={r ? `${keyName(code)}: ${mm(d)} mm${r.enabled ? `, rapid trigger ${mm(r.press)} down / ${mm(r.release)} up` : ""}` : keyName(code)}
              data-off={(view === "rapid" && !r?.enabled) || undefined}
              style={
                {
                  "--x": k.x,
                  "--y": k.y,
                  "--w": k.w,
                  "--d": view === "actuation" ? `${(d / max) * 100}%` : r?.enabled ? "100%" : "0%",
                } as React.CSSProperties
              }
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                painting.current = !on;
                paint(id, !on);
              }}
              onPointerEnter={(e) => {
                if (painting.current !== null && e.buttons & 1) paint(id, painting.current);
              }}
              onClick={(e) => {
                // Keyboard activation (Enter, Space) arrives as a click with no pointer.
                if (e.detail === 0) paint(id, !on);
              }}
            >
              <span className="kb-label">{keyLabel(code)}</span>
              {bound && <span className="kb-badge">{bound.badge}</span>}
              {value !== usual && <span className="kb-value mono">{value}</span>}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Actuation point and rapid trigger, per key, on a map of the keyboard. */
export function KeyTravelCard({
  actuation,
  rapid,
  pairs = [],
  bindings,
  busy,
  apply,
}: {
  actuation: Cap<"actuation">;
  rapid?: Cap<"rapid_trigger">;
  /** Snap tap pairs: each shares one actuation point and one rapid trigger switch. */
  pairs?: KeyPair[];
  bindings: Map<string, Binding>;
  busy: boolean;
  apply: Apply;
}) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [view, setView] = useState<View>("actuation");
  const rapidOf = useMemo(() => new Map((rapid?.keys ?? []).map((k) => [posKey(k), k])), [rapid]);

  const chosen = actuation.keys.filter((k) => selected.has(posKey(k)));
  const positions: KeyPos[] = chosen.map(({ row, col }) => ({ row, col }));
  const codeOf = (k: KeyDepth) => bindings.get(posKey(k))?.code ?? k.code;
  const who = chosen.length === 1 ? keyName(codeOf(chosen[0])) : `${chosen.length} keys`;
  const none = chosen.length === 0;
  // Partners of chosen keys in snap tap pairs move with them.
  const partners = pairPartners(positions, pairs);
  const partnerNames = partners
    .map((p) => actuation.keys.find((k) => k.row === p.row && k.col === p.col))
    .filter((k): k is KeyDepth => !!k)
    .map((k) => keyName(codeOf(k)));
  const partnerNote = (what: string) =>
    partnerNames.length === 0
      ? ""
      : `. ${listOf(partnerNames)} ${partnerNames.length === 1 ? "changes" : "change"} too: a snap tap pair shares one ${what}`;

  const pick = (codes: number[] | "all" | "none") =>
    setSelected(
      new Set(codes === "none" ? [] : actuation.keys.filter((k) => codes === "all" || codes.includes(codeOf(k))).map(posKey)),
    );

  // Actuation point.
  const sharedDepth = common(chosen.map((k) => k.depth));
  const depth = useDraft(sharedDepth ?? chosen[0]?.depth ?? 1000);
  const commitDepth = (v = depth.draft) => {
    depth.dragging.current = false;
    if (none || v === sharedDepth) return;
    apply(
      { kind: "actuation", value: { keys: positions, depth: v } },
      `${who} now ${chosen.length === 1 ? "presses" : "press"} at ${mm(v)} mm${partnerNote("actuation point")}`,
      sharedDepth === null ? undefined : { kind: "actuation", value: { keys: positions, depth: sharedDepth } },
    );
  };

  // Rapid trigger.
  const rapids = chosen.map((k) => rapidOf.get(posKey(k))).filter((r): r is KeyRapid => !!r);
  const sharedOn = common(rapids.map((r) => r.enabled));
  const sharedPress = common(rapids.map((r) => r.press));
  const sharedRelease = common(rapids.map((r) => r.release));
  const press = useDraft(sharedPress ?? rapids[0]?.press ?? 100);
  const release = useDraft(sharedRelease ?? rapids[0]?.release ?? 100);
  const [linked, setLinked] = useState(true);
  useEffect(() => {
    if (sharedPress !== null && sharedRelease !== null) setLinked(sharedPress === sharedRelease);
  }, [sharedPress, sharedRelease]);
  const choices = rapid ? rapidChoices(rapid.min, rapid.max) : [];
  const before =
    sharedOn !== null && sharedPress !== null && sharedRelease !== null
      ? { kind: "rapid_trigger" as const, value: { keys: positions, enabled: sharedOn, press: sharedPress, release: sharedRelease } }
      : undefined;
  const commitRapid = (enabled: boolean, p = press.draft, r = linked ? press.draft : release.draft) => {
    press.dragging.current = false;
    release.dragging.current = false;
    if (none || (enabled === sharedOn && p === sharedPress && r === sharedRelease)) return;
    const text = !enabled
      ? `Rapid trigger off for ${who}`
      : p === r
        ? `Rapid trigger on for ${who} at ${mm(p)} mm`
        : `Rapid trigger on for ${who}: ${mm(p)} mm down, ${mm(r)} mm up`;
    // Only the switch is shared in a pair; distances stay each key's own.
    const shared = enabled !== sharedOn ? partnerNote("rapid trigger switch") : "";
    apply({ kind: "rapid_trigger", value: { keys: positions, enabled, press: p, release: r } }, text + shared, before);
  };

  const all = actuation.keys.length;
  const onCount = rapid?.keys.filter((k) => k.enabled).length ?? 0;
  const usual = mostCommon(actuation.keys.map((k) => shownValue(view, k.depth, rapidOf.get(posKey(k)))));
  const usualText = usual && (view === "rapid" && usual.value === "Off" ? "rapid trigger off" : `${usual.value} mm`);

  return (
    <Card
      title="Key travel"
      wide
      aside={
        rapid && (
          <div className="segmented segmented-small" role="radiogroup" aria-label="What the keys show">
            <button type="button" role="radio" aria-checked={view === "actuation"} onClick={() => setView("actuation")}>
              Actuation
            </button>
            <button type="button" role="radio" aria-checked={view === "rapid"} onClick={() => setView("rapid")}>
              Rapid trigger
            </button>
          </div>
        )
      }
    >
      <p className="card-note">
        Magnetic switches can register anywhere in their travel. Pick keys, then set how far down they press
        {rapid ? ", and whether rapid trigger resets them the moment they start to rise." : "."}
      </p>

      <div className="kt">
        <div className="kt-map">
          <KeyboardMap
            keys={actuation.keys}
            rapid={rapidOf}
            max={actuation.max}
            view={view}
            usual={usual?.value ?? null}
            selected={selected}
            onSelected={setSelected}
            bindings={bindings}
          />

          <div className="kb-tools">
            <p className="kb-legend">
              {usual && (
                <span>
                  {usual.count === all ? "All keys" : "Most keys"}: <span className="mono">{usualText}</span>
                </span>
              )}
              {view === "rapid" && rapid && (
                <span className="kb-legend-extra">
                  On for {onCount} of {all}
                </span>
              )}
            </p>
            <div className="chips" role="group" aria-label="Select keys">
              <button type="button" className="chip" onClick={() => pick("all")}>
                All keys
              </button>
              <button type="button" className="chip" onClick={() => pick(WASD)}>
                WASD
              </button>
              <button type="button" className="chip" onClick={() => pick(ARROWS)}>
                Arrows
              </button>
              <button type="button" className="chip" disabled={none} onClick={() => pick("none")}>
                Clear
              </button>
            </div>
          </div>
        </div>

        <div className="kt-side">
          <p className="kt-who" aria-live="polite">
            {none ? "No keys selected" : `${who} selected`}
          </p>
          {none ? (
            <p className="kt-prompt">
              Click a key, or drag across several, to set how far {rapid ? "it presses and its rapid trigger" : "it presses"}.
            </p>
          ) : (
          <div className="kb-editor">
            <section className="kb-panel" aria-label="Actuation point">
              <header className="kb-panel-head">
                <h4>Actuation point</h4>
              </header>
              <MmReadout um={depth.dragging.current ? depth.draft : sharedDepth} />
              <MmSlider
                label="Actuation point"
                value={depth.draft}
                min={actuation.min}
                max={actuation.max}
                disabled={busy}
                onDraft={(v) => {
                  depth.dragging.current = true;
                  depth.setDraft(v);
                }}
                onCommit={() => commitDepth()}
              />
              <div className="chips" role="group" aria-label="Actuation presets">
                {[100, 500, 1000, 1500, 2000]
                  .filter((p) => p >= actuation.min && p <= actuation.max)
                  .map((p) => (
                    <button key={p} type="button" className="chip mono" aria-pressed={p === sharedDepth} disabled={busy} onClick={() => commitDepth(p)}>
                      {mm(p)}
                    </button>
                  ))}
              </div>
              <p className="card-hint">Shallow is faster and lighter to trigger; deeper avoids accidental presses.</p>
              {partnerNames.length > 0 && (
                <p className="card-hint">
                  {listOf(partnerNames)} {partnerNames.length === 1 ? "is" : "are"} in a snap tap pair with{" "}
                  {chosen.length === 1 ? "this key" : "these keys"}, so {partnerNames.length === 1 ? "it changes" : "they change"} with{" "}
                  {chosen.length === 1 ? "it" : "them"}: a pair shares one actuation point and one rapid trigger switch.
                </p>
              )}
            </section>

            {rapid && (
              <section className="kb-panel" aria-label="Rapid trigger">
                <header className="kb-panel-head">
                  <h4>Rapid trigger</h4>
                  <button
                    type="button"
                    role="switch"
                    className="switch"
                    aria-checked={sharedOn === true}
                    aria-label="Rapid trigger"
                    disabled={busy}
                    onClick={() => commitRapid(sharedOn !== true)}
                  >
                    <span />
                  </button>
                </header>
                {sharedOn === null && <p className="card-hint">On for some of these keys and off for others.</p>}
                {sharedOn === false ? (
                  <p className="card-hint">
                    Off: {chosen.length === 1 ? "the key lets go" : "these keys let go"} only when {chosen.length === 1 ? "it rises" : "they rise"} back
                    past the actuation point.
                  </p>
                ) : (
                  <>
                    <div className="kb-rapid-row">
                      <span className="quality-label">{linked ? "Sensitivity" : "Press"}</span>
                      <MmReadout um={press.dragging.current ? press.draft : sharedPress} small />
                    </div>
                    <MmSlider
                      label={linked ? "Rapid trigger sensitivity" : "Rapid trigger press distance"}
                      value={press.draft}
                      min={rapid.min}
                      max={rapid.max}
                      log={choices}
                      disabled={busy}
                      onDraft={(v) => {
                        press.dragging.current = true;
                        press.setDraft(v);
                        if (linked) release.setDraft(v);
                      }}
                      onCommit={() => commitRapid(true)}
                    />
                    {!linked && (
                      <>
                        <div className="kb-rapid-row">
                          <span className="quality-label">Release</span>
                          <MmReadout um={release.dragging.current ? release.draft : sharedRelease} small />
                        </div>
                        <MmSlider
                          label="Rapid trigger release distance"
                          value={release.draft}
                          min={rapid.min}
                          max={rapid.max}
                          log={choices}
                          disabled={busy}
                          onDraft={(v) => {
                            release.dragging.current = true;
                            release.setDraft(v);
                          }}
                          onCommit={() => commitRapid(true)}
                        />
                      </>
                    )}
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={linked}
                        onChange={(e) => {
                          setLinked(e.target.checked);
                          if (e.target.checked && press.draft !== release.draft) commitRapid(true, press.draft, press.draft);
                        }}
                      />
                      Same distance down and up
                    </label>
                    <p className="card-hint">How far a key must move to press again or let go. Smaller reacts faster.</p>
                  </>
                )}
              </section>
            )}
          </div>
          )}
        </div>
      </div>
    </Card>
  );
}

/** Travel ignored at the top and bottom of every key. */
export function DeadZoneCard({ cap, busy, apply }: { cap: Cap<"dead_zone">; busy: boolean; apply: Apply }) {
  const top = useDraft(cap.top);
  const bottom = useDraft(cap.bottom);
  const commit = () => {
    top.dragging.current = false;
    bottom.dragging.current = false;
    if (top.draft === cap.top && bottom.draft === cap.bottom) return;
    apply(
      { kind: "dead_zone", value: { top: top.draft, bottom: bottom.draft } },
      `Dead zones set to ${mm(top.draft)} mm at the top and ${mm(bottom.draft)} mm at the bottom`,
      { kind: "dead_zone", value: { top: cap.top, bottom: cap.bottom } },
    );
  };
  return (
    <Card title="Dead zones">
      <p className="card-note">
        Ignores a little travel at the top, so a resting finger never presses, and at the bottom, so bottoming out doesn’t
        count as letting go.
      </p>
      {(["top", "bottom"] as const).map((edge) => {
        const d = edge === "top" ? top : bottom;
        return (
          <div key={edge} className="kb-zone">
            <div className="kb-rapid-row">
              <span className="quality-label">{edge === "top" ? "Top" : "Bottom"}</span>
              <MmReadout um={d.draft} small />
            </div>
            <MmSlider
              label={`${edge === "top" ? "Top" : "Bottom"} dead zone`}
              value={d.draft}
              min={0}
              max={cap.max}
              disabled={busy}
              onDraft={(v) => {
                d.dragging.current = true;
                d.setDraft(v);
              }}
              onCommit={commit}
            />
          </div>
        );
      })}
    </Card>
  );
}

const MODES: Exclude<PairMode, "other">[] = ["last_pressed", "first_wins", "second_wins", "neither", "deeper"];

function modeLabel(mode: PairMode, first: string, second: string): string {
  switch (mode) {
    case "last_pressed":
      return "Last pressed wins";
    case "first_wins":
      return `${first} wins`;
    case "second_wins":
      return `${second} wins`;
    case "neither":
      return "Neither counts";
    case "deeper":
      return "Deeper press wins";
    default:
      return "Set in ATK’s app";
  }
}

/** Pairs of opposite keys that never count as held together: snap tap, or SOCD. */
export function KeyPairsCard({
  cap,
  keys,
  bindings,
  busy,
  apply,
}: {
  cap: Cap<"key_pairs">;
  keys: KeyDepth[];
  bindings: Map<string, Binding>;
  busy: boolean;
  apply: Apply;
}) {
  const codeAt = new Map(keys.map((k) => [posKey(k), bindings.get(posKey(k))?.code ?? k.code]));
  const name = (p: KeyPos) => keyLabel(codeAt.get(posKey(p)) ?? 0) || keyName(codeAt.get(posKey(p)) ?? 0);
  const choices = keys;
  const [first, setFirst] = useState("");
  const [second, setSecond] = useState("");
  const [mode, setMode] = useState<Exclude<PairMode, "other">>("last_pressed");
  const free = Array.from({ length: cap.slots }, (_, i) => i).find((s) => !cap.pairs.some((p) => p.slot === s));
  const parse = (id: string): KeyPos | null => {
    const [row, col] = id.split(":").map(Number);
    return id ? { row, col } : null;
  };
  const a = parse(first);
  const b = parse(second);
  const canAdd = !busy && free !== undefined && a && b && first !== second;

  const changeMode = (pair: KeyPair, m: Exclude<PairMode, "other">) =>
    m !== pair.mode &&
    apply(
      { kind: "key_pair", value: { ...pair, mode: m } },
      `${name(pair.first)} and ${name(pair.second)}: ${modeLabel(m, name(pair.first), name(pair.second)).toLowerCase()}`,
      pair.mode === "other" ? undefined : { kind: "key_pair", value: pair },
    );

  return (
    <Card title="Snap tap">
      <p className="card-note">
        When both keys of a pair are held, only one counts. Pair A with D and strafing switches direction instantly. Also
        called SOCD.
      </p>
      {cap.pairs.length === 0 && <p className="card-hint">No pairs yet.</p>}
      <ul className="pairs">
        {cap.pairs.map((p) => (
          <li key={p.slot} className="pair">
            <span className="pair-keys">
              <kbd>{name(p.first)}</kbd>
              <span aria-hidden="true">+</span>
              <kbd>{name(p.second)}</kbd>
            </span>
            {p.mode === "other" ? (
              <span className="card-hint">{modeLabel(p.mode, "", "")}</span>
            ) : (
              <select
                className="select"
                aria-label={`What happens when ${name(p.first)} and ${name(p.second)} are both held`}
                value={p.mode}
                disabled={busy}
                onChange={(e) => changeMode(p, e.target.value as Exclude<PairMode, "other">)}
              >
                {MODES.map((m) => (
                  <option key={m} value={m}>
                    {modeLabel(m, name(p.first), name(p.second))}
                  </option>
                ))}
              </select>
            )}
            <button
              type="button"
              className="icon-only"
              aria-label={`Remove the ${name(p.first)} and ${name(p.second)} pair`}
              title="Remove"
              disabled={busy}
              onClick={() =>
                apply({ kind: "clear_key_pair", value: p.slot }, `${name(p.first)} and ${name(p.second)} unpaired`, p.mode === "other" ? undefined : { kind: "key_pair", value: p })
              }
            >
              <X size={14} />
            </button>
          </li>
        ))}
      </ul>

      <form
        className="pair-add"
        onSubmit={(e) => {
          e.preventDefault();
          if (!canAdd || free === undefined || !a || !b) return;
          apply(
            { kind: "key_pair", value: { slot: free, first: a, second: b, mode } },
            `${name(a)} and ${name(b)} paired: ${modeLabel(mode, name(a), name(b)).toLowerCase()}`,
            { kind: "clear_key_pair", value: free },
          );
          setFirst("");
          setSecond("");
        }}
      >
        <select className="select" aria-label="First key" value={first} onChange={(e) => setFirst(e.target.value)}>
          <option value="">Key</option>
          {choices.map((k) => (
            <option key={posKey(k)} value={posKey(k)}>
              {keyName(codeAt.get(posKey(k)) ?? k.code)}
            </option>
          ))}
        </select>
        <span aria-hidden="true">+</span>
        <select className="select" aria-label="Second key" value={second} onChange={(e) => setSecond(e.target.value)}>
          <option value="">Key</option>
          {choices.map((k) => (
            <option key={posKey(k)} value={posKey(k)} disabled={posKey(k) === first}>
              {keyName(codeAt.get(posKey(k)) ?? k.code)}
            </option>
          ))}
        </select>
        <select
          className="select"
          aria-label="When both are held"
          value={mode}
          onChange={(e) => setMode(e.target.value as Exclude<PairMode, "other">)}
        >
          {MODES.map((m) => (
            <option key={m} value={m}>
              {modeLabel(m, a ? name(a) : "First", b ? name(b) : "Second")}
            </option>
          ))}
        </select>
        <button type="submit" className="btn btn-secondary btn-small" disabled={!canAdd}>
          Add pair
        </button>
      </form>
      {free === undefined && <p className="card-hint">All {cap.slots} pairs are in use. Remove one to add another.</p>}
    </Card>
  );
}
