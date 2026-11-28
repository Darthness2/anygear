import { useCallback, useEffect, useRef, useState } from "react";
import { audioSet, errorText } from "./backend.ts";
import { Card, Readout, Ruler } from "./cards.tsx";
import { Toast, type ToastMessage } from "./Toast.tsx";
import { splitAudioName, type AudioDevice, type AudioValue } from "./types.ts";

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

function formatLabel(d: AudioDevice): string | null {
  if (!d.format) return null;
  const khz = d.format.sample_rate / 1000;
  return `${d.format.bits}-bit, ${Number.isInteger(khz) ? khz : khz.toFixed(1)} kHz`;
}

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

export function AudioPage({
  device,
  devices,
  onDevices,
}: {
  device: AudioDevice;
  devices: AudioDevice[];
  onDevices: (d: AudioDevice[]) => void;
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

  const balanceText = balance === 0 ? "Centre" : balance < 0 ? `${-balance}% left` : `${balance}% right`;
  const format = formatLabel(device);

  return (
    <div className="device-page">
      <header className="panel panel-marked device-header">
        <div className="device-header-top">
          <span className="badge">
            <span className="status-dot" data-state={device.muted ? undefined : "ok"} />
            {device.muted ? "Muted" : device.is_default ? `Default ${output ? "output" : "microphone"}` : "Connected"}
          </span>
          {format && <span className="mono device-format">{format}</span>}
        </div>
        <h1>{label}</h1>
        <p className="device-meta">
          <span>{audioKindLabel(device)}</span>
          {hardware && (
            <>
              <span className="meta-sep" aria-hidden="true" />
              <span>{hardware}</span>
            </>
          )}
        </p>
      </header>

      <div className="cards">
        <Card
          title={output ? "Volume" : "Input level"}
          wide
          aside={
            <button
              type="button"
              role="switch"
              className="switch"
              aria-checked={!device.muted}
              aria-label={device.muted ? "Unmute" : "Mute"}
              title={device.muted ? "Unmute" : "Mute"}
              onClick={() => void send({ kind: "muted", value: !device.muted })}
            >
              <span />
            </button>
          }
        >
          <div className="readout-row">
            <Readout value={volume} unit="%" muted={device.muted} />
            <div className="stepper">
              <button type="button" aria-label="Quieter" disabled={volume <= 0} onClick={() => { const v = Math.max(0, volume - 2); setVolume(v); sendVolume(v, true); }}>
                −
              </button>
              <button type="button" aria-label="Louder" disabled={volume >= 100} onClick={() => { const v = Math.min(100, volume + 2); setVolume(v); sendVolume(v, true); }}>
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
          {device.muted && <p className="card-hint">Muted. Use the switch to turn {output ? "sound" : "the microphone"} back on.</p>}
        </Card>

        {device.balance !== null && (
          <Card title="Balance">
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
                <span>L</span>
                <span>R</span>
              </div>
            </div>
            <p className="card-note">Double-click the slider to centre it.</p>
          </Card>
        )}

        <Card title={output ? "Default output" : "Default microphone"}>
          {device.is_default ? (
            <p className="card-note">
              Apps that follow the system setting {output ? "play through" : "listen with"} {label}.
            </p>
          ) : (
            <>
              <p className="card-note">
                {previousDefault ? `Apps currently ${output ? "play through" : "listen with"} ${splitAudioName(previousDefault.name).label}.` : "No default is set."}
              </p>
              <button type="button" className="btn btn-primary" onClick={makeDefault}>
                Use {label} as default
              </button>
            </>
          )}
        </Card>
      </div>

      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}
