import { Keyboard, Plus, X } from "lucide-react";
import { useEffect, useState } from "react";
import { macros as loadMacros, perAppProfiles } from "./backend.ts";
import { Card, type Apply, unreported } from "./cards.tsx";
import type { Macro } from "./macros.ts";
import { MODS, codeFromEvent } from "./keycodes.ts";
import { PLAIN_KEYS, keyName } from "./keys.ts";
import {
  DPI_ACTIONS,
  MEDIA_KEYS,
  MOUSE_ACTIONS,
  actionAllowed,
  actionName,
  keepsLeftClick,
  modifierBit,
  removeStage,
  sameAction,
  snapDpi,
  stagesValid,
  type Stages,
} from "./mouseActions.ts";
import { nearest } from "./scale.ts";
import type { ButtonAction, CapabilityState } from "./types.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

const TURNED_ON = "Onboard memory on: the mouse uses its saved settings";

/** Says that the saved profile isn't in use while onboard memory is off, and offers to turn it on. */
function OffNote({ what, busy, apply }: { what: string; busy: boolean; apply: Apply }) {
  return (
    <div className="mb-off">
      <p>Onboard memory is off, so the mouse doesn’t use these {what} now. They’re kept in the mouse for when it’s on.</p>
      <button
        type="button"
        className="btn btn-secondary btn-small"
        disabled={busy}
        onClick={() => apply({ kind: "onboard_memory", value: true }, TURNED_ON, { kind: "onboard_memory", value: false })}
      >
        Turn on onboard memory
      </button>
    </div>
  );
}

/**
 * The DPI steps saved in the mouse. Edited as a draft and written with "Save to mouse", since
 * every save rewrites the mouse's memory.
 */
export function DpiStagesCard({
  cap,
  current,
  onboard,
  shift = true,
  busy,
  apply,
}: {
  cap: Cap<"dpi_stages">;
  /** The DPI the mouse is at now, to mark its step. */
  current: number | null;
  /** Logitech: the steps live in onboard memory and only count while it's on. */
  onboard: boolean;
  /** Whether the mouse has a shift step (Razer and Glorious mice don't). */
  shift?: boolean;
  busy: boolean;
  apply: Apply;
}) {
  const unset = cap.stages.length === 0;
  const snap = (v: number) => (cap.choices?.length ? nearest(v, cap.choices) : snapDpi(v, cap.min, cap.max, cap.step));
  // Steps the mouse can't report start as two everyday ones, to be saved or changed.
  const saved: Stages = unset ? { stages: [snap(800), snap(1600)], default: 0, shift: 0 } : { stages: cap.stages, default: cap.default, shift: cap.shift };
  const [draft, setDraft] = useState<Stages>(saved);
  const [typing, setTyping] = useState<Record<number, string>>({});
  const key = JSON.stringify(saved);
  useEffect(() => {
    setDraft(saved);
    setTyping({});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const changed = JSON.stringify(draft) !== key;
  const valid = stagesValid(draft, cap.min, cap.max, cap.step) && draft.stages.every((s) => snap(s) === s);
  const nowAt = onboard && current !== null ? draft.stages.indexOf(current) : -1;

  const setStage = (i: number, text: string) => {
    setTyping((t) => ({ ...t, [i]: text }));
    const n = Number(text);
    if (text !== "" && Number.isFinite(n)) setDraft((d) => ({ ...d, stages: d.stages.map((s, j) => (j === i ? n : s)) }));
  };
  const settle = (i: number) => {
    setTyping((t) => {
      const { [i]: _, ...rest } = t;
      return rest;
    });
    setDraft((d) => ({ ...d, stages: d.stages.map((s, j) => (j === i ? snap(s) : s)) }));
  };
  const add = () =>
    setDraft((d) => {
      const last = d.stages[d.stages.length - 1] ?? 800;
      return { ...d, stages: [...d.stages, snap(Math.min(cap.max, last * 2))] };
    });
  const save = () => {
    const next = { ...draft, stages: draft.stages.map(snap) };
    apply({ kind: "dpi_stages", value: next }, "DPI steps saved to the mouse", unset ? undefined : { kind: "dpi_stages", value: saved });
  };

  return (
    <Card title="DPI steps" wide>
      <p className="card-note">
        {cap.fixed
          ? cap.stages.length === 1
            ? "The mouse has one step on, so it always uses this one."
            : `The mouse switches between these ${cap.stages.length === 2 ? "two" : cap.stages.length} with its DPI button.`
          : shift
            ? "The mouse moves through these with a DPI button, starting at the one marked Start. Shift is the sensitivity while a DPI shift button is held. Give one of your buttons a DPI action on the Buttons tab."
            : "The mouse moves through these with its DPI button. Start is the step it uses now."}
      </p>
      {!onboard && <OffNote what="steps" busy={busy} apply={apply} />}

      <div className="ds-table" role="group" aria-label="DPI steps">
        <div className="ds-row ds-head" data-no-shift={!shift || undefined} data-fixed={cap.fixed || undefined} aria-hidden="true">
          <span>Step</span>
          <span>DPI</span>
          {!cap.fixed && <span>Start</span>}
          {shift && <span>Shift</span>}
          <span />
        </div>
        {draft.stages.map((dpi, i) => (
          <div className="ds-row" key={i} data-now={i === nowAt || undefined} data-no-shift={!shift || undefined} data-fixed={cap.fixed || undefined}>
            <span className="ds-index mono">{i + 1}</span>
            <span className="ds-value">
              <input
                className="input mono"
                type="number"
                inputMode="numeric"
                min={cap.min}
                max={cap.max}
                step={cap.step}
                aria-label={`Step ${i + 1} DPI`}
                value={typing[i] ?? String(dpi)}
                disabled={busy}
                onChange={(e) => setStage(i, e.target.value)}
                onBlur={() => settle(i)}
                onKeyDown={(e) => e.key === "Enter" && settle(i)}
              />
              {i === nowAt && <span className="ds-now">Now</span>}
            </span>
            {!cap.fixed && (
              <input
                type="radio"
                name="ds-start"
                className="ds-radio"
                aria-label={`Start at step ${i + 1}`}
                checked={draft.default === i}
                disabled={busy}
                onChange={() => setDraft((d) => ({ ...d, default: i }))}
              />
            )}
            {shift && (
              <input
                type="radio"
                name="ds-shift"
                className="ds-radio"
                aria-label={`Shift to step ${i + 1}`}
                checked={draft.shift === i}
                disabled={busy}
                onChange={() => setDraft((d) => ({ ...d, shift: i }))}
              />
            )}
            {!cap.fixed && (
              <button
                type="button"
                className="btn btn-ghost btn-small icon-only"
                aria-label={`Remove step ${i + 1}`}
                title="Remove this step"
                disabled={busy || draft.stages.length <= 1}
                onClick={() => setDraft((d) => removeStage(d, i))}
              >
                <X size={14} aria-hidden="true" />
              </button>
            )}
          </div>
        ))}
      </div>

      <div className="ds-foot">
        {!cap.fixed && (
          <button type="button" className="btn btn-ghost btn-small" disabled={busy || draft.stages.length >= 5} onClick={add}>
            <Plus size={14} aria-hidden="true" />
            Add a step
          </button>
        )}
        <span className="ds-range mono">
          {cap.choices?.length ? cap.choices.join(", ") : `${cap.min} to ${cap.max}, in steps of ${cap.step}`}
        </span>
        <span className="ds-save">
          {changed && (
            <button type="button" className="btn btn-ghost btn-small" disabled={busy} onClick={() => setDraft(saved)}>
              Undo changes
            </button>
          )}
          <button type="button" className="btn btn-primary btn-small" disabled={busy || (!changed && !unset) || !valid} onClick={save}>
            Save to mouse
          </button>
        </span>
      </div>
      {unset && <p className="card-hint">{unreported("mouse")} The steps above are a suggestion until you save them.</p>}
    </Card>
  );
}

/** Where each named button is on the drawing. Buttons with other names are only in the list. */
const ZONES: Record<string, { d: string; rect?: false } | { rect: true; x: number; y: number; w: number; h: number }> = {
  Left: { d: "M57.5 9.5C34 11.5 19.5 38 18 69.5c13 4 26 5.6 39.5 6Z" },
  Right: { d: "M62.5 9.5C86 11.5 100.5 38 102 69.5c-13 4-26 5.6-39.5 6Z" },
  Middle: { rect: true, x: 54, y: 21, w: 12, h: 30 },
  Forward: { rect: true, x: 10, y: 74, w: 7, h: 20 },
  Back: { rect: true, x: 10, y: 97, w: 7, h: 20 },
};

/** The mouse from above; click a button to pick it. The list beside it does the same for keyboards and screen readers. */
function MouseMap({ names, selected, onPick }: { names: string[]; selected: number; onPick: (i: number) => void }) {
  return (
    <svg className="mb-map" viewBox="0 0 120 180" aria-hidden="true">
      <path className="mb-body" d="M60 6C29 6 15 38 15 78v40c0 34 19 56 45 56s45-22 45-56V78C105 38 91 6 60 6Z" />
      {names.map((name, i) => {
        const z = ZONES[name];
        if (!z) return null;
        const props = {
          className: "mb-zone",
          "data-selected": i === selected || undefined,
          onClick: () => onPick(i),
        };
        return z.rect ? <rect key={name} {...props} x={z.x} y={z.y} width={z.w} height={z.h} rx={Math.min(z.w, z.h) / 2} /> : <path key={name} {...props} d={z.d} />;
      })}
    </svg>
  );
}

type Group = "mouse" | "keyboard" | "macro" | "media" | "dpi" | "off";
const ALL_GROUPS: { id: Group; title: string }[] = [
  { id: "mouse", title: "Mouse" },
  { id: "keyboard", title: "Keyboard" },
  { id: "macro", title: "Macro" },
  { id: "media", title: "Media" },
  { id: "dpi", title: "DPI" },
  { id: "off", title: "Off" },
];
// Macros need the desktop app's service to play them.
const GROUPS = ALL_GROUPS.filter((g) => g.id !== "macro" || perAppProfiles);

/** The macro a button plays: a key action sending a macro's trigger key, with no modifiers. */
const macroOf = (a: ButtonAction, macros: Macro[]): Macro | undefined =>
  a.kind === "key" && a.modifiers === 0 ? macros.find((m) => m.trigger === a.key) : undefined;

const groupOf = (a: ButtonAction, macros: Macro[]): Group =>
  macroOf(a, macros) ? "macro" : a.kind === "key" ? "keyboard" : a.kind === "other" ? "mouse" : a.kind;

/** What each mouse button does, saved in the mouse. */
export function ButtonsCard({ cap, onboard, busy, apply }: { cap: Cap<"mouse_buttons">; onboard: boolean; busy: boolean; apply: Apply }) {
  const [selected, setSelected] = useState(0);
  const button = cap.buttons[selected] ?? cap.buttons[0];
  const [macroList, setMacroList] = useState<Macro[]>([]);
  const [group, setGroup] = useState<Group>(groupOf(button.action, []));
  const named = (a: ButtonAction) => {
    const m = macroOf(a, macroList);
    return m ? `Macro: ${m.name}` : actionName(a);
  };

  useEffect(() => {
    if (!perAppProfiles) return;
    let live = true;
    loadMacros("list")
      .then((l) => {
        if (!live) return;
        setMacroList(l.macros);
        setGroup((g) => (g === "keyboard" ? groupOf(button.action, l.macros) : g));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const [capturing, setCapturing] = useState(false);
  const [mods, setMods] = useState(0x01);
  const [key, setKey] = useState(0x06);

  useEffect(() => {
    setGroup(groupOf(cap.buttons[selected]?.action ?? { kind: "off" }, macroList));
    setCapturing(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected]);

  const set = (action: ButtonAction) => {
    if (sameAction(action, button.action) || !actionAllowed(action) || !keepsLeftClick(cap.buttons, selected, action)) return;
    const undo = button.action.kind === "other" ? undefined : { kind: "mouse_button" as const, value: { button: selected, action: button.action } };
    apply({ kind: "mouse_button", value: { button: selected, action } }, `${button.name} button: ${named(action)}`, undo);
  };
  const lastLeft = !keepsLeftClick(cap.buttons, selected, { kind: "off" });

  // "Press a key": the next key pressed in the app, with the modifiers held, chooses the key.
  // A modifier pressed and let go on its own chooses that modifier. Nothing typed is sent.
  useEffect(() => {
    if (!capturing) return;
    let held = 0;
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const code = codeFromEvent(e.code);
      if (code === null) return;
      const bit = modifierBit(code);
      if (bit) {
        held |= bit;
        return;
      }
      setCapturing(false);
      // Modifiers seen going down say which side; the event's flags cover any pressed before listening.
      const flags = (e.ctrlKey ? 0x01 : 0) | (e.shiftKey ? 0x02 : 0) | (e.altKey ? 0x04 : 0) | (e.metaKey ? 0x08 : 0);
      if (code >= 0x04 && code <= 0xa4) set({ kind: "key", modifiers: held || flags, key: code });
    };
    const up = (e: KeyboardEvent) => {
      const code = codeFromEvent(e.code);
      if (code === null || !modifierBit(code) || !held) return;
      e.preventDefault();
      setCapturing(false);
      set({ kind: "key", modifiers: held, key: 0 });
    };
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [capturing, selected]);

  const choice = (action: ButtonAction, name: string) => {
    const blocked = !keepsLeftClick(cap.buttons, selected, action);
    return (
      <button
        key={name}
        type="button"
        role="radio"
        className="km-choice"
        aria-checked={sameAction(action, button.action)}
        disabled={busy || blocked}
        title={blocked ? "One button has to stay the left click" : name}
        onClick={() => set(action)}
      >
        {name}
      </button>
    );
  };

  return (
    <Card title="Buttons" wide>
      <p className="card-note">
        Choose what each button does. It’s saved in the mouse, so it works on any computer, even without AnyGear.
      </p>
      {!onboard && <OffNote what="buttons" busy={busy} apply={apply} />}

      <div className="kt mb">
        <div className="mb-left">
          <MouseMap names={cap.buttons.map((b) => b.name)} selected={selected} onPick={setSelected} />
          <div className="mb-list" role="radiogroup" aria-label="Button">
            {cap.buttons.map((b, i) => (
              <button key={b.name} type="button" role="radio" className="mb-row" aria-checked={i === selected} onClick={() => setSelected(i)}>
                <span className="mb-name">{b.name}</span>
                <span className="mb-does">{named(b.action)}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="kt-side">
          <p className="kt-who" aria-live="polite">
            {button.name} button
          </p>
          <div className="km-editor">
            <p className="km-now">
              <span className="quality-label">Does now</span>
              <span className="km-now-value">{named(button.action)}</span>
            </p>
            {lastLeft && <p className="card-hint">This is the only left click, so it can’t be changed until another button clicks left.</p>}

            <div className="chips km-groups" role="group" aria-label="Kinds of actions">
              {GROUPS.map((g) => (
                <button key={g.id} type="button" className="chip" aria-pressed={g.id === group} onClick={() => setGroup(g.id)}>
                  {g.title}
                </button>
              ))}
            </div>

            {group === "keyboard" ? (
              <div className="km-shortcut">
                <button
                  type="button"
                  className="btn btn-secondary btn-small"
                  aria-pressed={capturing}
                  disabled={busy || lastLeft}
                  onClick={() => setCapturing((c) => !c)}
                >
                  {capturing ? <X size={14} aria-hidden="true" /> : <Keyboard size={14} aria-hidden="true" />}
                  {capturing ? "Cancel" : "Press a key"}
                </button>
                {capturing && (
                  <p className="km-capture" role="status">
                    Press the key or shortcut it should send…
                  </p>
                )}
                <div className="chips" role="group" aria-label="Modifiers">
                  {MODS.map((m) => (
                    <button key={m.bit} type="button" className="chip" aria-pressed={(mods & m.bit) !== 0} onClick={() => setMods((v) => v ^ m.bit)}>
                      {m.label}
                    </button>
                  ))}
                </div>
                <div className="km-shortcut-row">
                  <select className="select" aria-label="Key" value={key} onChange={(e) => setKey(Number(e.target.value))}>
                    <option value={0}>No key, only the modifiers</option>
                    {PLAIN_KEYS.filter((c) => c < 0xe0).map((c) => (
                      <option key={c} value={c}>
                        {keyName(c)}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    className="btn btn-primary btn-small"
                    disabled={busy || lastLeft || (key === 0 && mods === 0)}
                    onClick={() => set({ kind: "key", modifiers: mods, key })}
                  >
                    Use {key === 0 && mods === 0 ? "key" : actionName({ kind: "key", modifiers: mods, key })}
                  </button>
                </div>
                <p className="card-hint">A button can send one key or a whole shortcut, for example Ctrl+C to copy.</p>
              </div>
            ) : (
              <div className="km-choices" role="radiogroup" aria-label={GROUPS.find((g) => g.id === group)?.title}>
                {group === "mouse" && MOUSE_ACTIONS.map((m) => choice({ kind: "mouse", button: m.button }, m.name))}
                {group === "media" && MEDIA_KEYS.map((m) => choice({ kind: "media", usage: m.usage }, m.name))}
                {group === "dpi" && DPI_ACTIONS.map((d) => choice({ kind: "dpi", action: d.action }, d.name))}
                {group === "off" && choice({ kind: "off" }, "Nothing")}
                {group === "macro" && macroList.filter((m) => m.trigger !== null).map((m) => choice({ kind: "key", modifiers: 0, key: m.trigger! }, m.name))}
              </div>
            )}
            {group === "macro" && (
              <p className="card-hint">
                {macroList.some((m) => m.trigger !== null)
                  ? "The button sends the macro’s key (F13 to F24) and AnyGear plays the macro, so it needs AnyGear running on this computer."
                  : "No macros yet. Make one on the Macros page in the sidebar, then pick it here."}
              </p>
            )}
            {group === "dpi" && <p className="card-hint">The steps themselves are on the Sensitivity tab.</p>}
            {button.action.kind === "other" && (
              <p className="card-hint">This button does something AnyGear doesn’t change, such as a macro. Choosing something here replaces it.</p>
            )}
          </div>
        </div>
      </div>
    </Card>
  );
}
