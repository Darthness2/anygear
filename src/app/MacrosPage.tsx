import { Circle, Plus, Square, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText, macros as callMacros } from "./backend.ts";
import { Card } from "./cards.tsx";
import { BUTTONS, MAX_WAIT, Recorder, TRIGGERS, click, freeTrigger, leftHeld, macroProblem, stepName, triggerName, type Macro, type MacroList, type MacroStep } from "./macros.ts";
import { Toast, type ToastMessage } from "./Toast.tsx";

const blank = (macros: Macro[]): Macro => ({ name: "", trigger: freeTrigger(macros), repeat: "once", steps: [] });

/**
 * Macros: record key presses once and play them from any button. The service catches the
 * macro's key (F13 to F24) and plays it, so it works with this window closed; a device runs a
 * macro by sending that key, which its Buttons or Keymap tab can set.
 */
export function MacrosPage() {
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const toastId = useRef(0);
  const show = (t: Omit<ToastMessage, "id">) => setToast({ ...t, id: ++toastId.current });
  const closeToast = useCallback(() => setToast(null), []);
  const [list, setList] = useState<MacroList | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [editing, setEditing] = useState<{ draft: Macro; was: string | null } | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    callMacros("list")
      .then(setList)
      .catch((e) => setFailed(errorText(e)));
  }, []);

  const all = list?.macros ?? [];

  const save = async () => {
    if (!editing) return;
    setBusy(true);
    try {
      setList(await callMacros("save", { macro: { ...editing.draft, name: editing.draft.name.trim() }, replaces: editing.was }));
      show({ tone: "ok", text: `Saved ${editing.draft.name.trim()}` });
      setEditing(null);
    } catch (e) {
      show({ tone: "fail", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  const remove = async (name: string) => {
    setBusy(true);
    try {
      setList(await callMacros("delete", { name }));
      show({ tone: "ok", text: `${name} is deleted` });
      setEditing(null);
    } catch (e) {
      show({ tone: "fail", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="settings-page macros-page">
      <header className="page-head">
        <h1>Macros</h1>
        <p className="page-sub">
          Record keys once, then play them from a mouse button or a key. Give the button the macro’s key (F13 to F24) on its device’s Buttons or Keymap tab. Macros play with
          AnyGear’s window closed, and what you record stays on this computer.
        </p>
      </header>

      {failed && <p className="macro-problem">{failed}</p>}
      {list?.problem && <p className="macro-problem">{list.problem}</p>}

      {editing ? (
        <MacroEditor
          draft={editing.draft}
          others={all.filter((m) => m.name !== editing.was)}
          busy={busy}
          onChange={(draft) => setEditing({ ...editing, draft })}
          onSave={() => void save()}
          onCancel={() => setEditing(null)}
          onDelete={editing.was ? () => void remove(editing.was!) : undefined}
        />
      ) : (
        <Card
          title="Your macros"
          className="settings-card"
          aside={
            <button type="button" className="btn btn-primary btn-small" disabled={!list} onClick={() => setEditing({ draft: blank(all), was: null })}>
              <Plus size={14} aria-hidden="true" />
              New macro
            </button>
          }
        >
          {all.length === 0 ? (
            <p className="setting-note">No macros yet. Make one, then give a mouse button its key.</p>
          ) : (
            <ul className="macro-list">
              {all.map((m) => (
                <li key={m.name}>
                  <button type="button" className="macro-row" onClick={() => setEditing({ draft: structuredClone(m), was: m.name })}>
                    <span className="macro-name">{m.name}</span>
                    <span className="macro-meta">
                      {m.steps.length} steps{m.repeat === "toggle" ? ", repeats" : ""}
                    </span>
                    <span className="mono macro-key">{m.trigger === null ? "No key" : triggerName(m.trigger)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </Card>
      )}
      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}

function MacroEditor({
  draft,
  others,
  busy,
  onChange,
  onSave,
  onCancel,
  onDelete,
}: {
  draft: Macro;
  others: Macro[];
  busy: boolean;
  onChange: (m: Macro) => void;
  onSave: () => void;
  onCancel: () => void;
  onDelete?: () => void;
}) {
  const [recording, setRecording] = useState(false);
  const [timing, setTiming] = useState(true);
  const recorder = useRef<Recorder | null>(null);
  const base = useRef<MacroStep[]>([]);
  const [, tick] = useState(0);

  useEffect(() => {
    if (!recording) return;
    const handle = (down: boolean) => (e: KeyboardEvent) => {
      if (recorder.current?.key(e.code, down, e.timeStamp, e.repeat)) {
        e.preventDefault();
        e.stopPropagation();
        tick((n) => n + 1);
      }
    };
    const onDown = handle(true);
    const onUp = handle(false);
    window.addEventListener("keydown", onDown, true);
    window.addEventListener("keyup", onUp, true);
    return () => {
      window.removeEventListener("keydown", onDown, true);
      window.removeEventListener("keyup", onUp, true);
    };
  }, [recording]);

  const start = () => {
    recorder.current = new Recorder(timing);
    base.current = draft.steps;
    (document.activeElement as HTMLElement | null)?.blur();
    setRecording(true);
  };
  const stop = () => {
    const steps = recorder.current?.finish() ?? [];
    recorder.current = null;
    setRecording(false);
    onChange({ ...draft, steps: [...base.current, ...steps] });
  };

  const steps = recording ? [...base.current, ...(recorder.current?.steps ?? [])] : draft.steps;
  const setStep = (i: number, s: MacroStep | null) =>
    onChange({ ...draft, steps: s ? draft.steps.map((x, j) => (j === i ? s : x)) : draft.steps.filter((_, j) => j !== i) });
  const problem = draft.name.trim() || draft.steps.length ? macroProblem(draft) : null;
  const held = leftHeld(draft.steps);
  const taken = (t: number) => others.find((m) => m.trigger === t)?.name;

  return (
    <Card title={draft.name.trim() || "New macro"} className="settings-card macro-editor">
      <div className="setting-row">
        <div>
          <p className="setting-title">Name</p>
        </div>
        <input className="input" aria-label="Macro name" value={draft.name} maxLength={40} placeholder="Like Reload and swap" onChange={(e) => onChange({ ...draft, name: e.target.value })} />
      </div>
      <div className="setting-row">
        <div>
          <p className="setting-title">Played by</p>
          <p className="setting-note">A key no keyboard has. Give a mouse button or a key this key on its device’s Buttons or Keymap tab.</p>
        </div>
        <select className="select" aria-label="Played by" value={draft.trigger ?? ""} onChange={(e) => onChange({ ...draft, trigger: e.target.value ? Number(e.target.value) : null })}>
          <option value="">No key yet</option>
          {TRIGGERS.map((t) => (
            <option key={t} value={t}>
              {triggerName(t)}
              {taken(t) ? ` (moves from ${taken(t)})` : ""}
            </option>
          ))}
        </select>
      </div>
      <div className="setting-row">
        <div>
          <p className="setting-title">Pressing it</p>
          <p className="setting-note">Either way, pressing it again while the macro plays stops it.</p>
        </div>
        <div className="segmented segmented-inline" role="radiogroup" aria-label="Pressing it">
          {(["once", "toggle"] as const).map((r) => (
            <button key={r} type="button" role="radio" aria-checked={draft.repeat === r} onClick={() => onChange({ ...draft, repeat: r })}>
              {r === "once" ? "Plays it once" : "Repeats until pressed again"}
            </button>
          ))}
        </div>
      </div>

      <div className="macro-steps">
        <div className="macro-steps-head">
          <p className="setting-title">Steps</p>
          <div className="macro-tools">
            {recording ? (
              <button type="button" className="btn btn-danger btn-small" onClick={stop}>
                <Square size={12} aria-hidden="true" />
                Stop recording
              </button>
            ) : (
              <>
                <label className="macro-timing">
                  <input type="checkbox" checked={timing} onChange={(e) => setTiming(e.target.checked)} />
                  Record waits
                </label>
                <button type="button" className="btn btn-secondary btn-small" onClick={start} disabled={draft.steps.length >= 500}>
                  <Circle size={12} aria-hidden="true" />
                  Record keys
                </button>
                <select
                  className="select"
                  aria-label="Add a click"
                  value=""
                  onChange={(e) => e.target.value && onChange({ ...draft, steps: [...draft.steps, ...click(Number(e.target.value))] })}
                >
                  <option value="">Add a click</option>
                  {BUTTONS.map((b) => (
                    <option key={b.button} value={b.button}>
                      {b.name}
                    </option>
                  ))}
                </select>
                <button type="button" className="btn btn-ghost btn-small" onClick={() => onChange({ ...draft, steps: [...draft.steps, { kind: "wait", ms: 100 }] })}>
                  Add a wait
                </button>
              </>
            )}
          </div>
        </div>
        {recording && <p className="setting-note macro-live">Recording. Type in this window; keys go into the macro, not into anything else.</p>}
        {steps.length === 0 ? (
          <p className="setting-note">No steps yet. Record keys, or add clicks and waits.</p>
        ) : (
          <ol className="macro-step-list">
            {steps.map((s, i) => (
              <li key={i} className="macro-step">
                <span className="mono macro-step-n">{i + 1}</span>
                {s.kind === "wait" && !recording ? (
                  <label className="macro-wait">
                    Wait
                    <input
                      className="input"
                      type="number"
                      min={0}
                      max={MAX_WAIT}
                      step={10}
                      value={s.ms}
                      aria-label={`Wait at step ${i + 1}, in milliseconds`}
                      onChange={(e) => setStep(i, { kind: "wait", ms: Math.max(0, Math.min(MAX_WAIT, Math.round(Number(e.target.value) || 0))) })}
                    />
                    ms
                  </label>
                ) : (
                  <span>{stepName(s)}</span>
                )}
                {!recording && (
                  <button type="button" className="icon-only" aria-label={`Remove step ${i + 1}`} title="Remove" onClick={() => setStep(i, null)}>
                    <X size={14} />
                  </button>
                )}
              </li>
            ))}
          </ol>
        )}
        {held.length > 0 && !recording && <p className="setting-note">Still held at the end: {held.join(", ")}. Playing lets go of them when it finishes.</p>}
      </div>

      {problem && <p className="pm-hint">{problem}</p>}
      <div className="macro-actions">
        {onDelete && (
          <button type="button" className="btn btn-ghost btn-small" disabled={busy || recording} onClick={onDelete}>
            <Trash2 size={14} aria-hidden="true" />
            Delete
          </button>
        )}
        <span className="macro-actions-gap" />
        <button type="button" className="btn btn-ghost btn-small" disabled={recording} onClick={onCancel}>
          Cancel
        </button>
        <button type="button" className="btn btn-primary btn-small" disabled={busy || recording || problem !== null || !draft.name.trim()} onClick={onSave}>
          Save
        </button>
      </div>
    </Card>
  );
}
