import { Pencil, Plus, X } from "lucide-react";
import { useState } from "react";
import { Card, type Apply } from "./cards.tsx";
import { POINTS, clickPoint, decode, describe, encode, type Segment } from "./dks.ts";
import { PLAIN_KEYS, isDks, isTapDance, keyLabel, keyName, posKey } from "./keys.ts";
import type { CapabilityState, CapabilityValue, KeyDepth, KeyPos, TapHoldKind } from "./types.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;
type Kind = TapHoldKind | "dks";

/** What a mod-tap, toggle or DKS key shows on the map: the key it mostly types, and a badge. */
export interface Binding {
  code: number;
  badge: string;
}

export function bindingsFrom(tapHold?: Cap<"tap_hold">, dks?: Cap<"dks">): Map<string, Binding> {
  const out = new Map<string, Binding>();
  for (const k of tapHold?.keys ?? []) out.set(posKey(k), { code: k.tap, badge: k.kind === "mod_tap" ? "MT" : "TGL" });
  for (const k of dks?.keys ?? []) out.set(posKey(k), { code: k.actions[0]?.code ?? 0, badge: "DKS" });
  return out;
}

const KIND_NAME: Record<Kind, string> = { mod_tap: "Mod-tap", toggle: "Toggle", dks: "DKS" };
const KIND_HINT: Record<Kind, string> = {
  mod_tap: "Types one key when tapped and holds another when held, like Caps Lock that is Ctrl when held.",
  toggle: "Tapping latches the key on until you tap it again; holding works as normal. Handy for walk or crouch.",
  dks: "Up to four actions on one key, each firing or held at chosen points of the press. For example, W held all the way and Shift tapped when you bottom out.",
};

interface Draft {
  key: KeyPos;
  kind: Kind;
  tap: number;
  hold: number;
  term: number;
  actions: { code: number; segments: Segment[] }[];
}

function KeySelect({ label, value, onChange }: { label: string; value: number; onChange: (code: number) => void }) {
  return (
    <select className="select" aria-label={label} value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {PLAIN_KEYS.map((c) => (
        <option key={c} value={c}>
          {keyName(c)}
        </option>
      ))}
    </select>
  );
}

/** Four DKS points on a track: dots fire, bars hold. Clicking a point cycles it. */
function DksTrack({ segments, onChange, label }: { segments: Segment[]; onChange: (s: Segment[]) => void; label: string }) {
  return (
    <div className="dks-track" role="group" aria-label={`${label}: ${describe(segments)}`}>
      {segments
        .filter((s) => s.to > s.from)
        .map((s) => (
          <span
            key={`bar-${s.from}`}
            className="dks-bar"
            style={{ left: `${((s.from + 0.5) / 4) * 100}%`, width: `${((s.to - s.from) / 4) * 100}%` }}
          />
        ))}
      {POINTS.map((name, p) => {
        const starts = segments.find((s) => s.from === p);
        const ends = segments.some((s) => s.from < p && s.to === p);
        const inside = segments.some((s) => s.from < p && s.to > p);
        return (
          <button
            key={p}
            type="button"
            className="dks-point"
            data-on={starts ? (starts.to > starts.from ? "hold" : "tap") : ends ? "end" : inside ? "through" : undefined}
            aria-label={`${name}: ${starts ? (starts.to > starts.from ? `holds until ${POINTS[starts.to].toLowerCase()}` : "taps") : "nothing"}`}
            title={name}
            onClick={() => onChange(clickPoint(segments, p))}
          >
            <span />
          </button>
        );
      })}
    </div>
  );
}

/** Mod-tap, toggle and DKS keys: what's set, and an inline editor to add or change one. */
export function KeyActionsCard({
  keys,
  tapHold,
  dks,
  bindings,
  busy,
  apply,
}: {
  keys: KeyDepth[];
  tapHold?: Cap<"tap_hold">;
  dks?: Cap<"dks">;
  bindings: Map<string, Binding>;
  busy: boolean;
  apply: Apply;
}) {
  const kinds: Kind[] = [...(tapHold ? (["mod_tap", "toggle"] as const) : []), ...(dks ? (["dks"] as const) : [])];
  const own = (k: KeyPos) => {
    const code = bindings.get(posKey(k))?.code ?? keys.find((x) => x.row === k.row && x.col === k.col)?.code ?? 0;
    return PLAIN_KEYS.includes(code) ? code : PLAIN_KEYS[0];
  };
  const nameOf = (k: KeyPos) => keyName(own(k));
  const [pick, setPick] = useState("");
  const [pickKind, setPickKind] = useState<Kind>(kinds[0] ?? "mod_tap");
  const [draft, setDraft] = useState<Draft | null>(null);

  /** What a key does now, as the value that would put it back. */
  const current = (k: KeyPos): CapabilityValue | undefined => {
    const t = tapHold?.keys.find((x) => x.row === k.row && x.col === k.col);
    if (t) return { kind: "tap_hold", value: { key: k, kind: t.kind, tap: t.tap, hold: t.hold, term: t.term } };
    const d = dks?.keys.find((x) => x.row === k.row && x.col === k.col);
    if (d) return { kind: "dks", value: { key: k, actions: d.actions } };
    return undefined;
  };

  const open = (key: KeyPos, kind: Kind) => {
    const t = tapHold?.keys.find((x) => x.row === key.row && x.col === key.col && x.kind === kind);
    const d = dks?.keys.find((x) => x.row === key.row && x.col === key.col);
    const base = own(key);
    setDraft({
      key,
      kind,
      tap: t?.tap ?? base,
      hold: t && t.hold ? t.hold : 0xe0,
      term: t?.term ?? 200,
      actions:
        kind === "dks" && d
          ? d.actions.map((a) => ({ code: a.code, segments: decode(a.status) }))
          : [{ code: base, segments: [{ from: 0, to: 3 }] }],
    });
  };

  const save = () => {
    if (!draft) return;
    const key = draft.key;
    const name = nameOf(key);
    const undo: CapabilityValue = current(key) ?? { kind: "plain_key", value: { key, code: own(key) } };
    if (draft.kind === "dks") {
      const actions = draft.actions.map((a) => ({ code: a.code, status: encode(a.segments) })).filter((a) => a.status !== 0);
      apply({ kind: "dks", value: { key, actions } }, `${name} now has ${actions.length === 1 ? "a DKS action" : `${actions.length} DKS actions`}`, undo);
    } else {
      const text =
        draft.kind === "mod_tap"
          ? `${name}: tap for ${keyName(draft.tap)}, hold for ${keyName(draft.hold)}`
          : `${name} now toggles ${keyName(draft.tap)}`;
      apply(
        { kind: "tap_hold", value: { key, kind: draft.kind, tap: draft.tap, hold: draft.kind === "toggle" ? 0 : draft.hold, term: draft.term } },
        text,
        undo,
      );
    }
    setDraft(null);
  };

  const remove = (key: KeyPos, restore: number) => {
    const before = current(key);
    apply({ kind: "plain_key", value: { key, code: restore } }, `${keyName(restore)} is a plain key again`, before);
  };

  const entries = [
    ...(tapHold?.keys ?? []).map((k) => ({
      key: { row: k.row, col: k.col },
      kind: k.kind as Kind,
      restore: k.tap,
      summary:
        k.kind === "mod_tap"
          ? `Tap ${keyName(k.tap)}, hold ${keyName(k.hold)} after ${k.term} ms`
          : `Tap to latch ${keyName(k.tap)} on or off; holds normally after ${k.term} ms`,
    })),
    ...(dks?.keys ?? []).map((k) => ({
      key: { row: k.row, col: k.col },
      kind: "dks" as Kind,
      restore: k.actions[0]?.code ?? own(k),
      summary: k.actions.map((a) => `${keyName(a.code)}: ${describe(decode(a.status))}`).join(" · "),
    })),
  ].sort((a, b) => a.key.row - b.key.row || a.key.col - b.key.col);

  const ready =
    draft &&
    (draft.kind !== "dks" || draft.actions.some((a) => a.segments.length > 0));

  return (
    <Card title="Advanced keys" wide>
      <p className="card-note">
        Give a key more than one job. AnyGear reads each one back from the keyboard, so what you see is what it will do.
      </p>

      {entries.length > 0 && (
        <ul className="pairs">
          {entries.map((e) => (
            <li key={posKey(e.key)} className="pair">
              <span className="pair-keys">
                <kbd>{keyLabel(own(e.key)) || nameOf(e.key)}</kbd>
                <span className="badge-mini">{KIND_NAME[e.kind]}</span>
              </span>
              <span className="ka-summary">{e.summary}</span>
              <button type="button" className="icon-only" aria-label={`Change ${nameOf(e.key)}`} title="Change" disabled={busy} onClick={() => open(e.key, e.kind)}>
                <Pencil size={14} />
              </button>
              <button
                type="button"
                className="icon-only"
                aria-label={`Make ${nameOf(e.key)} a plain key again`}
                title="Remove"
                disabled={busy}
                onClick={() => remove(e.key, e.restore)}
              >
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}

      {draft ? (
        <div className="ka-editor">
          <header className="kb-panel-head">
            <h4>
              {KIND_NAME[draft.kind]} on {nameOf(draft.key)}
            </h4>
          </header>
          <p className="card-hint">{KIND_HINT[draft.kind]}</p>

          {draft.kind !== "dks" ? (
            <div className="ka-fields">
              <label className="ka-field">
                <span className="quality-label">{draft.kind === "mod_tap" ? "Tap" : "Key"}</span>
                <KeySelect label={draft.kind === "mod_tap" ? "Key typed when tapped" : "Key that latches"} value={draft.tap} onChange={(tap) => setDraft({ ...draft, tap })} />
              </label>
              {draft.kind === "mod_tap" && (
                <label className="ka-field">
                  <span className="quality-label">Hold</span>
                  <KeySelect label="Key held when held" value={draft.hold} onChange={(hold) => setDraft({ ...draft, hold })} />
                </label>
              )}
              <div className="ka-field ka-term">
                <span className="quality-label">Hold after</span>
                <input
                  className="slider"
                  type="range"
                  min={50}
                  max={1000}
                  step={10}
                  value={draft.term}
                  aria-label="How long a press counts as a tap, in milliseconds"
                  aria-valuetext={`${draft.term} milliseconds`}
                  style={{ "--fill": `${((draft.term - 50) / 950) * 100}%` } as React.CSSProperties}
                  onChange={(e) => setDraft({ ...draft, term: Number(e.target.value) })}
                />
                <span className="mono ka-ms">{draft.term} ms</span>
              </div>
            </div>
          ) : (
            <div className="dks">
              <div className="dks-head" aria-hidden="true">
                <span />
                {POINTS.map((p, i) => (
                  <span key={p}>
                    <b>{"①②③④"[i]}</b> {p}
                  </span>
                ))}
                <span />
              </div>
              {draft.actions.map((a, i) => (
                <div key={i} className="dks-row">
                  <KeySelect
                    label={`Action ${i + 1} key`}
                    value={a.code}
                    onChange={(code) => setDraft({ ...draft, actions: draft.actions.map((x, j) => (j === i ? { ...x, code } : x)) })}
                  />
                  <DksTrack
                    label={`Action ${i + 1}`}
                    segments={a.segments}
                    onChange={(segments) => setDraft({ ...draft, actions: draft.actions.map((x, j) => (j === i ? { ...x, segments } : x)) })}
                  />
                  <button
                    type="button"
                    className="icon-only"
                    aria-label={`Remove action ${i + 1}`}
                    disabled={draft.actions.length === 1}
                    onClick={() => setDraft({ ...draft, actions: draft.actions.filter((_, j) => j !== i) })}
                  >
                    <X size={14} />
                  </button>
                </div>
              ))}
              {draft.actions.length < 4 && (
                <button
                  type="button"
                  className="btn btn-secondary btn-small dks-add"
                  onClick={() => setDraft({ ...draft, actions: [...draft.actions, { code: 0xe1, segments: [{ from: 1, to: 1 }] }] })}
                >
                  <Plus size={14} aria-hidden="true" />
                  Add action
                </button>
              )}
              <p className="card-hint">Click a point to fire there; click it again to hold longer. A dot is a tap, a bar is a hold.</p>
            </div>
          )}

          <div className="ka-actions">
            <button type="button" className="btn btn-primary btn-small" disabled={busy || !ready} onClick={save}>
              Save
            </button>
            <button type="button" className="btn btn-secondary btn-small" onClick={() => setDraft(null)}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        kinds.length > 0 && (
          <form
            className="pair-add"
            onSubmit={(e) => {
              e.preventDefault();
              if (!pick) return;
              const [row, col] = pick.split(":").map(Number);
              open({ row, col }, pickKind);
            }}
          >
            <select className="select" aria-label="Key" value={pick} onChange={(e) => setPick(e.target.value)}>
              <option value="">Key</option>
              {keys.map((k) => (
                <option key={posKey(k)} value={posKey(k)}>
                  {nameOf(k)}
                  {isTapDance(k.code) || isDks(k.code) ? ` (${bindings.get(posKey(k))?.badge ?? ""})` : ""}
                </option>
              ))}
            </select>
            <select className="select" aria-label="What it does" value={pickKind} onChange={(e) => setPickKind(e.target.value as Kind)}>
              {kinds.map((k) => (
                <option key={k} value={k}>
                  {KIND_NAME[k]}
                </option>
              ))}
            </select>
            <button type="submit" className="btn btn-secondary btn-small" disabled={!pick || busy}>
              Set up
            </button>
          </form>
        )
      )}
    </Card>
  );
}
