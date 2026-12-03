import { Keyboard, RotateCcw, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Binding } from "./advanced.tsx";
import { Card, type Apply } from "./cards.tsx";
import {
  GROUPS,
  MODS,
  NO,
  TRANSPARENT,
  codeFromEvent,
  codeLabel,
  codeName,
  layerChoices,
  shortcut,
  type GroupId,
} from "./keycodes.ts";
import { PLAIN_KEYS, isDks, isTapDance, keyName, posKey } from "./keys.ts";
import type { CapabilityState, CapabilityValue, KeyCode } from "./types.ts";
import { keyStyle, layoutChoices, optionName, packChoices, useKeyboardBoard, type Board, type ViaLayout } from "./viaLayout.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

/** What each key did when AnyGear first saw the keyboard, keyed `layer:row:col`. */
export type Original = Map<string, number>;

export function originalFrom(values: CapabilityValue[]): Original {
  const out: Original = new Map();
  for (const v of values) if (v.kind === "key_map") for (const k of v.value.keys) out.set(`${v.value.layer}:${k.row}:${k.col}`, k.code);
  return out;
}

const CHOICE_GROUPS: { id: GroupId; title: string }[] = [
  { id: "keys", title: "Letters" },
  { id: "symbols", title: "Symbols" },
  { id: "function", title: "F-keys" },
  { id: "navigation", title: "Navigation" },
  { id: "modifiers", title: "Modifiers" },
  { id: "media", title: "Media" },
  { id: "lighting", title: "Lighting" },
  { id: "layers", title: "Layers" },
  { id: "shortcut", title: "Shortcut" },
  { id: "off", title: "Off" },
];

const advanced = (code: number) => isTapDance(code) || isDks(code);

/**
 * Whether a key no longer does what it did when AnyGear first saw the keyboard, in a way Reset
 * here can undo. Mod-tap, toggle and DKS keys are left out both ways: their entries are emptied
 * when the key is remapped, so putting the code back alone would leave a key that does nothing.
 * Those come back through Advanced keys or the Original profile.
 */
const canReset = (was: number | undefined, now: number) => was !== undefined && was !== now && !advanced(now) && !advanced(was);

/** Groups shown as a grid of key labels, like keys themselves, rather than a list of names. */
const DENSE = new Set<GroupId>(["keys", "symbols", "function"]);

/** The keyboard on one layer. Click a key to select it; drag to paint a selection. */
function KeymapBoard({
  placed,
  codes,
  base,
  layer,
  names,
  original,
  bindings,
  selected,
  onSelected,
}: {
  /** Where each key is drawn; `code` is what names the key itself. */
  placed: Board;
  codes: Map<string, number>;
  /** The first layer, for keys that fall through to it. */
  base: Map<string, number>;
  layer: number;
  names: string[];
  original: Original | null;
  bindings: Map<string, Binding>;
  selected: Set<string>;
  onSelected: (next: Set<string>) => void;
}) {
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
    <div className="kb km-kb" role="group" aria-label={`Keyboard, ${names[layer]} layer: select keys to change`}>
      <div className="kb-board" style={{ "--units": placed.width, "--rows": placed.rows } as React.CSSProperties}>
        {placed.keys.map((k) => {
          const id = posKey(k);
          const code = codes.get(id) ?? NO;
          const bound = layer === 0 ? bindings.get(id) : undefined;
          const through = code === TRANSPARENT;
          const shown = bound ? bound.code : through ? (base.get(id) ?? NO) : code;
          const label = bound ? codeLabel(bound.code, names) : codeLabel(shown, names);
          const name = bound ? `${keyName(bound.code)} (${bound.badge})` : codeName(code, names);
          const was = original?.get(`${layer}:${id}`);
          const changed = canReset(was, code);
          const on = selected.has(id);
          return (
            <button
              key={id}
              type="button"
              className="kb-key km-key"
              aria-pressed={on}
              aria-label={`${keyName(k.code)} key: ${name}${changed ? ", changed" : ""}`}
              title={`${keyName(k.code)}: ${name}`}
              data-through={through || undefined}
              data-off={code === NO || undefined}
              data-changed={changed || undefined}
              style={{ ...keyStyle(k), "--d": "0%" } as React.CSSProperties}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                painting.current = !on;
                paint(id, !on);
              }}
              onPointerEnter={(e) => {
                if (painting.current !== null && e.buttons & 1) paint(id, painting.current);
              }}
              onClick={(e) => {
                if (e.detail === 0) paint(id, !on);
              }}
            >
              <span className="kb-label">{label}</span>
              {bound && <span className="kb-badge">{bound.badge}</span>}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** What every key does, layer by layer: pick keys, then pick what they do. */
export function KeymapCard({
  definition,
  keymap,
  bindings,
  original,
  busy,
  apply,
}: {
  /** The device's definition id: a VIA keyboard is drawn from VIA's own layout. */
  definition?: string;
  keymap: Cap<"key_map">;
  bindings: Map<string, Binding>;
  original: Original | null;
  busy: boolean;
  apply: Apply;
}) {
  const names = keymap.layers.map((l) => l.name);
  const [layer, setLayer] = useState(0);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [group, setGroup] = useState<GroupId>("keys");
  const [capturing, setCapturing] = useState(false);
  const [mods, setMods] = useState(0x01);
  const [modKey, setModKey] = useState(0x06);

  const codesOf = (i: number) => new Map((keymap.layers[i]?.keys ?? []).map((k) => [posKey(k), k.code]));
  const codes = codesOf(layer);
  const base = codesOf(0);
  const physical = new Map(keymap.layout.map((k) => [posKey(k), k.code]));
  const { board, keys: layoutKeysShown, layout: via } = useKeyboardBoard(definition, keymap);
  const chosen = layoutKeysShown.filter((k) => selected.has(posKey(k)));
  const current = chosen.map((k) => codes.get(posKey(k)) ?? NO);
  const shared = current.length > 0 && current.every((c) => c === current[0]) ? current[0] : null;
  const who = chosen.length === 1 ? keyName(physical.get(posKey(chosen[0])) ?? 0) : `${chosen.length} keys`;
  const none = chosen.length === 0;
  const layerName = names[layer] ?? `Layer ${layer + 1}`;

  const changedHere = layoutKeysShown.filter((k) => {
    const was = original?.get(`${layer}:${posKey(k)}`);
    return canReset(was, codes.get(posKey(k)) ?? NO);
  });
  const resettable = chosen.filter((k) => changedHere.includes(k));
  const hasAdvanced = layer === 0 && chosen.some((k) => advanced(codes.get(posKey(k)) ?? NO));

  const set = (code: number) => {
    if (none) return;
    const keys = chosen.map((k) => ({ row: k.row, col: k.col, code }));
    const before = chosen.map((k, i) => ({ row: k.row, col: k.col, code: current[i] }));
    // Mod-tap, toggle and DKS keys are put back through Advanced keys, not here.
    const undo: CapabilityValue | undefined = before.some((k) => advanced(k.code)) ? undefined : { kind: "key_map", value: { layer, keys: before } };
    apply({ kind: "key_map", value: { layer, keys } }, `${who} on ${layerName}: ${codeName(code, names)}`, undo);
  };

  const reset = (keys: KeyCode[], text: string) => {
    const back = keys.flatMap((k) => {
      const was = original?.get(`${layer}:${posKey(k)}`);
      return was === undefined ? [] : [{ row: k.row, col: k.col, code: was }];
    });
    if (back.length === 0) return;
    const before = back.map((k) => ({ ...k, code: codes.get(posKey(k)) ?? NO }));
    apply({ kind: "key_map", value: { layer, keys: back } }, text, { kind: "key_map", value: { layer, keys: before } });
  };

  // "Press a key": the next key pressed in the app chooses the code. Nothing typed is sent.
  useEffect(() => {
    if (!capturing) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const code = codeFromEvent(e.code);
      setCapturing(false);
      if (code !== null) set(code);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [capturing]);
  useEffect(() => setCapturing(false), [layer, selected]);

  const choices: number[] =
    group === "layers"
      ? layerChoices(names, layer)
      : group === "off"
        ? layer > 0
          ? [TRANSPARENT, NO]
          : [NO]
        : (GROUPS.find((g) => g.id === group)?.codes ?? []);

  return (
    <Card
      title="Keymap"
      wide
      aside={
        names.length > 1 && (
          <div className="segmented segmented-small" role="radiogroup" aria-label="Layer">
            {names.map((n, i) => (
              <button
                key={n}
                type="button"
                role="radio"
                aria-checked={i === layer}
                onClick={() => {
                  setLayer(i);
                }}
              >
                {n}
              </button>
            ))}
          </div>
        )
      }
    >
      <p className="card-note">
        {names.some((n) => /Mac/.test(n))
          ? `Change what any key does. Fn layers work while Fn is held, and Mac layers when the keyboard is in Mac mode. Empty keys on an Fn layer do what they do on ${names[0] ?? "the first layer"}.`
          : `Change what any key does. Other layers work while a key set to switch to them is held. Empty keys on a layer do what they do on ${names[0] ?? "the first layer"}.`}
      </p>

      <div className="kt km">
        <div className="kt-map">
          {board ? (
          <KeymapBoard
            placed={board}
            codes={codes}
            base={base}
            layer={layer}
            names={names}
            original={original}
            bindings={bindings}
            selected={selected}
            onSelected={setSelected}
          />
          ) : (
            <p className="km-loading">Loading this keyboard's layout…</p>
          )}
          {via && <LayoutChoices layout={via} packed={keymap.layout_options} busy={busy} apply={apply} />}
          <div className="kb-tools">
            <p className="kb-legend">
              <span>{layerName}</span>
              {changedHere.length > 0 && (
                <span className="kb-legend-extra">
                  <span className="km-dot" aria-hidden="true" />
                  {changedHere.length === 1 ? "1 key changed" : `${changedHere.length} keys changed`}
                </span>
              )}
            </p>
            <div className="chips" role="group" aria-label="Selection">
              {changedHere.length > 0 && (
                <button
                  type="button"
                  className="chip"
                  disabled={busy}
                  onClick={() => reset(changedHere, `${layerName} is back to how it was`)}
                >
                  Reset layer
                </button>
              )}
              <button type="button" className="chip" disabled={none} onClick={() => setSelected(new Set())}>
                Clear
              </button>
            </div>
          </div>
        </div>

        <div className="kt-side km-side">
          <p className="kt-who" aria-live="polite">
            {none ? "No keys selected" : `${who} on ${layerName}`}
          </p>
          {none ? (
            <p className="kt-prompt">Click a key, or drag across several, then choose what {layer === 0 ? "it does" : `it does on ${layerName}`}.</p>
          ) : (
            <div className="km-editor">
              <p className="km-now">
                <span className="quality-label">Does now</span>
                <span className="km-now-value">{shared === null ? "Mixed" : codeName(shared, names)}</span>
              </p>
              {hasAdvanced && (
                <p className="card-hint">
                  {chosen.length === 1 ? "This key has" : "Some of these keys have"} a mod-tap, toggle or DKS action. Choosing a key here
                  removes it.
                </p>
              )}
              <div className="km-actions">
                <button
                  type="button"
                  className="btn btn-secondary btn-small"
                  aria-pressed={capturing}
                  disabled={busy}
                  onClick={() => setCapturing((c) => !c)}
                >
                  {capturing ? <X size={14} aria-hidden="true" /> : <Keyboard size={14} aria-hidden="true" />}
                  {capturing ? "Cancel" : "Press a key"}
                </button>
                {resettable.length > 0 && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-small"
                    disabled={busy}
                    onClick={() => reset(resettable, `${who} on ${layerName} is back to how it was`)}
                  >
                    <RotateCcw size={14} aria-hidden="true" />
                    Reset
                  </button>
                )}
              </div>
              {capturing && (
                <p className="km-capture" role="status">
                  Press the key {chosen.length === 1 ? "it" : "they"} should type…
                </p>
              )}

              <div className="chips km-groups" role="group" aria-label="Kinds of keys">
                {CHOICE_GROUPS.filter((g) => g.id !== "layers" || names.length > 1).map((g) => (
                  <button key={g.id} type="button" className="chip" aria-pressed={g.id === group} onClick={() => setGroup(g.id)}>
                    {g.title}
                  </button>
                ))}
              </div>

              {group === "shortcut" ? (
                <div className="km-shortcut">
                  <div className="chips" role="group" aria-label="Modifiers">
                    {MODS.map((m) => (
                      <button
                        key={m.bit}
                        type="button"
                        className="chip"
                        aria-pressed={(mods & m.bit) !== 0}
                        onClick={() => setMods((v) => v ^ m.bit)}
                      >
                        {m.label}
                      </button>
                    ))}
                  </div>
                  <div className="km-shortcut-row">
                    <select className="select" aria-label="Key" value={modKey} onChange={(e) => setModKey(Number(e.target.value))}>
                      {PLAIN_KEYS.filter((c) => c < 0xe0).map((c) => (
                        <option key={c} value={c}>
                          {keyName(c)}
                        </option>
                      ))}
                    </select>
                    <button type="button" className="btn btn-primary btn-small" disabled={busy || mods === 0} onClick={() => set(shortcut(mods, modKey))}>
                      Use {mods === 0 ? "shortcut" : codeName(shortcut(mods, modKey))}
                    </button>
                  </div>
                  <p className="card-hint">One key sends the whole shortcut, for example Ctrl+C to copy.</p>
                </div>
              ) : (
                <div
                  className="km-choices"
                  role="radiogroup"
                  aria-label={CHOICE_GROUPS.find((g) => g.id === group)?.title}
                  data-dense={DENSE.has(group) || undefined}
                >
                  {choices.map((c) => (
                    <button
                      key={c}
                      type="button"
                      role="radio"
                      className="km-choice"
                      aria-checked={c === shared}
                      aria-label={codeName(c, names)}
                      disabled={busy}
                      title={codeName(c, names)}
                      onClick={() => set(c)}
                    >
                      {DENSE.has(group) ? codeLabel(c, names) || codeName(c, names) : codeName(c, names)}
                    </button>
                  ))}
                </div>
              )}
              {group === "layers" && (
                <p className="card-hint">Hold works while the key is held; toggle and switch stay until changed again.</p>
              )}
            </div>
          )}
        </div>
      </div>
    </Card>
  );
}


/**
 * A VIA keyboard's layout choices (split backspace, the bottom row and so on): what the keyboard
 * is built as. Changing one only changes how it is drawn here and in VIA, never what keys do.
 */
function LayoutChoices({ layout, packed, busy, apply }: { layout: ViaLayout; packed: number | undefined; busy: boolean; apply: Apply }) {
  const counts = layout.o;
  if (counts.length === 0) return null;
  const choices = layoutChoices(counts, packed);
  const names = layout.n ?? [];
  const pick = (i: number, choice: number, text: string) => {
    const next = choices.map((c, j) => (j === i ? choice : c));
    apply(
      { kind: "layout_options", value: packChoices(counts, next) },
      text,
      { kind: "layout_options", value: packChoices(counts, choices) },
    );
  };
  return (
    <div className="km-layout" role="group" aria-label="How this keyboard is built">
      <span className="quality-label">Built as</span>
      {counts.map((count, i) => {
        const [raw = `Option ${i + 1}`, ...choiceNames] = names[i] ?? [];
        const label = optionName(raw);
        if (choiceNames.length === 0) {
          const on = choices[i] === 1;
          return (
            <label key={i} className="km-layout-item">
              <button
                type="button"
                role="switch"
                className="switch"
                aria-checked={on}
                disabled={busy}
                onClick={() => pick(i, on ? 0 : 1, `${label}: ${on ? "off" : "on"}`)}
              />
              <span>{label}</span>
            </label>
          );
        }
        return (
          <label key={i} className="km-layout-item">
            <span>{label}</span>
            <select
              className="select"
              value={choices[i]}
              disabled={busy}
              onChange={(e) => pick(i, Number(e.target.value), `${label}: ${choiceNames[Number(e.target.value)] ?? e.target.value}`)}
            >
              {Array.from({ length: count }, (_, c) => (
                <option key={c} value={c}>
                  {choiceNames[c] ?? `Choice ${c + 1}`}
                </option>
              ))}
            </select>
          </label>
        );
      })}
    </div>
  );
}
