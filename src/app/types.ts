/** Mirrors `anygear_core::PhysicalDevice` as the service sends it. */
export interface DeviceInterface {
  usage_page: number;
  usage: number;
  interface_number: number;
  path: string;
}

export interface Device {
  vendor_id: number;
  product_id: number;
  manufacturer: string | null;
  product: string | null;
  interfaces: DeviceInterface[];
}

export interface ServiceStatus {
  version: string;
}

export function deviceKey(d: Device): string {
  return `${d.vendor_id}:${d.product_id}`;
}

export function deviceName(d: Device): string {
  return d.product?.trim() || "Unknown device";
}

export function formatId(d: Device): string {
  const hex = (n: number) => n.toString(16).padStart(4, "0");
  return `${hex(d.vendor_id)}:${hex(d.product_id)}`;
}

export function hex4(n: number): string {
  return `0x${n.toString(16).padStart(4, "0")}`;
}

/** A key's place in the keyboard matrix. */
export interface KeyPos {
  row: number;
  col: number;
}

/** Distances are micrometres (1000 = 1 mm). `code` is the USB HID usage the key types. */
export interface KeyDepth extends KeyPos {
  code: number;
  depth: number;
}

export interface KeyRapid extends KeyPos {
  enabled: boolean;
  press: number;
  release: number;
}

export type PairMode = "last_pressed" | "first_wins" | "second_wins" | "neither" | "deeper" | "other";

export interface KeyPair {
  slot: number;
  first: KeyPos;
  second: KeyPos;
  mode: PairMode;
}

export type TapHoldKind = "mod_tap" | "toggle";

/** A mod-tap or toggle key. Codes are USB HID usages; `term` is milliseconds. */
export interface TapHoldKey extends KeyPos {
  kind: TapHoldKind;
  tap: number;
  hold: number;
  term: number;
}

/** One DKS action: a key and its 10-bit timeline (see dks.ts). */
export interface DksAction {
  code: number;
  status: number;
}

export interface DksKey extends KeyPos {
  actions: DksAction[];
  top: number;
  bottom: number;
}

export type Rgb = [number, number, number];

/** What one key does on a layer (a QMK keycode, see keycodes.ts). */
export interface KeyCode extends KeyPos {
  code: number;
}

export interface KeyLayer {
  name: string;
  keys: KeyCode[];
}

/** Mirrors `anygear_core::profiles::ProfileInfo`. */
export interface ProfileInfo {
  name: string;
  /** Seconds since 1970. */
  saved_at: number;
  /** How the device was before AnyGear first changed it. */
  original: boolean;
}

export interface ProfileList {
  profiles: ProfileInfo[];
  active: string | null;
  /** Changed since the active profile was saved or applied. */
  changed: boolean;
  /** Apps that switch the device to a profile when they come to the front (desktop app). */
  apps?: AppLink[];
  /** The profile for apps without a link; null leaves the device as it is. */
  fallback?: string | null;
}

/** A profile found in G HUB, as the desktop app lists it (src-tauri/src/ghub.rs). */
export interface GhubProfile {
  id: string;
  name: string;
  /** The program G HUB switches to it for, when its file says which. */
  app: string | null;
  /** What comes over, in words; empty when nothing does. */
  brought: string[];
  /** What doesn't, and why. */
  left: string[];
}

/** Mirrors `anygear_core::profiles::AppLink`. */
export interface AppLink {
  /** The program's name, lower case: "game.exe", "safari". */
  app: string;
  profile: string;
}

/** What the service's `apps.recent` returns. */
export interface RecentApps {
  /** False when the service can't see which app is in front. */
  watching: boolean;
  /** Why not, in words for people. */
  reason: string | null;
  current: string | null;
  /** Most recent first. */
  recent: string[];
}

export interface Profile {
  format: number;
  name: string;
  device: string;
  saved_at: number;
  values: CapabilityValue[];
}

/** One lighting effect and which settings it uses. */
export interface LightEffect {
  id: number;
  name: string;
  color: boolean;
  speed: boolean;
  colorful: boolean;
  /** Shows each key's own colour. */
  per_key: boolean;
}

/** The lighting of one zone: "keys", "logo" or "side". */
export interface LightZone {
  id: string;
  effect: number;
  effects: LightEffect[];
  brightness: number;
  brightness_max: number;
  speed: number;
  speed_max: number;
  color: Rgb;
  colorful: boolean;
}

export interface KeyColor extends KeyPos {
  color: Rgb;
}

export interface KeyboardOptions {
  mac: boolean;
  swap_wasd: boolean;
  win_lock: boolean;
  /** 0 force 6-key, 1 automatic, 2 every key. */
  anti_ghosting: number;
  anti_accidental: boolean;
  ai_match: boolean;
  /** Minutes before the lights turn off; 0 never. */
  sleep: number;
}

/** A controller's state right now (a wheel and its pedals). */
export interface LiveInputs {
  /** -1 full left to 1 full right. */
  steering: number | null;
  pedals: { name: string; value: number }[];
  buttons: number[];
  /** How many buttons it has, numbered 1 to this. */
  button_count: number;
  /** 0 up, then clockwise in eighths; null when centred. */
  hat: number | null;
}

export type DpiAction = "up" | "down" | "cycle" | "default" | "shift";

/** Mirrors `anygear_core::ButtonAction`: what a mouse button does. */
export type ButtonAction =
  | { kind: "mouse"; button: number }
  /** A key (HID usage) with modifier bits: 1 Ctrl, 2 Shift, 4 Alt, 8 Windows, the right-hand ones 16 to 128. */
  | { kind: "key"; modifiers: number; key: number }
  | { kind: "media"; usage: number }
  | { kind: "dpi"; action: DpiAction }
  | { kind: "off" }
  /** Something AnyGear doesn't change, such as a macro; kept as it is. */
  | { kind: "other" };

export interface MouseButton {
  name: string;
  action: ButtonAction;
}

/** Mirrors `anygear_core::ClickButton`: one analog mouse button. */
export interface ClickButton {
  name: string;
  actuation: number;
  rapid_trigger: number;
  haptics: number;
}

/** Mirrors `anygear_core::CapabilityState`. A null value is one the device can't report and AnyGear hasn't set yet. */
export type CapabilityState =
  | { kind: "battery"; percent: number | null; charging: boolean }
  | { kind: "dpi"; value: number; choices: number[]; changeable: boolean }
  | { kind: "polling_rate"; hz: number | null; choices: number[]; changeable: boolean }
  | { kind: "onboard_memory"; enabled: boolean }
  | { kind: "wheel_range"; degrees: number | null; min: number; max: number }
  | { kind: "wheel_centering"; percent: number | null }
  /** A wheel's overall force feedback strength, 0 to 100. */
  | { kind: "ffb_strength"; percent: number }
  /** A wheel base's own settings; an on/off one is 0 or 1. Which there are depends on the base. */
  | { kind: "wheel_tuning"; settings: TuningSetting[] }
  /** How strongly the base pushes, in percent, when a game asks for 20, 40, 60, 80 and 100%. */
  | { kind: "ffb_curve"; points: number[] }
  | { kind: "pedal_ranges"; pedals: PedalRange[] }
  | { kind: "rim_lights"; lights: RimLights; brightness_max: number }
  | { kind: "actuation"; keys: KeyDepth[]; min: number; max: number }
  | { kind: "rapid_trigger"; keys: KeyRapid[]; min: number; max: number }
  | { kind: "dead_zone"; top: number; bottom: number; max: number }
  | { kind: "key_pairs"; pairs: KeyPair[]; slots: number }
  | { kind: "tap_hold"; keys: TapHoldKey[]; slots: number }
  | { kind: "dks"; keys: DksKey[]; slots: number }
  | { kind: "lighting"; zones: LightZone[] }
  | { kind: "key_colors"; keys: KeyColor[] }
  | ({ kind: "keyboard_options" } & KeyboardOptions)
  /** A filter against keys that chatter (one press read as two). */
  | { kind: "debounce"; enabled: boolean }
  | { kind: "live_input"; pedals: string[] }
  /** A wheel's rev lights; AnyGear only lights them to test them. */
  | { kind: "rev_lights"; leds: number }
  | { kind: "ffb_lut" }
  /** A keyboard's own small screen, one bit per dot; it can't say what it shows. */
  | { kind: "screen"; width: number; height: number }
  /** How loud a headset plays your own voice back to you, 0 to 100. `levels`: how many steps above off it has (any percent without it). */
  | { kind: "sidetone"; percent: number | null; levels?: number }
  /** A headset's equaliser: one gain per band, in dB, between `min` and `max`. */
  | { kind: "equalizer"; bands: EqBand[]; min: number; max: number }
  /** Minutes without use before a headset turns itself off, 0 for never. */
  | { kind: "auto_off"; minutes: number | null; choices?: number[] }
  | { kind: "key_map"; layers: KeyLayer[]; layout: KeyCode[]; layout_options?: number }
  /**
   * Saved in a mouse's onboard memory; `default` and `shift` index into `stages`. No stages: the
   * mouse can't report them and AnyGear hasn't set them. `choices`: the only DPIs it takes, when
   * they aren't evenly spaced. `fixed`: the number of steps can't change.
   */
  | { kind: "dpi_stages"; stages: number[]; default: number; shift: number; min: number; max: number; step: number; choices?: number[]; fixed?: boolean }
  | { kind: "mouse_buttons"; buttons: MouseButton[] }
  /** Analog main buttons, in the mouse's own levels from 1 (`haptics` from 0, off) to each maximum. */
  | { kind: "click_feel"; buttons: ClickButton[]; actuation_max: number; rapid_trigger_max: number; haptics_max: number };

/** Mirrors `anygear_core::capability::TuningSetting`; named in `wheelTuning.ts`. */
export interface TuningSetting {
  id: string;
  value: number;
  min: number;
  max: number;
  step: number;
}

/** The part of a pedal's travel that counts, in percent. */
export interface PedalRange {
  pedal: string;
  start: number;
  end: number;
  reversed: boolean;
}

/** "revs": lit by the game as the engine revs. */
export type RimMode = "off" | "revs" | "on";

/** A steering wheel's rev lights, first to last. */
export interface RimLights {
  mode: RimMode;
  brightness: number;
  colors: Rgb[];
  /** When each light comes on, in percent of the revs; empty when the wheel leaves that to the game. */
  shift_points: number[];
}

/** One equaliser band: its centre frequency and gain. */
export interface EqBand {
  hz: number;
  /** Null when the headset can't report it and AnyGear hasn't set it. */
  db: number | null;
}

/** Mirrors `anygear_core::CapabilityValue`. */
export type CapabilityValue =
  | { kind: "dpi"; value: number }
  | { kind: "polling_rate"; value: number }
  | { kind: "onboard_memory"; value: boolean }
  | { kind: "wheel_range"; value: number }
  | { kind: "wheel_centering"; value: number }
  | { kind: "ffb_strength"; value: number }
  | { kind: "wheel_tuning"; value: { id: string; value: number } }
  | { kind: "ffb_curve"; value: number[] }
  | { kind: "pedal_range"; value: PedalRange }
  | { kind: "rim_lights"; value: RimLights }
  | { kind: "sidetone"; value: number }
  | { kind: "equalizer"; value: number[] }
  | { kind: "auto_off"; value: number }
  | { kind: "actuation"; value: { keys: KeyPos[]; depth: number } }
  | { kind: "rapid_trigger"; value: { keys: KeyPos[]; enabled: boolean; press: number; release: number } }
  | { kind: "dead_zone"; value: { top: number; bottom: number } }
  | { kind: "key_pair"; value: KeyPair }
  | { kind: "clear_key_pair"; value: number }
  | { kind: "tap_hold"; value: { key: KeyPos; kind: TapHoldKind; tap: number; hold: number; term: number } }
  | { kind: "dks"; value: { key: KeyPos; actions: DksAction[] } }
  | { kind: "plain_key"; value: { key: KeyPos; code: number } }
  | { kind: "lighting"; value: { zone: string; effect: number; brightness: number; speed: number; color: Rgb; colorful: boolean } }
  | { kind: "key_colors"; value: KeyColor[] }
  | { kind: "keyboard_options"; value: KeyboardOptions }
  | { kind: "debounce"; value: boolean }
  | { kind: "key_map"; value: { layer: number; keys: KeyCode[] } }
  | { kind: "layout_options"; value: number }
  | { kind: "dpi_stages"; value: { stages: number[]; default: number; shift: number } }
  | { kind: "mouse_button"; value: { button: number; action: ButtonAction } }
  | { kind: "click_feel"; value: { button: number; actuation: number; rapid_trigger: number; haptics: number } };

/** definitions/evidence-status.tsv for one model, as the service sends it. */
export interface Evidence {
  verified: string[];
  read_back: string[];
  /** `usb:<product id>` or `wireless:<id>`. */
  verified_matches: string[];
  reporters: number;
  known_issues: string[];
}

export interface DeviceControls {
  name: string;
  definition: string;
  /** "mouse", "keyboard", "wheel", ... from the device's definition. */
  kind: string;
  experimental: boolean;
  /** Nobody has tried AnyGear with this model yet (added from public facts). */
  untested?: boolean;
  /** What people's reports in the evidence library say about this model. */
  evidence?: Evidence;
  /** Why some of the device's settings are missing, and what to do about it. */
  notice?: string;
  through_receiver: boolean;
  /** Last known settings of a sleeping wireless device (still editable). */
  asleep: boolean;
  /** Changes made while it slept, applied when it wakes. */
  pending: CapabilityValue[];
  state: { status: "ready"; capabilities: CapabilityState[] } | { status: "not_responding" };
}

/** Mirrors `anygear_core::audio::AudioDevice`. */
export interface AudioDevice {
  id: string;
  name: string;
  direction: "output" | "input";
  form_factor: string | null;
  is_default: boolean;
  volume: number;
  muted: boolean;
  balance: number | null;
  format: AudioFormat | null;
  /** Sound is passing through it right now. */
  active: boolean;
  /** The physical device it belongs to; a headset's output and microphone share it. */
  container: string | null;
}

export interface AudioFormat {
  sample_rate: number;
  bits: number;
  channels: number;
}

/** Mirrors `anygear_core::audio::equalizer::EqualizerState`. */
export interface AudioEqualizer {
  on: boolean;
  bands: EqBand[];
  min: number;
  max: number;
  /** What this computer lacks to run one. */
  missing: "equalizer_apo" | "device" | "pipewire" | "unsupported" | null;
  /** Equalizer APO has settings of its own, which add to these. */
  others: boolean;
}

export type AudioValue =
  | { kind: "volume"; value: number }
  | { kind: "muted"; value: boolean }
  | { kind: "balance"; value: number }
  | { kind: "make_default" }
  | { kind: "format"; value: AudioFormat };

/** Names Windows gives every device of a kind; on their own they don't tell devices apart. */
const GENERIC = new Set(["microphone", "speakers", "headphones", "headset", "line", "line in", "line out", "digital output", "microphone array"]);

/**
 * Windows names endpoints "IEMs (3- KM-HIFI-384KHZ)": the part people chose, then the hardware.
 * When the chosen part is generic ("Microphone"), the hardware name leads instead.
 */
export function splitAudioName(name: string): { label: string; hardware: string | null } {
  const m = /^(.*?)\s*\((?:\d+-\s*)?(.+)\)$/.exec(name.trim());
  if (!m) return { label: name, hardware: null };
  const [chosen, hardware] = [m[1], m[2]];
  if (!chosen) return { label: hardware, hardware: null };
  if (GENERIC.has(chosen.toLowerCase())) return { label: hardware, hardware: chosen };
  return { label: chosen, hardware };
}

/** Another maker's app that talks to the same devices (G HUB, Synapse), running now. */
export interface RivalApp {
  name: string;
  /** Its programs that are running. */
  programs: string[];
  /** How to stop it starting at sign-in. */
  startup: string;
}
