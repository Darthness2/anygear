import { Card, type Apply } from "./cards.tsx";
import type { CapabilityState, KeyboardOptions } from "./types.ts";

type Cap<K extends CapabilityState["kind"]> = Extract<CapabilityState, { kind: K }>;

const SLEEP: [number, string][] = [
  [1, "1 min"],
  [3, "3 min"],
  [5, "5 min"],
  [10, "10 min"],
  [30, "30 min"],
  [0, "Never"],
];

const GHOSTING: [number, string][] = [
  [0, "6 keys"],
  [1, "Automatic"],
  [2, "Every key"],
];

function Switch({ label, on, disabled, onChange }: { label: string; on: boolean; disabled: boolean; onChange: (v: boolean) => void }) {
  return (
    <button type="button" role="switch" className="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)}>
      <span />
    </button>
  );
}

function Row({ title, note, children }: { title: string; note: string; children: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div>
        <div className="setting-title">{title}</div>
        <div className="setting-note">{note}</div>
      </div>
      {children}
    </div>
  );
}

/** A keyboard's switches: layout, protection against mistakes, polling rate and sleep. */
export function KeyboardSettingsPanel({
  options,
  polling,
  debounce,
  busy,
  apply,
}: {
  options?: Cap<"keyboard_options">;
  polling?: Cap<"polling_rate">;
  debounce?: Cap<"debounce">;
  busy: boolean;
  apply: Apply;
}) {
  const now: KeyboardOptions | null = options
    ? {
        mac: options.mac,
        swap_wasd: options.swap_wasd,
        win_lock: options.win_lock,
        anti_ghosting: options.anti_ghosting,
        anti_accidental: options.anti_accidental,
        ai_match: options.ai_match,
        sleep: options.sleep,
      }
    : null;
  const set = (patch: Partial<KeyboardOptions>, text: string) =>
    now && apply({ kind: "keyboard_options", value: { ...now, ...patch } }, text, { kind: "keyboard_options", value: now });
  const onOff = (v: boolean) => (v ? "on" : "off");

  return (
    <>
      {now && (
        <Card title="Layout">
          <Row title="Mac layout" note="Option and Command where Alt and Windows are.">
            <Switch label="Mac layout" on={now.mac} disabled={busy} onChange={(v) => set({ mac: v }, `Mac layout ${onOff(v)}`)} />
          </Row>
          <Row title="Swap WASD and arrows" note="The WASD keys and the arrow keys trade places.">
            <Switch label="Swap WASD and arrows" on={now.swap_wasd} disabled={busy} onChange={(v) => set({ swap_wasd: v }, `WASD and arrows ${v ? "swapped" : "back in place"}`)} />
          </Row>
        </Card>
      )}

      {now && (
        <Card title="Avoid mistakes">
          <Row title="Lock the Windows key" note="So it can't drop you out of a game.">
            <Switch label="Lock the Windows key" on={now.win_lock} disabled={busy} onChange={(v) => set({ win_lock: v }, `Windows key ${v ? "locked" : "unlocked"}`)} />
          </Row>
          <Row title="Anti-accidental touch" note="Ignores presses from a shaking desk or switch tolerances, at very shallow actuation.">
            <Switch label="Anti-accidental touch" on={now.anti_accidental} disabled={busy} onChange={(v) => set({ anti_accidental: v }, `Anti-accidental touch ${onOff(v)}`)} />
          </Row>
          <Row title="AI Match" note="Adjusts for small differences between switches automatically.">
            <Switch label="AI Match" on={now.ai_match} disabled={busy} onChange={(v) => set({ ai_match: v }, `AI Match ${onOff(v)}`)} />
          </Row>
          <div className="setting-row setting-stack">
            <div>
              <div className="setting-title">Keys at once</div>
              <div className="setting-note">Automatic suits almost everything. Use 6 keys if a BIOS or console misses presses.</div>
            </div>
            <div className="segmented" role="radiogroup" aria-label="Keys at once">
              {GHOSTING.map(([v, name]) => (
                <button key={v} type="button" role="radio" aria-checked={v === now.anti_ghosting} disabled={busy} onClick={() => v !== now.anti_ghosting && set({ anti_ghosting: v }, `Keys at once: ${name.toLowerCase()}`)}>
                  {name}
                </button>
              ))}
            </div>
          </div>
        </Card>
      )}

      {debounce && (
        <Card title="Typing">
          <Row title="Debounce filter" note="Stops a worn or bouncy switch typing one press twice. Adds a few milliseconds of delay, so leave it off unless keys double.">
            <Switch
              label="Debounce filter"
              on={debounce.enabled}
              disabled={busy}
              onChange={(v) => apply({ kind: "debounce", value: v }, `Debounce filter ${onOff(v)}`, { kind: "debounce", value: debounce.enabled })}
            />
          </Row>
        </Card>
      )}

      {(polling || now) && (
        <Card title="Performance and power" wide>
          {polling && (
            <div className="setting-row setting-stack">
              <div>
                <div className="setting-title">Polling rate</div>
                <div className="setting-note">How often the keyboard reports. Higher is lower latency; the keyboard restarts for a moment to switch.</div>
              </div>
              <div className="segmented" role="radiogroup" aria-label="Polling rate">
                {[...polling.choices].reverse().map((hz) => (
                  <button
                    key={hz}
                    type="button"
                    role="radio"
                    aria-checked={hz === polling.hz}
                    disabled={busy || !polling.changeable}
                    onClick={() => hz !== polling.hz && apply({ kind: "polling_rate", value: hz }, `Polling rate set to ${hz} Hz`, polling.hz === null ? undefined : { kind: "polling_rate", value: polling.hz })}
                  >
                    <span className="mono">{hz >= 1000 ? `${hz / 1000}K` : hz}</span>
                  </button>
                ))}
              </div>
            </div>
          )}
          {now && (
            <div className="setting-row setting-stack">
              <div>
                <div className="setting-title">Lights off after</div>
                <div className="setting-note">How long the keyboard waits, untouched, before its lights go out.</div>
              </div>
              <div className="segmented" role="radiogroup" aria-label="Lights off after">
                {SLEEP.map(([v, name]) => (
                  <button key={v} type="button" role="radio" aria-checked={v === now.sleep} disabled={busy} onClick={() => v !== now.sleep && set({ sleep: v }, v === 0 ? "Lights stay on" : `Lights off after ${name}`)}>
                    {name}
                  </button>
                ))}
              </div>
            </div>
          )}
        </Card>
      )}
    </>
  );
}
