import type { AudioDevice, AudioFormat, AudioValue, CapabilityValue, Device, DeviceControls } from "./types.ts";

/** Real readings from the owner's desk, for checking the UI in a browser without Tauri. */
const i = (interface_number: number, usage_page: number, usage: number) => ({
  interface_number,
  usage_page,
  usage,
  path: `mock-${interface_number}-${usage_page}-${usage}`,
});

export const MOCK_DEVICES: Device[] = [
  { vendor_id: 0x046d, product_id: 0xc24f, manufacturer: "Logitech", product: "G29 Driving Force Racing Wheel", interfaces: [i(0, 0x01, 0x04), i(1, 0xff00, 0x01), i(1, 0xff00, 0x02)] },
  { vendor_id: 0x046d, product_id: 0xc547, manufacturer: "Logitech", product: "USB Receiver", interfaces: [i(0, 0x01, 0x02), i(1, 0x01, 0x06), i(1, 0x01, 0x80), i(1, 0x0c, 0x01), i(2, 0xff00, 0x01), i(2, 0xff00, 0x02)] },
  { vendor_id: 0x054c, product_id: 0x0df2, manufacturer: "Sony Interactive Entertainment", product: "DualSense Edge Wireless Controller", interfaces: [i(3, 0x01, 0x05)] },
  { vendor_id: 0x0b05, product_id: 0x19af, manufacturer: "AsusTek Computer Inc.", product: "AURA LED Controller", interfaces: [i(2, 0xff72, 0xa1)] },
  { vendor_id: 0x3302, product_id: 0x3366, manufacturer: "TTGK Technology Co.,Ltd", product: "KM-HIFI-384KHZ", interfaces: [i(3, 0x0c, 0x01), i(3, 0x0c, 0x01)] },
  { vendor_id: 0x373b, product_id: 0x1220, manufacturer: "ATK", product: "RS7 Air", interfaces: [i(0, 0x01, 0x02), i(0, 0x01, 0x06), i(0, 0x01, 0x06), i(0, 0x01, 0x80), i(0, 0x0c, 0x01), i(1, 0xff60, 0x61)] },
];

/** A Superlight behind the receiver, for checking the Settings panel without hardware. */
const superlight = {
  battery: { kind: "battery", percent: 72, charging: false } as const,
  dpi: 800,
  hz: 1000,
  onboard: false,
};

const DPI_CHOICES = Array.from({ length: 511 }, (_, i) => 100 + i * 50);

function superlightControls(): DeviceControls {
  return {
    name: "Logitech G Pro X Superlight",
    definition: "logitech-g-pro-x-superlight",
    kind: "mouse",
    experimental: true,
    through_receiver: true,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        superlight.battery,
        { kind: "dpi", value: superlight.dpi, choices: DPI_CHOICES, changeable: !superlight.onboard },
        { kind: "polling_rate", hz: superlight.hz, choices: [125, 250, 500, 1000], changeable: !superlight.onboard },
        { kind: "onboard_memory", enabled: superlight.onboard },
      ],
    },
  };
}

const wheel: { degrees: number | null; centering: number | null } = { degrees: null, centering: null };

function g29Controls(): DeviceControls {
  return {
    name: "Logitech G29 Driving Force",
    definition: "logitech-g29",
    kind: "wheel",
    experimental: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "wheel_range", degrees: wheel.degrees, min: 40, max: 900 },
        { kind: "wheel_centering", percent: wheel.centering },
      ],
    },
  };
}

export function mockControls(d: Device, mode: string | null): DeviceControls | null {
  if (d.vendor_id === 0x046d && d.product_id === 0xc24f) return g29Controls();
  if (d.vendor_id !== 0x046d || d.product_id !== 0xc547) return null;
  if (mode === "asleep") return { ...superlightControls(), state: { status: "not_responding" } };
  if (mode === "sleeping") return { ...superlightControls(), asleep: true, pending: sleepingQueue };
  return superlightControls();
}

const sleepingQueue: CapabilityValue[] = [];

export function mockSet(d: Device, value: CapabilityValue): DeviceControls {
  if (new URLSearchParams(location.search).get("mock") === "sleeping" && d.product_id === 0xc547) {
    const i = sleepingQueue.findIndex((v) => v.kind === value.kind);
    if (i >= 0) sleepingQueue.splice(i, 1);
    sleepingQueue.push(value);
    if (value.kind === "dpi") superlight.dpi = value.value;
    if (value.kind === "polling_rate") superlight.hz = value.value;
    if (value.kind === "onboard_memory") superlight.onboard = value.value;
    return { ...superlightControls(), asleep: true, pending: [...sleepingQueue] };
  }
  if (d.product_id === 0xc24f) {
    if (value.kind === "wheel_range") wheel.degrees = value.value;
    if (value.kind === "wheel_centering") wheel.centering = value.value;
    return g29Controls();
  }
  if (value.kind !== "onboard_memory" && superlight.onboard) {
    throw "Onboard memory is on, so the device uses the settings saved in it. Turn onboard memory off to change this.";
  }
  if (value.kind === "dpi") superlight.dpi = value.value;
  if (value.kind === "polling_rate") superlight.hz = value.value;
  if (value.kind === "onboard_memory") superlight.onboard = value.value;
  return superlightControls();
}

/** The owner's real audio devices on 2026-11-28, for checking the audio screens. */
let audio: AudioDevice[] = [
  { id: "out-iem", name: "IEMs (3- KM-HIFI-384KHZ)", direction: "output", form_factor: "speakers", is_default: true, volume: 9, muted: false, balance: 0, format: { sample_rate: 384000, bits: 32, channels: 2 }, active: true, container: "km-hifi" },
  { id: "out-x27", name: "X27U X2 (NVIDIA High Definition Audio)", direction: "output", form_factor: "display", is_default: false, volume: 100, muted: false, balance: 0, format: { sample_rate: 48000, bits: 16, channels: 2 }, active: false, container: "out-x27" },
  { id: "out-spdif", name: "Realtek Digital Output (Realtek(R) Audio)", direction: "output", form_factor: "spdif", is_default: false, volume: 100, muted: false, balance: 0, format: { sample_rate: 48000, bits: 16, channels: 2 }, active: false, container: "out-spdif" },
  { id: "in-iem", name: "IEMs (3- KM-HIFI-384KHZ)", direction: "input", form_factor: "microphone", is_default: true, volume: 100, muted: false, balance: null, format: { sample_rate: 48000, bits: 24, channels: 1 }, active: false, container: "km-hifi" },
  { id: "in-cam", name: "Microphone (EMEET SmartCam C960)", direction: "input", form_factor: "microphone", is_default: false, volume: 100, muted: false, balance: null, format: { sample_rate: 48000, bits: 16, channels: 1 }, active: false, container: "in-cam" },
];

export function mockAudioList(): AudioDevice[] {
  return audio.map((d) => ({ ...d }));
}

export function mockAudioSet(id: string, value: AudioValue): AudioDevice[] {
  const target = audio.find((d) => d.id === id);
  if (!target) throw "That audio device isn't connected any more.";
  audio = audio.map((d) => {
    if (value.kind === "make_default" && d.direction === target.direction) return { ...d, is_default: d.id === id };
    if (d.id !== id) return d;
    if (value.kind === "volume") return { ...d, volume: value.value };
    if (value.kind === "muted") return { ...d, muted: value.value };
    if (value.kind === "balance") return { ...d, balance: value.value };
    if (value.kind === "format") return { ...d, format: value.value };
    return d;
  });
  return mockAudioList();
}

export function mockAudioFormats(id: string): AudioFormat[] {
  const d = audio.find((x) => x.id === id);
  const channels = d?.format?.channels ?? 2;
  const out: AudioFormat[] = [];
  for (const bits of [16, 24, 32]) for (const sample_rate of [44100, 48000, 96000, 192000, 384000]) out.push({ sample_rate, bits, channels });
  return out;
}

/** A slowly varying fake level for the active endpoints, so meters can be seen moving. */
export function mockAudioLevels(): { id: string; peak: number }[] {
  const t = performance.now() / 1000;
  return audio.filter((d) => d.active && !d.muted).map((d) => ({ id: d.id, peak: 0.25 + 0.2 * Math.sin(t * 3.1) * Math.sin(t * 1.7) }));
}
