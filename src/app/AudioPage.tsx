import { Check, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { audioFormats, audioSet, errorText } from "./backend.ts";
import { Card, Readout, Ruler } from "./cards.tsx";
import { audioIcon } from "./groups.ts";
import { DeviceIcon } from "./icons.tsx";
import { ShowButtons, type ShowControls } from "./ShowButtons.tsx";
import { Toast, type ToastMessage } from "./Toast.tsx";
import { splitAudioName, type AudioDevice, type AudioFormat, type AudioValue } from "./types.ts";

/** While dragging, volume follows the hand at most this often. */
const LIVE_EVERY_MS = 70;

const FORM_NAMES: Record<string, string> = {
  headphones: "Headphones",
  speakers: "Speakers",
  microphone: "Microphone",
  headset: "Headset",
  handset: "Handset",
  spdif: "Digital output",
  display: "Monitor speakers",
  line: "Line out",
};

export function audioKindLabel(d: AudioDevice): string {
  if (d.form_factor && FORM_NAMES[d.form_factor]) return FORM_NAMES[d.form_factor];
  return d.direction === "output" ? "Audio output" : "Microphone";
}

export function khz(rate: number): string {
  const k = rate / 1000;
  return `${Number.isInteger(k) ? k : k.toFixed(1)} kHz`;
}

const formatLabel = (f: AudioFormat) => `${f.bits}-bit, ${khz(f.sample_rate)}`;

/** Sends live values while a slider moves, without flooding the service. */
function useLiveSend(send: (v: number) => void) {
  const last = useRef(0);
  const queued = useRef<number | null>(null);
  const timer = useRef<number | null>(null);
  return useCallback(
    (v: number, final = false) => {
      queued.current = v;
      const now = performance.now();
      const flush = () => {
        timer.current = null;
        last.current = performance.now();
        if (queued.current !== null) send(queued.current);
        queued.current = null;
      };
      if (final || now - last.current >= LIVE_EVERY_MS) {
        if (timer.current) window.clearTimeout(timer.current);
        flush();
      } else if (!timer.current) {
        timer.current = window.setTimeout(flush, LIVE_EVERY_MS - (now - last.current));
      }
    },
    [send],
  );
}

/** Sample rate and bit depth, chosen from what the device itself reports it supports. */
function QualityCard({ device, onPick }: { device: AudioDevice; onPick: (f: AudioFormat) => void }) {
  const [formats, setFormats] = useState<AudioFormat[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    audioFormats(device.id)
      .then(setFormats)
      .catch((e) => setProblem(errorText(e)));
  }, [device.id]);

  const current = device.format;
  const depths = [...new Set((formats ?? []).map((f) => f.bits))];
  const rates = [...new Set((formats ?? []).map((f) => f.sample_rate))].sort((a, b) => a - b);
  const has = (bits: number, rate: number) => (formats ?? []).some((f) => f.bits === bits && f.sample_rate === rate);
  const pick = (bits: number, rate: number) => {
    // Keep the other half of the choice if the device supports it; otherwise take the nearest.
    if (!has(bits, rate)) {
      const alt = (formats ?? []).filter((f) => f.bits === bits).sort((a, b) => Math.abs(a.sample_rate - rate) - Math.abs(b.sample_rate - rate))[0];
      if (!alt) return;
      rate = alt.sample_rate;
    }
    if (current && current.bits === bits && current.sample_rate === rate) return;
    onPick({ bits, sample_rate: rate, channels: current?.channels ?? 2 });
  };

  return (
    <Card title="Sound quality" wide>
      <div className="readout">
        <span className="mono readout-value readout-small">{current ? formatLabel(current) : "Unknown"}</span>
      </div>
      <p className="card-note">
        The format Windows sends to the device. Higher sample rates only help with high-resolution music; most games and calls use 48 kHz.
      </p>
      {problem && <p className="card-hint">{problem}</p>}
      {formats === null && !problem && <p className="card-hint">Checking what this device supports…</p>}
      {formats && formats.length > 0 && current && (
        <div className="quality-grid">
          <div className="quality-row">
            <span className="quality-label">Bit depth</span>
            <div className="segmented" role="radiogroup" aria-label="Bit depth">
              {depths.map((b) => (
                <button key={b} type="button" role="radio" aria-checked={current.bits === b} onClick={() => pick(b, current.sample_rate)}>
                  <span className="mono">{b}-bit</span>
                </button>
              ))}
            </div>
          </div>
          <div className="quality-row">
            <span className="quality-label">Sample rate</span>
            <div className="segmented" role="radiogroup" aria-label="Sample rate">
              {rates.map((r) => (
                <button
                  key={r}
                  type="button"
                  role="radio"
                  aria-checked={current.sample_rate === r}
                  disabled={!has(current.bits, r)}
                  onClick={() => pick(current.bits, r)}
                >
                  <span className="mono">{khz(r)}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </Card>
  );
}

export function AudioPage({
  device,
  devices,
  onDevices,
  show,
}: {
  device: AudioDevice;
  devices: AudioDevice[];
  onDevices: (d: AudioDevice[]) => void;
  show: ShowControls;
}) {
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const toastId = useRef(0);
  const closeToast = useCallback(() => setToast(null), []);
  const { label, hardware } = splitAudioName(device.name);
  const output = device.direction === "output";

  const send = useCallback(
    async (value: AudioValue, done?: string, undo?: () => void) => {
      try {
        onDevices(await audioSet(device.id, value));
        if (done) setToast({ id: ++toastId.current, tone: "ok", text: done, undo });
      } catch (error) {
        setToast({ id: ++toastId.current, tone: "fail", text: errorText(error) });
      }
    },
    [device.id, onDevices],
  );

  // Volume and balance follow the slider live, so people hear the change as they drag.
  const [volume, setVolume] = useState(device.volume);
  const [balance, setBalance] = useState(device.balance ?? 0);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setVolume(device.volume);
  }, [device.volume]);
  useEffect(() => {
    if (!dragging.current) setBalance(device.balance ?? 0);
  }, [device.balance]);
  const sendVolume = useLiveSend(useCallback((v: number) => void send({ kind: "volume", value: v }), [send]));
  const sendBalance = useLiveSend(useCallback((v: number) => void send({ kind: "balance", value: v }), [send]));
  const nudge = (delta: number) => {
    const v = Math.min(100, Math.max(0, volume + delta));
    setVolume(v);
    sendVolume(v, true);
  };

  const previousDefault = devices.find((d) => d.direction === device.direction && d.is_default && d.id !== device.id);
  const makeDefault = () =>
    void send(
      { kind: "make_default" },
      `${label} is now the default ${output ? "output" : "microphone"}`,
      previousDefault &&
        (() =>
          void audioSet(previousDefault.id, { kind: "make_default" })
            .then(onDevices)
            .catch((e) => setToast({ id: ++toastId.current, tone: "fail", text: errorText(e) }))),
    );

  const setQuality = (f: AudioFormat) => {
    const before = device.format;
    void send(
      { kind: "format", value: f },
      `Sound quality set to ${formatLabel(f)}`,
      before ? () => void send({ kind: "format", value: before }, "Change undone") : undefined,
    );
  };

  const balanceText = balance === 0 ? "Centre" : balance < 0 ? `${-balance}% left` : `${balance}% right`;

  return (
    <div className="device-page">
      <header className="device-head">
        <span className="head-icon">
          <DeviceIcon kind={audioIcon(device)} size={26} />
        </span>
        <div className="head-text">
          <h1>{label}</h1>
          <p className="device-meta">
            <span className="head-status">
              <span className="status-dot" data-state={device.muted ? undefined : "ok"} />
              {device.muted ? "Muted" : "Connected"}
            </span>
            <span className="meta-sep" aria-hidden="true" />
            <span>{audioKindLabel(device)}</span>
            {hardware && (
              <>
                <span className="meta-sep" aria-hidden="true" />
                <span>{hardware}</span>
              </>
            )}
          </p>
        </div>
        <div className="head-side">
          <ShowButtons show={show} />
          {device.is_default ? (
            <span className="badge">
              <Check size={13} aria-hidden="true" />
              Default {output ? "output" : "microphone"}
            </span>
          ) : (
            <button type="button" className="btn btn-primary btn-small" onClick={makeDefault}>
              Make default
            </button>
          )}
        </div>
      </header>

      <div className="cards">
        <Card title={output ? "Volume" : "Input level"} wide>
          <div className="readout-row">
            <div className="volume-lead">
              <button
                type="button"
                className="mute-button"
                aria-pressed={device.muted}
                aria-label={device.muted ? "Unmute" : "Mute"}
                title={device.muted ? "Unmute" : "Mute"}
                onClick={() => void send({ kind: "muted", value: !device.muted })}
              >
                {device.muted ? <VolumeX size={20} /> : <Volume2 size={20} />}
              </button>
              <Readout value={volume} unit="%" muted={device.muted} />
            </div>
            <div className="stepper">
              <button type="button" aria-label="Quieter" disabled={volume <= 0} onClick={() => nudge(-2)}>
                −
              </button>
              <button type="button" aria-label="Louder" disabled={volume >= 100} onClick={() => nudge(2)}>
                +
              </button>
            </div>
          </div>
          <div className="slider-wrap">
            <input
              className="slider"
              type="range"
              min={0}
              max={100}
              value={volume}
              aria-label={output ? "Volume" : "Input level"}
              aria-valuetext={`${volume}%`}
              style={{ "--fill": `${volume}%` } as React.CSSProperties}
              onChange={(e) => {
                dragging.current = true;
                const v = Number(e.target.value);
                setVolume(v);
                sendVolume(v);
              }}
              onPointerUp={() => {
                dragging.current = false;
                sendVolume(volume, true);
              }}
              onKeyUp={() => {
                dragging.current = false;
                sendVolume(volume, true);
              }}
            />
            <Ruler />
          </div>
          {device.muted && <p className="card-hint">Muted. Press the speaker button to turn {output ? "sound" : "the microphone"} back on.</p>}
        </Card>

        <QualityCard device={device} onPick={setQuality} />

        {device.balance !== null && (
          <Card title="Balance" wide>
            <div className="readout">
              <span className="mono readout-value readout-small">{balanceText}</span>
            </div>
            <div className="slider-wrap">
              <input
                className="slider slider-centred"
                type="range"
                min={-100}
                max={100}
                value={balance}
                aria-label="Balance"
                aria-valuetext={balanceText}
                onChange={(e) => {
                  dragging.current = true;
                  // A small dead zone around the middle makes centre easy to hit.
                  const raw = Number(e.target.value);
                  const v = Math.abs(raw) <= 4 ? 0 : raw;
                  setBalance(v);
                  sendBalance(v);
                }}
                onPointerUp={() => {
                  dragging.current = false;
                  sendBalance(balance, true);
                }}
                onKeyUp={() => {
                  dragging.current = false;
                  sendBalance(balance, true);
                }}
                onDoubleClick={() => {
                  setBalance(0);
                  sendBalance(0, true);
                }}
              />
              <div className="scale-labels" aria-hidden="true">
                <span>Left</span>
                <span>Double-click to centre</span>
                <span>Right</span>
              </div>
            </div>
          </Card>
        )}
      </div>

      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}
