import { useCallback, useEffect, useState } from "react";
import { deviceControls, deviceSet, errorText } from "./backend.ts";
import type { CapabilityState, CapabilityValue, Device, DeviceControls } from "./types.ts";

/** Battery and similar values change slowly; refresh the panel on this interval. */
const REFRESH_MS = 5000;
const DPI_PRESETS = [400, 800, 1600, 3200];
/** Common lock-to-lock angles: F1 and karting, GT, rally and drift, road cars and trucks. */
const RANGE_PRESETS = [270, 360, 540, 900];
const UNREPORTED = "The wheel doesn’t report this setting, so AnyGear shows the last value it set.";

type Load =
  | { state: "loading" }
  | { state: "ready"; controls: DeviceControls | null }
  | { state: "error"; message: string };

type Notice = { tone: "ok" | "fail"; text: string } | null;

/** The Settings panel for one device. Remount it (with a key) when the device changes. */
export function Settings({ device, onControls }: { device: Device; onControls: (c: DeviceControls | null) => void }) {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<Notice>(null);

  const refresh = useCallback(async () => {
    try {
      const controls = await deviceControls(device);
      setLoad({ state: "ready", controls });
      onControls(controls);
    } catch (error) {
      setLoad({ state: "error", message: errorText(error) });
    }
  }, [device, onControls]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const apply = async (value: CapabilityValue) => {
    setBusy(true);
    setNotice(null);
    try {
      const controls = await deviceSet(device, value);
      setLoad({ state: "ready", controls });
      setNotice({ tone: "ok", text: "Applied" });
    } catch (error) {
      setNotice({ tone: "fail", text: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="panel section" aria-labelledby="settings-title">
      <div className="section-head">
        <h2 id="settings-title">Settings</h2>
        {load.state === "ready" && load.controls?.experimental && (
          <span className="badge">
            <span className="status-dot" data-state="warn" />
            Experimental support
          </span>
        )}
      </div>

      {load.state === "loading" && <p className="quiet">Reading settings…</p>}

      {load.state === "error" && (
        <p className="quiet" role="alert">
          {load.message}
        </p>
      )}

      {load.state === "ready" && load.controls === null && (
        <p className="quiet">
          AnyGear can see this device but can’t change its settings yet. Support is being
          added one device family at a time.
        </p>
      )}

      {load.state === "ready" && load.controls?.state.status === "not_responding" && (
        <div className="asleep">
          <p>
            <strong>{load.controls.name}</strong> isn’t responding. It may be asleep or
            switched off. Move it or switch it on, and its settings will appear here.
          </p>
          <button type="button" className="btn btn-secondary" onClick={() => void refresh()}>
            Check again
          </button>
        </div>
      )}

      {load.state === "ready" && load.controls?.state.status === "ready" && (
        <div className="controls" aria-busy={busy}>
          {load.controls.state.capabilities.map((cap) => (
            <Control key={cap.kind} cap={cap} busy={busy} onApply={apply} />
          ))}
          {notice && (
            <p className={`notice-line ${notice.tone}`} role="status">
              {notice.tone === "ok" && <span className="status-dot" data-state="ok" />}
              {notice.text}
            </p>
          )}
        </div>
      )}
    </section>
  );
}

function Control({
  cap,
  busy,
  onApply,
}: {
  cap: CapabilityState;
  busy: boolean;
  onApply: (v: CapabilityValue) => void;
}) {
  switch (cap.kind) {
    case "battery":
      return (
        <div className="control">
          <div className="control-row">
            <span className="control-name">Battery</span>
            <span className="mono control-value">
              {cap.percent === null ? "Unknown" : `${cap.percent}%`}
              {cap.charging && <span className="control-sub"> Charging</span>}
            </span>
          </div>
          {cap.percent !== null && (
            <div className="meter" role="meter" aria-valuenow={cap.percent} aria-valuemin={0} aria-valuemax={100} aria-label="Battery">
              <span style={{ width: `${cap.percent}%` }} data-low={cap.percent <= 15 || undefined} />
            </div>
          )}
        </div>
      );
    case "dpi":
      return <DpiControl cap={cap} busy={busy} onApply={onApply} />;
    case "polling_rate":
      return (
        <div className="control">
          <div className="control-row">
            <span className="control-name">Polling rate</span>
            <span className="mono control-value">{cap.hz} Hz</span>
          </div>
          <div className="segmented" role="radiogroup" aria-label="Polling rate">
            {cap.choices.map((hz) => (
              <button
                key={hz}
                type="button"
                role="radio"
                aria-checked={hz === cap.hz}
                disabled={busy || !cap.changeable}
                onClick={() => hz !== cap.hz && onApply({ kind: "polling_rate", value: hz })}
              >
                <span className="mono">{hz}</span>
              </button>
            ))}
          </div>
          {!cap.changeable && <LockedNote />}
        </div>
      );
    case "wheel_range":
      return (
        <StepControl
          id="wheel-range"
          label="Rotation range"
          current={cap.degrees}
          min={cap.min}
          max={cap.max}
          step={10}
          presets={RANGE_PRESETS.filter((p) => p >= cap.min && p <= cap.max)}
          format={(v) => `${v}°`}
          fallback={900}
          busy={busy}
          onCommit={(v) => onApply({ kind: "wheel_range", value: v })}
        />
      );
    case "wheel_centering":
      return (
        <StepControl
          id="wheel-centering"
          label="Centring spring"
          current={cap.percent}
          min={0}
          max={100}
          step={5}
          presets={[0, 25, 50, 100]}
          format={(v) => (v === 0 ? "Off" : `${v}%`)}
          fallback={0}
          busy={busy}
          onCommit={(v) => onApply({ kind: "wheel_centering", value: v })}
          help="Pulls the wheel back to the middle when you let go. Most games set their own force feedback and work best with this off."
        />
      );
    case "onboard_memory":
      return (
        <div className="control">
          <div className="control-row">
            <span className="control-name">Onboard memory</span>
            <button
              type="button"
              role="switch"
              className="switch"
              aria-checked={cap.enabled}
              aria-label="Onboard memory"
              disabled={busy}
              onClick={() => onApply({ kind: "onboard_memory", value: !cap.enabled })}
            >
              <span />
            </button>
          </div>
          <p className="control-help">
            {cap.enabled
              ? "On: the device uses the settings saved inside it, for example by G HUB. Turn it off to let AnyGear change DPI and polling rate."
              : "Off: AnyGear controls DPI and polling rate. Turn it on to go back to the settings saved inside the device."}
          </p>
        </div>
      );
  }
}

function LockedNote() {
  return <p className="control-help">Set by onboard memory. Turn onboard memory off to change it.</p>;
}

function DpiControl({
  cap,
  busy,
  onApply,
}: {
  cap: Extract<CapabilityState, { kind: "dpi" }>;
  busy: boolean;
  onApply: (v: CapabilityValue) => void;
}) {
  const currentIndex = Math.max(0, cap.choices.indexOf(cap.value));
  const [index, setIndex] = useState(currentIndex);
  // Follow the device when it changes elsewhere, unless the person is mid-edit.
  const [editing, setEditing] = useState(false);
  useEffect(() => {
    if (!editing) setIndex(currentIndex);
  }, [currentIndex, editing]);

  const chosen = cap.choices[index] ?? cap.value;
  const presets = DPI_PRESETS.filter((p) => cap.choices.includes(p));
  const disabled = busy || !cap.changeable;

  const commit = (value: number) => {
    setEditing(false);
    if (value !== cap.value) onApply({ kind: "dpi", value });
  };

  return (
    <div className="control">
      <div className="control-row">
        <label className="control-name" htmlFor="dpi-slider">
          DPI
        </label>
        <span className="mono control-value">{chosen}</span>
      </div>
      <input
        id="dpi-slider"
        className="slider"
        type="range"
        min={0}
        max={cap.choices.length - 1}
        step={1}
        value={index}
        disabled={disabled}
        aria-valuetext={`${chosen} DPI`}
        onChange={(e) => {
          setEditing(true);
          setIndex(Number(e.target.value));
        }}
      />
      <div className="control-row">
        <div className="presets">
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
        {editing && chosen !== cap.value && (
          <div className="presets">
            <button type="button" className="btn btn-secondary" onClick={() => { setEditing(false); setIndex(currentIndex); }}>
              Cancel
            </button>
            <button type="button" className="btn btn-primary" disabled={disabled} onClick={() => commit(chosen)}>
              Apply
            </button>
          </div>
        )}
      </div>
      {!cap.changeable && <LockedNote />}
    </div>
  );
}

/** A slider with presets and Apply, for values the device may not report (shown as “Not set”). */
function StepControl({
  id,
  label,
  current,
  min,
  max,
  step,
  presets,
  format,
  fallback,
  busy,
  onCommit,
  help,
}: {
  id: string;
  label: string;
  current: number | null;
  min: number;
  max: number;
  step: number;
  presets: number[];
  format: (v: number) => string;
  fallback: number;
  busy: boolean;
  onCommit: (v: number) => void;
  help?: string;
}) {
  const [value, setValue] = useState(current ?? fallback);
  const [editing, setEditing] = useState(false);
  useEffect(() => {
    if (!editing) setValue(current ?? fallback);
  }, [current, fallback, editing]);

  const commit = (v: number) => {
    setEditing(false);
    if (v !== current) onCommit(v);
  };

  return (
    <div className="control">
      <div className="control-row">
        <label className="control-name" htmlFor={id}>
          {label}
        </label>
        <span className="mono control-value">
          {editing || current !== null ? format(value) : <span className="control-unset">Not set</span>}
        </span>
      </div>
      <input
        id={id}
        className="slider"
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={busy}
        aria-valuetext={format(value)}
        onChange={(e) => {
          setEditing(true);
          setValue(Number(e.target.value));
        }}
      />
      <div className="control-row">
        <div className="presets">
          {presets.map((p) => (
            <button
              key={p}
              type="button"
              className="chip mono"
              aria-pressed={p === current}
              disabled={busy}
              onClick={() => commit(p)}
            >
              {format(p)}
            </button>
          ))}
        </div>
        {editing && value !== current && (
          <div className="presets">
            <button type="button" className="btn btn-secondary" onClick={() => { setEditing(false); setValue(current ?? fallback); }}>
              Cancel
            </button>
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => commit(value)}>
              Apply
            </button>
          </div>
        )}
      </div>
      {help && <p className="control-help">{help}</p>}
      {current === null && <p className="control-help">{UNREPORTED}</p>}
    </div>
  );
}
