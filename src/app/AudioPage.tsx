import { Check, Mic, MicOff, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { audioFormats, audioLevels, audioSet, errorText } from "./backend.ts";
import { Card, Readout, Ruler } from "./cards.tsx";
import { OutputEqualizerCard } from "./equalizer.tsx";
import { audioIcon, endpointLabels, mainEndpoint } from "./groups.ts";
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

/** A live level meter: how loud the sound passing through the endpoint is right now. */
function LevelMeter({ peak, muted }: { peak: number; muted: boolean }) {
  // Peaks are 0..1 amplitude; a square-root curve reads closer to how loud it sounds.
  const width = Math.min(100, Math.sqrt(Math.max(0, peak)) * 100);
  return (
    <div className="level" data-muted={muted || undefined} aria-hidden="true">
      <span style={{ transform: `scaleX(${width / 100})` }} />
    </div>
  );
}

type Notify = (t: Omit<ToastMessage, "id">) => void;

/** Chooses between a device's endpoints of one direction, when it has more than one. */
function EndpointPicker({ endpoints, picked, onPick }: { endpoints: AudioDevice[]; picked: string; onPick: (id: string) => void }) {
  if (endpoints.length < 2) return <span />;
  const names = endpointLabels(endpoints);
  return (
    <div className="segmented" role="radiogroup" aria-label={endpoints[0].direction === "output" ? "Which sound output" : "Which microphone"}>
      {endpoints.map((e, i) => (
        <button key={e.id} type="button" role="radio" aria-checked={e.id === picked} onClick={() => onPick(e.id)}>
          {names[i]}
        </button>
      ))}
    </div>
  );
}

/** Volume, sound quality, balance and default for one endpoint (an output or a microphone). */
function EndpointSection({
  device,
  devices,
  onDevices,
  notify,
  peak,
  siblings,
  onPick,
}: {
  device: AudioDevice;
  devices: AudioDevice[];
  onDevices: (d: AudioDevice[]) => void;
  notify: Notify;
  peak: number;
  /** The device's endpoints of this direction; more than one gets a picker. */
  siblings: AudioDevice[];
  onPick: (id: string) => void;
}) {
  const output = device.direction === "output";
  const { label } = splitAudioName(device.name);

  const send = useCallback(
    async (value: AudioValue, done?: string, undo?: () => void) => {
      try {
        onDevices(await audioSet(device.id, value));
        if (done) notify({ tone: "ok", text: done, undo });
      } catch (error) {
        notify({ tone: "fail", text: errorText(error) });
      }
    },
    [device.id, onDevices, notify],
  );

  // Volume and balance follow the slider live, so people hear the change as they drag.
  const [volume, setVolume] = useState(device.volume);
  const [balance, setBalance] = useState(device.balance ?? 0);
  const dragging = useRef(false);
  useEffect(() => {
    if (!dragging.current) setVolume(device.volume);
  }, [device.id, device.volume]);
  useEffect(() => {
    if (!dragging.current) setBalance(device.balance ?? 0);
  }, [device.id, device.balance]);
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
            .catch((e) => notify({ tone: "fail", text: errorText(e) }))),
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
  const defaultControl = device.is_default ? (
    <span className="badge">
      <Check size={13} aria-hidden="true" />
      Default {output ? "output" : "microphone"}
    </span>
  ) : (
    <button type="button" className="btn btn-secondary btn-small" onClick={makeDefault}>
      Make default {output ? "output" : "microphone"}
    </button>
  );

  return (
    <section className="endpoint" aria-label={output ? "Sound output" : "Microphone"}>
      <header className="endpoint-head">
        <EndpointPicker endpoints={siblings} picked={device.id} onPick={onPick} />
        {defaultControl}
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
                <span key={String(device.muted)} className="icon-pop">
                  {device.muted ? (output ? <VolumeX size={20} /> : <MicOff size={20} />) : output ? <Volume2 size={20} /> : <Mic size={20} />}
                </span>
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
            <LevelMeter peak={peak} muted={device.muted} />
          </div>
          <p className="card-hint">
            {device.muted
              ? `Muted. Press the ${output ? "speaker" : "microphone"} button to turn it back on.`
              : output
                ? "The bar under the slider shows what’s playing right now."
                : "Speak and the bar under the slider moves when an app is listening."}
          </p>
        </Card>

        <QualityCard key={device.id} device={device} onPick={setQuality} />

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
    </section>
  );
}

/** How often the level meters update while an audio page is open. */
const LEVELS_EVERY_MS = 80;

type AudioTab = "output" | "input" | "eq";
const TAB_TITLES: Record<AudioTab, string> = { output: "Output settings", input: "Input settings", eq: "EQ" };

/** The endpoint shown of one direction. Stays on the first one shown when the default changes, so sliders don't swap under the hand. */
function usePicked(endpoints: AudioDevice[]) {
  const [picked, setPicked] = useState(() => (endpoints.length ? mainEndpoint(endpoints).id : null));
  const device = endpoints.length ? (endpoints.find((e) => e.id === picked) ?? mainEndpoint(endpoints)) : null;
  return [device, setPicked] as const;
}

/** One audio device: a single endpoint, or a headset's output and microphone together. */
export function AudioPage({
  endpoints,
  devices,
  onDevices,
  show,
}: {
  endpoints: AudioDevice[];
  devices: AudioDevice[];
  onDevices: (d: AudioDevice[]) => void;
  show: ShowControls;
}) {
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const toastId = useRef(0);
  const closeToast = useCallback(() => setToast(null), []);
  const notify = useCallback<Notify>((t) => setToast({ ...t, id: ++toastId.current }), []);
  const primary = mainEndpoint(endpoints);
  const outputs = endpoints.filter((e) => e.direction === "output");
  const inputs = endpoints.filter((e) => e.direction === "input");
  const both = outputs.length > 0 && inputs.length > 0;
  const [output, pickOutput] = usePicked(outputs);
  const [input, pickInput] = usePicked(inputs);

  // Tabs like a keyboard's or mouse's; the last one opened is remembered per device for this session.
  const tabs: AudioTab[] = [...(output ? (["output"] as const) : []), ...(input ? (["input"] as const) : []), ...(output ? (["eq"] as const) : [])];
  const storeKey = `anygear.section.audio:${primary.container ?? primary.id}`;
  const [chosen, setChosen] = useState<string | null>(() => {
    try {
      return sessionStorage.getItem(storeKey);
    } catch {
      return null;
    }
  });
  const tab = tabs.find((t) => t === chosen) ?? tabs[0];
  const [switched, setSwitched] = useState(false);
  const chooseTab = (t: AudioTab) => {
    if (t !== tab) setSwitched(true);
    setChosen(t);
    try {
      sessionStorage.setItem(storeKey, t);
    } catch {
      // Remembering the tab is a nicety.
    }
  };
  const { label, hardware } = splitAudioName(primary.name);

  // Live levels for this page's endpoints, only while it's open and visible.
  const [peaks, setPeaks] = useState<Record<string, number>>({});
  const ids = endpoints.map((e) => e.id).join("|");
  useEffect(() => {
    let stopped = false;
    let busy = false;
    const tick = async () => {
      if (busy || document.hidden) return;
      busy = true;
      try {
        const all = await audioLevels();
        if (stopped) return;
        const latest = new Map(all.map((l) => [l.id, l.peak]));
        // Rise at once, fall away gently, like a real meter.
        setPeaks((prev) =>
          Object.fromEntries(ids.split("|").map((id) => [id, Math.max(latest.get(id) ?? 0, (prev[id] ?? 0) * 0.72)])),
        );
      } catch {
        // Levels are a nicety; ignore failures.
      } finally {
        busy = false;
      }
    };
    const timer = window.setInterval(() => void tick(), LEVELS_EVERY_MS);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [ids]);

  const muted = endpoints.every((e) => e.muted);

  return (
    <div className="device-page">
      <header className="device-head">
        <span className="head-icon">
          <DeviceIcon kind={both ? "headphones" : audioIcon(primary)} size={26} />
        </span>
        <div className="head-text">
          <h1>{label}</h1>
          <p className="device-meta">
            <span className="head-status">
              <span className="status-dot" data-state={muted ? undefined : "ok"} />
              {muted ? "Muted" : "Connected"}
            </span>
            <span className="meta-sep" aria-hidden="true" />
            <span>{both ? "Sound output and microphone" : audioKindLabel(primary)}</span>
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
        </div>
      </header>

      {tabs.length > 1 && (
        <nav className="segmented section-tabs" role="tablist" aria-label={`${label} settings`}>
          {tabs.map((t) => (
            <button key={t} type="button" role="tab" aria-selected={t === tab} aria-controls="device-section" onClick={() => chooseTab(t)}>
              {TAB_TITLES[t]}
            </button>
          ))}
        </nav>
      )}

      <div id="device-section" key={tab} className="section-body" data-switched={switched || undefined} role={tabs.length > 1 ? "tabpanel" : undefined}>
        {tab === "output" && output && (
          <EndpointSection device={output} peak={peaks[output.id] ?? 0} siblings={outputs} onPick={pickOutput} devices={devices} onDevices={onDevices} notify={notify} />
        )}
        {tab === "input" && input && (
          <EndpointSection device={input} peak={peaks[input.id] ?? 0} siblings={inputs} onPick={pickInput} devices={devices} onDevices={onDevices} notify={notify} />
        )}
        {tab === "eq" && output && (
          <section className="endpoint" aria-label="EQ">
            {outputs.length > 1 && (
              <header className="endpoint-head">
                <EndpointPicker endpoints={outputs} picked={output.id} onPick={pickOutput} />
              </header>
            )}
            <div className="cards">
              <OutputEqualizerCard key={output.id} device={output} notify={notify} />
            </div>
          </section>
        )}
      </div>

      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}
