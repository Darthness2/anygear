import { useCallback, useEffect, useState } from "react";
import { osName } from "../web/links.ts";
import { audioEqualizer, errorText } from "./backend.ts";
import { Card } from "./cards.tsx";
import { curvePath, EQ_PRESETS, presetFor } from "./eqPresets.ts";
import { openExternal } from "./report.ts";
import type { AudioDevice, AudioEqualizer } from "./types.ts";

export const EQUALIZER_APO = "https://sourceforge.net/projects/equalizerapo/";

/** "125 Hz", "2 kHz". */
export function hzLabel(hz: number): string {
  return hz >= 1000 ? `${Number((hz / 1000).toFixed(1))} kHz` : `${hz} Hz`;
}

/** Presets, then one upright slider per band with the curve drawn behind them. */
export function EqBands({
  hz,
  gains,
  min,
  max,
  disabled,
  dimmed,
  unset,
  onSet,
}: {
  hz: number[];
  /** What is set now. Dragging only changes the picture; letting go calls `onSet`. */
  gains: number[];
  min: number;
  max: number;
  disabled: boolean;
  /** Set but switched off. */
  dimmed?: boolean;
  /** The device can't say what it is set to, so no preset is shown as chosen. */
  unset?: boolean;
  onSet: (gains: number[], done: string) => void;
}) {
  const key = gains.join(",");
  const [draft, setDraft] = useState(gains);
  useEffect(() => setDraft(key.split(",").map(Number)), [key]);
  const release = (i: number) => {
    if (unset || draft.join(",") !== key) onSet(draft, `${hzLabel(hz[i])} set to ${draft[i]} dB`);
  };
  return (
    <>
      <div className="chips" role="group" aria-label="Presets">
        {EQ_PRESETS.map((p) => {
          const wanted = presetFor(p.gains, hz, min, max);
          const chosen = !unset && !dimmed && wanted.join(",") === draft.join(",");
          return (
            <button
              key={p.name}
              type="button"
              className="chip"
              aria-pressed={chosen}
              disabled={disabled}
              onClick={() => {
                if (chosen) return;
                setDraft(wanted);
                onSet(wanted, `Equaliser set to ${p.name.toLowerCase()}`);
              }}
            >
              {p.name}
            </button>
          );
        })}
      </div>
      <div className="eq-scroll">
        <div className="eq-stage" data-dimmed={dimmed || undefined} style={{ minWidth: hz.length * 44 }}>
          <svg className="eq-curve" viewBox={`0 0 ${hz.length} 100`} preserveAspectRatio="none" aria-hidden="true">
            <line x1="0" x2={hz.length} y1={(max / (max - min)) * 100} y2={(max / (max - min)) * 100} />
            <path d={curvePath(draft, min, max)} />
          </svg>
          <div className="eq" role="group" aria-label="Equaliser bands">
            {hz.map((band, i) => (
              <label key={band} className="eq-band">
                <span className="mono eq-db">{draft[i] > 0 ? `+${draft[i]}` : draft[i]}</span>
                <input
                  className="slider eq-slider"
                  type="range"
                  min={min}
                  max={max}
                  value={draft[i]}
                  disabled={disabled}
                  aria-label={hzLabel(band)}
                  aria-valuetext={`${draft[i]} dB`}
                  onChange={(e) => setDraft(draft.map((g, j) => (j === i ? Number(e.target.value) : g)))}
                  onPointerUp={() => release(i)}
                  onKeyUp={() => release(i)}
                />
                <span className="mono eq-hz">{hzLabel(band)}</span>
              </label>
            ))}
          </div>
        </div>
      </div>
    </>
  );
}

const onWindows = () => osName(navigator.userAgent) === "Windows";

/** The equaliser the computer runs for one sound output, whatever the device. */
export function OutputEqualizerCard({
  device,
  notify,
}: {
  device: AudioDevice;
  notify: (t: { tone: "ok" | "fail"; text: string; undo?: () => void }) => void;
}) {
  const [eq, setEq] = useState<AudioEqualizer | null>(null);
  const [busy, setBusy] = useState(false);

  // Read again when the window comes back: Equalizer APO may have been installed meanwhile.
  useEffect(() => {
    let current = true;
    const read = () =>
      audioEqualizer(device.id)
        .then((e) => current && setEq(e))
        .catch(() => current && setEq(null));
    void read();
    window.addEventListener("focus", read);
    return () => {
      current = false;
      window.removeEventListener("focus", read);
    };
  }, [device.id]);

  const change = useCallback(
    async (on: boolean, gains: number[], done: string, before?: { on: boolean; gains: number[] }) => {
      setBusy(true);
      try {
        setEq(await audioEqualizer(device.id, { on, gains }));
        notify({ tone: "ok", text: done, undo: before && (() => void change(before.on, before.gains, "Change undone")) });
      } catch (error) {
        notify({ tone: "fail", text: errorText(error) });
        // Show what is really set, not what was asked for.
        await audioEqualizer(device.id).then(setEq).catch(() => setEq(null));
      } finally {
        setBusy(false);
      }
    },
    [device.id, notify],
  );

  if (!eq || eq.missing === "unsupported") return null;

  if (eq.missing) {
    const apo = eq.missing === "equalizer_apo";
    return (
      <Card title="Equaliser" wide>
        <p className="card-note">
          {apo
            ? "Windows needs a helper to change the sound of every app. AnyGear works with Equalizer APO, a free, open-source one. Install it, tick this device when its setup asks, then restart your PC."
            : "This needs PipeWire with WirePlumber 0.5 or newer, which newer Linux releases come with."}
        </p>
        {apo && (
          <>
            <div>
              <button type="button" className="btn btn-secondary btn-small" onClick={() => openExternal(EQUALIZER_APO)}>
                Get Equalizer APO
              </button>
            </div>
            <p className="card-hint">It’s a separate program, not made by AnyGear, and its setup asks for administrator rights.</p>
          </>
        )}
      </Card>
    );
  }

  const gains = eq.bands.map((b) => b.db ?? 0);
  const before = { on: eq.on, gains };
  return (
    <Card
      title="Equaliser"
      wide
      aside={
        <button
          type="button"
          role="switch"
          className="switch"
          aria-checked={eq.on}
          aria-label="Equaliser"
          disabled={busy}
          onClick={() => void change(!eq.on, gains, eq.on ? "Equaliser off" : "Equaliser on", before)}
        >
          <span />
        </button>
      }
    >
      <p className="card-note">Changes the sound of every app and game on this device. Boosts turn the rest down a little, so nothing distorts.</p>
      <EqBands
        hz={eq.bands.map((b) => b.hz)}
        gains={gains}
        min={eq.min}
        max={eq.max}
        disabled={busy}
        dimmed={!eq.on}
        onSet={(next, done) => void change(true, next, done, before)}
      />
      {eq.others && <p className="card-hint">Equalizer APO also has settings of its own, which add to these. Open its Configuration Editor to change or remove them.</p>}
      {onWindows() && eq.on && <p className="card-hint">Hear no difference? Open Equalizer APO’s Device Selector (Configurator in older versions), tick this device, then restart your PC.</p>}
    </Card>
  );
}
