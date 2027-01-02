import { useCallback, useEffect, useState } from "react";
import { audioEqualizer, errorText, setUpEqualizer } from "./backend.ts";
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
                onSet(wanted, `EQ set to ${p.name.toLowerCase()}`);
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
  const [restart, setRestart] = useState(false);

  // Read again when the window comes back: another program may have changed it meanwhile.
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

  const setUp = async () => {
    setBusy(true);
    try {
      setRestart(await setUpEqualizer(device.id));
      const now = await audioEqualizer(device.id);
      setEq(now);
      if (!now.missing) notify({ tone: "ok", text: "The EQ is ready" });
    } catch (error) {
      notify({ tone: "fail", text: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  if (!eq) return null;

  if (eq.missing === "equalizer_apo" || eq.missing === "device") {
    const install = eq.missing === "equalizer_apo";
    return (
      <Card title="EQ" wide>
        <p className="card-note">
          {install
            ? "Shape the sound of every app and game on this device. AnyGear sets it up with Equalizer APO, a free, open-source program it downloads for you (12 MB)."
            : "Equalizer APO is installed, but not switched on for this device yet. AnyGear does it for you."}
        </p>
        <div>
          <button type="button" className="btn btn-primary btn-small" disabled={busy} onClick={() => void setUp()}>
            {busy ? "Setting up…" : "Set up EQ"}
          </button>
        </div>
        <p className="card-hint" role="status">
          {busy
            ? "Say yes when Windows asks. A window opens and closes by itself, so leave the mouse alone until it’s gone. Sound stops for a moment."
            : "Windows asks for your permission once. It takes about a minute, and sound stops for a moment."}
        </p>
        {install && !busy && (
          <p className="card-hint">
            Equalizer APO isn’t made by AnyGear.{" "}
            <button type="button" className="link-button" onClick={() => openExternal(EQUALIZER_APO)}>
              About Equalizer APO
            </button>
          </p>
        )}
      </Card>
    );
  }

  if (eq.missing) {
    return (
      <Card title="EQ" wide>
        <p className="card-note">
          {eq.missing === "pipewire"
            ? "This needs PipeWire with WirePlumber 0.5 or newer, which newer Linux releases come with."
            : "AnyGear can’t change the sound of every app on this kind of computer yet."}
        </p>
      </Card>
    );
  }

  const gains = eq.bands.map((b) => b.db ?? 0);
  const before = { on: eq.on, gains };
  return (
    <Card
      title="EQ"
      wide
      aside={
        <button
          type="button"
          role="switch"
          className="switch"
          aria-checked={eq.on}
          aria-label="EQ"
          disabled={busy}
          onClick={() => void change(!eq.on, gains, eq.on ? "EQ off" : "EQ on", before)}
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
      {restart && <p className="card-hint">Restart your PC to start hearing it.</p>}
    </Card>
  );
}
