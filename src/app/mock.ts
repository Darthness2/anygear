import type { FfbLut, FfbStep, GameLut, GameStatus } from "./ffbRun.ts";
import type { Check, CheckResult, Plan, Report } from "./deviceTest.ts";
import { macroProblem, type Macro, type MacroList } from "./macros.ts";
import type {
  AudioDevice,
  AudioEqualizer,
  AudioFormat,
  AudioValue,
  CapabilityState,
  CapabilityValue,
  Device,
  DeviceControls, GhubProfile,
  DksKey,
  KeyCode,
  KeyDepth,
  KeyPair,
  KeyRapid,
  KeyboardOptions,
  PedalRange,
  RimLights,
  LightEffect,
  LiveInputs,
  MouseButton,
  Profile,
  ProfileList,
  RecentApps,
  Rgb,
  TapHoldKey,
} from "./types.ts";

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
  { vendor_id: 0x1532, product_id: 0x024e, manufacturer: "Razer", product: "Razer BlackWidow V3", interfaces: [i(0, 0x01, 0x06), i(2, 0x01, 0x02)] },
  { vendor_id: 0x046d, product_id: 0xc262, manufacturer: "Logitech", product: "G920 Driving Force Racing Wheel", interfaces: [i(0, 0x01, 0x04), i(1, 0xff43, 0x0602)] },
  { vendor_id: 0x346e, product_id: 0x0004, manufacturer: "Gudsen", product: "MOZA R5 Base", interfaces: [i(2, 0x01, 0x04)] },
  { vendor_id: 0x046d, product_id: 0x0ac4, manufacturer: "Logitech", product: "G535 Wireless Gaming Headset", interfaces: [i(3, 0xff43, 0x0202)] },
  { vendor_id: 0x046d, product_id: 0xc0a8, manufacturer: "Logitech", product: "PRO X2 SUPERSTRIKE", interfaces: [i(0, 0x01, 0x02), i(2, 0xff00, 0x02)] },
  { vendor_id: 0x1038, product_id: 0x1838, manufacturer: "SteelSeries", product: "SteelSeries Aerox 3 Wireless", interfaces: [i(0, 0x01, 0x02), i(3, 0xffc0, 0x01)] },
  { vendor_id: 0x1038, product_id: 0x2232, manufacturer: "SteelSeries", product: "Arctis Nova 5", interfaces: [i(3, 0xffc0, 0x01)] },
  { vendor_id: 0x1532, product_id: 0x00aa, manufacturer: "Razer", product: "Razer Basilisk V3 Pro", interfaces: [i(0, 0x01, 0x02), i(1, 0x01, 0x06), i(2, 0x01, 0x80)] },
  { vendor_id: 0x1532, product_id: 0x00b7, manufacturer: "Razer", product: "Razer DeathAdder V3 Pro", interfaces: [i(0, 0x01, 0x02), i(1, 0x01, 0x06), i(2, 0x01, 0x80), i(2, 0x0c, 0x01)] },
  { vendor_id: 0x1b1c, product_id: 0x1b66, manufacturer: "Corsair", product: "CORSAIR IRONCLAW RGB WIRELESS USB Receiver", interfaces: [i(0, 0x01, 0x02), i(1, 0xff42, 0x01), i(2, 0xff42, 0x02)] },
  { vendor_id: 0x3302, product_id: 0x3366, manufacturer: "TTGK Technology Co.,Ltd", product: "KM-HIFI-384KHZ", interfaces: [i(3, 0x0c, 0x01), i(3, 0x0c, 0x01)] },
  { vendor_id: 0x3434, product_id: 0x0100, manufacturer: "Keychron", product: "Keychron Q1", interfaces: [i(0, 0x01, 0x06), i(1, 0xff60, 0x61)] },
  { vendor_id: 0x31e3, product_id: 0x1322, manufacturer: "Wooting", product: "Wooting 60HE+", interfaces: [i(0, 0x01, 0x06), i(1, 0xff55, 0x01), i(2, 0xff54, 0x01)] },
  { vendor_id: 0x1038, product_id: 0x1610, manufacturer: "SteelSeries", product: "SteelSeries Apex Pro", interfaces: [i(0, 0x01, 0x06), i(1, 0xffc0, 0x01)] },
  { vendor_id: 0x373b, product_id: 0x1220, manufacturer: "ATK", product: "RS7 Air", interfaces: [i(0, 0x01, 0x02), i(0, 0x01, 0x06), i(0, 0x01, 0x06), i(0, 0x01, 0x80), i(0, 0x0c, 0x01), i(1, 0xff60, 0x61)] },
];

/** A Superlight behind the receiver, as the owner's was read on 2026-12-02. */
const superlight = {
  battery: { kind: "battery", percent: 72, charging: false } as const,
  dpi: 800,
  hz: 1000,
  onboard: true,
  stages: { stages: [400, 800, 1600, 3200, 6400], default: 1, shift: 1 },
  buttons: ["Left", "Right", "Middle", "Back", "Forward"].map(
    (name, i): MouseButton => ({ name, action: { kind: "mouse", button: i + 1 } }),
  ),
};

const DPI_CHOICES = Array.from({ length: 511 }, (_, i) => 100 + i * 50);

function superlightControls(): DeviceControls {
  return {
    name: "Logitech G Pro X Superlight",
    definition: "logitech-g-pro-x-superlight",
    kind: "mouse",
    experimental: true,
    evidence: {
      verified: ["battery", "dpi", "dpi_stages", "mouse_buttons", "onboard_memory", "polling_rate"],
      read_back: [],
      verified_matches: ["wireless:4093"],
      reporters: 1,
      known_issues: [],
    },
    through_receiver: true,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        superlight.battery,
        { kind: "dpi", value: superlight.dpi, choices: DPI_CHOICES, changeable: !superlight.onboard },
        // With onboard memory on, the rate is changed in the saved profile.
        { kind: "polling_rate", hz: superlight.hz, choices: [125, 250, 500, 1000], changeable: true },
        { kind: "onboard_memory", enabled: superlight.onboard },
        { kind: "dpi_stages", ...superlight.stages, min: 100, max: 25600, step: 50 },
        { kind: "mouse_buttons", buttons: superlight.buttons.map((b) => ({ ...b })) },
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
        { kind: "live_input", pedals: ["Clutch", "Brake", "Gas"] },
        { kind: "rev_lights", leds: 5 },
        { kind: "ffb_lut" },
      ],
    },
  };
}

/** The owner's RS7 Air as read on 2026-11-28: base layer, depths (um) and rapid trigger. */
const RS7_KEYMAP = [
  [0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x49, 0x4c],
  [0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, 0x4d],
  [0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31, 0x4b],
  [0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x00, 0x28, 0x4e],
  [0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5, 0x00, 0x52, 0x00],
  [0xe0, 0xe3, 0xe2, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0xe6, 0x5221, 0x00, 0x50, 0x51, 0x4f],
];
/** Its other three layers as read on 2026-12-01: Windows Fn, Mac, Mac Fn (0x0001 = transparent). */
const T = 0x0001;
const RS7_FN = [
  [0x7e40, 0xb3, 0xb5, 0xb2, 0xaf, 0xac, 0xab, 0xae, 0xad, 0xa8, 0xaa, 0xa9, 0xb1, T, T],
  [T, T, T, T, T, T, T, T, T, T, T, T, T, T, T],
  [0x7820, 0x7827, 0x7821, 0x7823, 0x7829, T, T, T, T, T, T, T, T, T, T],
  [T, 0x7828, 0x7822, 0x7824, 0x782a, T, 0x7e43, T, T, T, T, T, 0, T, T],
  [0x7e01, 0x7e44, 0x7e45, 0x7e46, 0x7e47, T, 0x7e04, 0x7e02, T, T, T, 0x7e01, 0, T, 0],
  [T, 0x7e03, T, 0, 0, T, 0, 0, 0, T, T, 0, T, T, T],
];
const RS7_MAC = RS7_KEYMAP.map((row, r) =>
  row.map((code, c) => {
    if (r === 0 && c >= 1 && c <= 12) return [0, 0, 0xc1, 0xc2, 0x3e, 0x3f, 0xac, 0xae, 0xab, 0xa8, 0xaa, 0xa9][c - 1];
    if (r === 1 && c === 14) return 0x49;
    if (r === 5 && c === 1) return 0xe2;
    if (r === 5 && c === 2) return 0xe3;
    if (r === 5 && c === 9) return 0xe7;
    if (r === 5 && c === 10) return 0x5223;
    return code;
  }),
);
const RS7_MAC_FN = RS7_FN.map((row, r) =>
  row.map((code, c) => (r === 0 && c >= 1 && c <= 12 ? 0x3a + c - 1 : r === 0 && c === 13 ? T : (r === 3 && c === 6) || (r === 5 && c === 1) ? T : code)),
);
const RS7_LAYER_NAMES = ["Windows", "Windows Fn", "Mac", "Mac Fn"];

const RS7_DEPTH: Record<string, number> = { "2:1": 50, "2:2": 50, "2:3": 50, "3:0": 3300, "3:1": 50, "3:2": 50, "3:3": 50, "3:4": 2000, "5:1": 3300 };
const RS7_RT_OFF = new Set(["3:4", "4:0", "4:3", "5:0", "5:1", "5:2"]);

const rs7 = {
  depths: RS7_KEYMAP.flatMap((row, r) =>
    row.flatMap((code, c) => (code ? [{ row: r, col: c, code, depth: RS7_DEPTH[`${r}:${c}`] ?? 500 }] : [])),
  ) as KeyDepth[],
  rapid: RS7_KEYMAP.flatMap((row, r) =>
    row.flatMap((code, c) => (code ? [{ row: r, col: c, enabled: !RS7_RT_OFF.has(`${r}:${c}`), press: 1, release: 1 }] : [])),
  ) as KeyRapid[],
  dead: { top: 0, bottom: 0 },
  pairs: [
    { slot: 0, first: { row: 3, col: 1 }, second: { row: 3, col: 3 }, mode: "last_pressed" },
    { slot: 1, first: { row: 2, col: 1 }, second: { row: 2, col: 3 }, mode: "last_pressed" },
  ] as KeyPair[],
  tapHold: [] as TapHoldKey[],
  dks: [] as DksKey[],
  // Read from the owner's keyboard on 2026-12-01.
  lights: {
    keys: { effect: 36, brightness: 14, speed: 48, color: [25, 0, 255] as Rgb, colorful: false },
    logo: { effect: 0, brightness: 10, speed: 100, color: [236, 243, 255] as Rgb, colorful: false },
    side: { effect: 4, brightness: 100, speed: 32, color: [255, 247, 250] as Rgb, colorful: false },
  } as Record<string, { effect: number; brightness: number; speed: number; color: Rgb; colorful: boolean }>,
  colors: new Map<string, Rgb>(),
  options: { mac: false, swap_wasd: false, win_lock: false, anti_ghosting: 1, anti_accidental: true, ai_match: true, sleep: 0 } as KeyboardOptions,
  hz: 8000,
  layers: [RS7_KEYMAP, RS7_FN, RS7_MAC, RS7_MAC_FN].map((l) => l.map((row) => [...row])),
};

const rs7Layout: KeyCode[] = RS7_KEYMAP.flatMap((row, r) => row.flatMap((code, c) => (code ? [{ row: r, col: c, code }] : [])));

const E = (id: number, name: string, color = false, speed = false, colorful = false): LightEffect => ({ id, name, color, speed, colorful, per_key: false });
const KEY_EFFECTS: LightEffect[] = [
  E(0, "Off"), { ...E(1, "Custom"), per_key: true }, E(2, "Static", true), E(3, "Focus", true), E(4, "Up-down rainbow", true),
  E(5, "Left-right rainbow", true), E(6, "Breathing", true, true), E(7, "Ribbons", true, true), E(8, "Laser", true, true),
  E(9, "Pinwheel", true, true), E(11, "Vortex", true, true), E(13, "Spectrum cycle", false, true), E(14, "Streamer", false, true),
  E(19, "Colourful swirls", false, true), E(23, "Double vortex", false, true), E(25, "Christmas", false, true),
  E(26, "Spectrum breathing", true, true), E(28, "Spectrum float", true, true), E(30, "Digital rain"),
  E(31, "Light up on press", true, true, true), E(36, "Cross", true, true, true), E(39, "Ripple on press", true, true, true),
  E(41, "Rainbow on press", true, true, true),
];
const STRIP_EFFECTS: LightEffect[] = [E(4, "Off"), E(3, "Static", true), E(2, "Breathing", true, true), E(0, "Streamer", false, true), E(1, "Spectrum cycle", false, true)];

function rs7Controls(): DeviceControls {
  return {
    name: "ATK RS7 Air",
    definition: "atk-rs7-air",
    kind: "keyboard",
    experimental: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "actuation", keys: rs7.depths.map((k) => ({ ...k, code: rs7.layers[0][k.row][k.col] })), min: 50, max: 3300 },
        { kind: "rapid_trigger", keys: rs7.rapid.map((k) => ({ ...k })), min: 1, max: 3300 },
        { kind: "dead_zone", ...rs7.dead, max: 1000 },
        { kind: "key_pairs", pairs: rs7.pairs.map((p) => ({ ...p })), slots: 20 },
        { kind: "tap_hold", keys: rs7.tapHold.map((k) => ({ ...k })), slots: 20 },
        { kind: "dks", keys: rs7.dks.map((k) => ({ ...k, actions: k.actions.map((a) => ({ ...a })) })), slots: 20 },
        {
          kind: "lighting",
          zones: (["keys", "logo", "side"] as const).map((id) => ({
            id,
            ...rs7.lights[id],
            color: [...rs7.lights[id].color] as Rgb,
            effects: id === "keys" ? KEY_EFFECTS : STRIP_EFFECTS,
            brightness_max: 100,
            speed_max: id === "keys" ? 255 : 100,
          })),
        },
        { kind: "key_colors", keys: rs7.depths.map((k) => ({ row: k.row, col: k.col, color: rs7.colors.get(`${k.row}:${k.col}`) ?? ([0, 0, 0] as Rgb) })) },
        { kind: "keyboard_options", ...rs7.options },
        { kind: "polling_rate", hz: rs7.hz, choices: [1000, 2000, 4000, 8000], changeable: true },
        {
          kind: "key_map",
          layout: rs7Layout,
          layers: RS7_LAYER_NAMES.map((name, i) => ({
            name,
            keys: rs7Layout.map((k) => ({ row: k.row, col: k.col, code: rs7.layers[i][k.row][k.col] })),
          })),
        },
      ],
    },
  };
}

function rs7Set(value: CapabilityValue): DeviceControls {
  const has = (keys: { row: number; col: number }[], k: { row: number; col: number }) => keys.some((x) => x.row === k.row && x.col === k.col);
  if (value.kind === "actuation") for (const k of rs7.depths) if (has(value.value.keys, k)) k.depth = value.value.depth;
  if (value.kind === "rapid_trigger")
    for (const k of rs7.rapid) if (has(value.value.keys, k)) Object.assign(k, { enabled: value.value.enabled, press: value.value.press, release: value.value.release });
  if (value.kind === "dead_zone") rs7.dead = { ...value.value };
  if (value.kind === "key_pair") rs7.pairs = [...rs7.pairs.filter((p) => p.slot !== value.value.slot), value.value].sort((a, b) => a.slot - b.slot);
  if (value.kind === "clear_key_pair") rs7.pairs = rs7.pairs.filter((p) => p.slot !== value.value);
  // Mod-tap, toggle and DKS keys carry TD(n) or DKS(n) in the keymap, as on the real keyboard.
  const same = (a: { row: number; col: number }, b: { row: number; col: number }) => a.row === b.row && a.col === b.col;
  const unbind = (key: { row: number; col: number }) => {
    rs7.tapHold = rs7.tapHold.filter((k) => !same(k, key));
    rs7.dks = rs7.dks.filter((k) => !same(k, key));
  };
  const setCode = (key: { row: number; col: number }, code: number) => {
    rs7.layers[0][key.row][key.col] = code;
  };
  const used = (base: number) => new Set(rs7.layers[0].flat().map((code) => code - base));
  if (value.kind === "tap_hold") {
    const v = value.value;
    const first = v.kind === "mod_tap" ? 0 : 20;
    const taken = used(0x5700);
    const slot = Array.from({ length: 20 }, (_, i) => first + i).find((s) => !taken.has(s));
    if (slot === undefined) throw `All 20 ${v.kind === "mod_tap" ? "mod-tap" : "toggle"} slots are in use; remove one first.`;
    unbind(v.key);
    rs7.tapHold.push({ ...v.key, kind: v.kind, tap: v.tap, hold: v.kind === "toggle" ? 0 : v.hold, term: v.term });
    setCode(v.key, 0x5700 + slot);
  }
  if (value.kind === "dks") {
    const v = value.value;
    const taken = used(0x7e05);
    const slot = Array.from({ length: 20 }, (_, i) => i).find((s) => !taken.has(s));
    if (slot === undefined) throw "All 20 DKS slots are in use; remove one first.";
    unbind(v.key);
    rs7.dks.push({ ...v.key, actions: v.actions.map((a) => ({ ...a })), top: 0, bottom: 0 });
    setCode(v.key, 0x7e05 + slot);
  }
  if (value.kind === "plain_key") {
    unbind(value.value.key);
    setCode(value.value.key, value.value.code);
  }
  if (value.kind === "lighting") {
    const { zone, ...rest } = value.value;
    rs7.lights[zone] = { ...rest, color: [...rest.color] as Rgb };
  }
  if (value.kind === "key_colors") for (const k of value.value) rs7.colors.set(`${k.row}:${k.col}`, [...k.color] as Rgb);
  if (value.kind === "keyboard_options") rs7.options = { ...value.value };
  if (value.kind === "polling_rate") rs7.hz = value.value;
  if (value.kind === "key_map") {
    for (const k of value.value.keys) {
      if (value.value.layer === 0) unbind(k);
      rs7.layers[value.value.layer][k.row][k.col] = k.code;
    }
  }
  return rs7Controls();
}

/** Profiles in memory: snapshots of the mock keyboard (other devices keep only names). */
type Snapshot = typeof rs7;
const profileStore = new Map<
  string,
  { saved: Map<string, { at: number; state: Snapshot | null }>; active: string | null; changed: boolean; original: { at: number; state: Snapshot | null } | null; apps: Map<string, string>; fallback: string | null }
>();
const storeFor = (d: Device) => {
  const key = `${d.vendor_id}:${d.product_id}`;
  if (!profileStore.has(key)) profileStore.set(key, { saved: new Map(), active: null, changed: false, original: null, apps: new Map(), fallback: null });
  return profileStore.get(key)!;
};
const snap = (d: Device): Snapshot | null => (d.product_id === 0x1220 ? structuredClone(rs7) : null);

function mockProfileList(d: Device): ProfileList {
  const s = storeFor(d);
  return {
    profiles: [
      ...(s.original ? [{ name: "Original", saved_at: s.original.at, original: true }] : []),
      ...[...s.saved.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([name, p]) => ({ name, saved_at: p.at, original: false })),
    ],
    active: s.active,
    changed: s.changed,
    apps: [...s.apps.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([app, profile]) => ({ app, profile })),
    fallback: s.fallback,
  };
}

let mockMacroStore: Macro[] = [
  { name: "Reload and swap", trigger: 0x68, repeat: "once", steps: [{ kind: "key_down", key: 0x15 }, { kind: "wait", ms: 40 }, { kind: "key_up", key: 0x15 }, { kind: "wait", ms: 900 }, { kind: "key_down", key: 0x1e }, { kind: "wait", ms: 30 }, { kind: "key_up", key: 0x1e }] },
];

/** Macros as the service keeps them. */
export function mockMacros(method: string, p: { macro?: Macro; replaces?: string | null; name?: string }): MacroList {
  if (method === "save" && p.macro) {
    const problem = macroProblem(p.macro);
    if (problem) throw problem;
    const name = p.macro.name.trim();
    const old = p.replaces ?? name;
    if (old !== name && mockMacroStore.some((m) => m.name === name)) throw "Another macro already has that name.";
    mockMacroStore = mockMacroStore.filter((m) => m.name !== old && m.name !== name).map((m) => (m.trigger === p.macro!.trigger ? { ...m, trigger: null } : m));
    mockMacroStore.push({ ...p.macro, name });
  }
  if (method === "delete") mockMacroStore = mockMacroStore.filter((m) => m.name !== p.name);
  return { macros: [...mockMacroStore].sort((a, b) => a.name.localeCompare(b.name)), problem: null };
}

/** Apps "seen" in front, like the service's `apps.recent`. */
export function mockRecentApps(): RecentApps {
  return { watching: true, reason: null, current: "cs2.exe", recent: ["cs2.exe", "discord.exe", "chrome.exe", "acs.exe"] };
}

/** Before the first change, like the service: keep how it was as "Original". */
function noteChange(d: Device) {
  const s = storeFor(d);
  if (!s.original) s.original = { at: Math.floor(Date.now() / 1000), state: snap(d) };
  if (s.active) s.changed = true;
}

export function mockProfiles(d: Device, method: string, name = "", to = "", app = ""): ProfileList | Profile | { controls: DeviceControls; profiles: ProfileList } {
  const s = storeFor(d);
  const clean = name.trim();
  const get = (n: string) => (n === "Original" ? s.original : s.saved.get(n));
  const program = app.trim().split(/[\\/]/).pop()?.trim().toLowerCase() ?? "";
  switch (method) {
    case "link_app":
      if (!program) throw "That app name can't be used.";
      if (!get(name)) throw "That profile doesn't exist.";
      s.apps.set(program, name);
      return mockProfileList(d);
    case "unlink_app":
      if (!s.apps.delete(program)) throw "That app isn't linked to a profile.";
      return mockProfileList(d);
    case "set_fallback":
      if (name && !get(name)) throw "That profile doesn't exist.";
      s.fallback = name || null;
      return mockProfileList(d);
    case "save":
      if (!clean || clean.toLowerCase() === "original" || clean.length > 40) throw "That name can't be used.";
      s.saved.set(clean, { at: Math.floor(Date.now() / 1000), state: snap(d) });
      s.active = clean;
      s.changed = false;
      return mockProfileList(d);
    case "rename": {
      const p = s.saved.get(name);
      const next = to.trim();
      if (!p) throw "That profile doesn't exist.";
      if (!next || next.toLowerCase() === "original") throw "That name can't be used.";
      if (next !== name && s.saved.has(next)) throw "Another profile already has that name.";
      s.saved.delete(name);
      s.saved.set(next, p);
      if (s.active === name) s.active = next;
      for (const [a, linked] of s.apps) if (linked === name) s.apps.set(a, next);
      if (s.fallback === name) s.fallback = next;
      return mockProfileList(d);
    }
    case "delete":
      if (!s.saved.delete(name)) throw "That profile doesn't exist.";
      if (s.active === name) s.active = null;
      for (const [a, linked] of s.apps) if (linked === name) s.apps.delete(a);
      if (s.fallback === name) s.fallback = null;
      return mockProfileList(d);
    case "apply": {
      const p = get(name);
      if (!p) throw "That profile doesn't exist.";
      if (p.state) Object.assign(rs7, structuredClone(p.state));
      s.active = name;
      s.changed = false;
      const controls = mockControls(d, null);
      if (!controls) throw "AnyGear can't change settings on this device yet.";
      return { controls, profiles: mockProfileList(d) };
    }
    case "export": {
      const p = get(name);
      if (!p) throw "That profile doesn't exist.";
      const values: CapabilityValue[] = (p.state?.layers ?? []).map((layer, i) => ({
        kind: "key_map",
        value: { layer: i, keys: rs7Layout.map((k) => ({ row: k.row, col: k.col, code: layer[k.row][k.col] })) },
      }));
      return { format: 1, name, device: `${d.vendor_id.toString(16).padStart(4, "0")}:${d.product_id.toString(16).padStart(4, "0")}`, saved_at: p.at, values };
    }
    default:
      return mockProfileList(d);
  }
}

const GHUB: GhubProfile[] = [
  { id: "1", name: "Desktop", app: null, brought: ["DPI steps 400, 800, 1600, 3200, starting at 800", "Polling rate 1000 Hz", "5 buttons"], left: [] },
  {
    id: "2",
    name: "Counter-Strike 2",
    app: "cs2.exe",
    brought: ["DPI steps 400, 800, starting at 400", "Polling rate 1000 Hz", "Macro “Buy rifle”", "4 buttons"],
    left: ["Forward: typing a block of text, which AnyGear doesn't do", "Lighting: set it on the Lighting tab"],
  },
  { id: "3", name: "OBS", app: null, brought: [], left: ["Back: an action only G HUB has"] },
];

/** G HUB's profiles. `?ghub=none` is a computer without G HUB, where a file has to be chosen. */
export function mockGhub(pick: boolean): GhubProfile[] | null {
  return !pick && new URLSearchParams(location.search).get("ghub") === "none" ? null : GHUB;
}

export function mockGhubImport(d: Device, ids: string[], link: boolean): ProfileList {
  const s = storeFor(d);
  for (const p of GHUB.filter((g) => ids.includes(g.id))) {
    s.saved.set(p.name, { at: Math.floor(Date.now() / 1000), state: snap(d) });
    if (link && p.app) s.apps.set(p.app, p.name);
  }
  return mockProfileList(d);
}

/** A VIA keyboard (Keychron Q1, drawn from VIA's layout data): Base, Layer 1 with media keys, two empty layers. */
const q1Base = (): number[][] => {
  const m = Array.from({ length: 6 }, () => Array<number>(15).fill(0));
  const put = (row: number, cols: number[], codes: number[]) => cols.forEach((c, i) => (m[row][c] = codes[i]));
  const seq = (from: number, n: number) => Array.from({ length: n }, (_, i) => from + i);
  put(0, [0, ...seq(2, 12), 14], [0x29, ...seq(0x3a, 12), 0xa8]);
  put(1, seq(0, 15), [0x35, ...seq(0x1e, 10), 0x2d, 0x2e, 0x2a, 0x4b]);
  put(2, seq(0, 15), [0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31, 0x4e]);
  put(3, [...seq(0, 12), 12, 13, 14], [0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x52, 0x28, 0x4a]);
  put(4, [0, ...seq(2, 10), 12, 13, 14], [0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0x51, 0xe5, 0x4c]);
  put(5, [0, 1, 2, 6, 10, 11, 12, 13, 14], [0xe0, 0xe3, 0xe2, 0x2c, 0xe6, 0x5221, 0xe4, 0x50, 0x4f]);
  return m;
};
const Q1_EFFECTS = ["Off", "Solid color", "Breathing", "Band spiral val", "Cycle all", "Cycle left/right", "Cycle up/down", "Rainbow moving chevron", "Typing heatmap", "Digital rain", "Splash"].map(
  (name, id): LightEffect => ({ id, name, color: id !== 0 && id !== 8 && id !== 9, speed: id !== 0, colorful: false, per_key: false }),
);
const q1 = {
  light: { effect: 4, brightness: 80, speed: 128, color: [255, 96, 0] as Rgb },
  options: 0,
  layers: [q1Base(), ...[0, 1, 2].map(() => Array.from({ length: 6 }, () => Array<number>(15).fill(0x0001)))],
};
q1.layers[1][0].splice(2, 12, 0xbd, 0xbe, 0xc1, 0xc2, 0x7826, 0x7825, 0xac, 0xae, 0xad, 0xa8, 0xaa, 0xa9);

function q1Controls(): DeviceControls {
  return {
    name: "Keychron Q1V1 ANSI",
    definition: "via-3434-0100",
    kind: "keyboard",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        {
          kind: "key_map",
          layers: q1.layers.map((rows, l) => ({
            name: l === 0 ? "Base" : `Layer ${l}`,
            keys: rows.flatMap((row, r) => row.map((code, c) => ({ row: r, col: c, code }))),
          })),
          layout: q1.layers[0].flatMap((row, r) => row.map((code, c) => ({ row: r, col: c, code }))),
          layout_options: q1.options,
        },
        {
          kind: "lighting",
          zones: [{ id: "keys", effects: Q1_EFFECTS, brightness_max: 100, speed_max: 255, colorful: false, ...q1.light }],
        },
      ],
    },
  };
}

/** A Wooting 60HE+: key travel per key and the debounce filter, as the service reads them. */
const WOOTING_60: number[][] = [
  [0x29, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a],
  [0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31],
  [0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0, 0x28],
  [0xe1, 0, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0, 0xe5],
  [0xe0, 0xe3, 0xe2, 0, 0, 0, 0x2c, 0, 0, 0, 0xe6, 0x65, 0xe4, 0x5221],
];
const wootingKeys = WOOTING_60.flatMap((row, r) => row.flatMap((code, c) => (code ? [{ row: r + 1, col: c, code }] : [])));
const wooting = {
  depth: new Map(wootingKeys.map((k) => [`${k.row}:${k.col}`, 2000])),
  rapid: new Map(wootingKeys.map((k) => [`${k.row}:${k.col}`, { enabled: false, press: 150, release: 150 }])),
  debounce: false,
};

function wootingControls(): DeviceControls {
  const at = (k: { row: number; col: number }) => `${k.row}:${k.col}`;
  return {
    name: "Wooting 60HE+",
    definition: "wooting-60he-plus",
    kind: "keyboard",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "actuation", keys: wootingKeys.map((k) => ({ ...k, depth: wooting.depth.get(at(k)) ?? 2000 })), min: 100, max: 4000 },
        { kind: "rapid_trigger", keys: wootingKeys.map((k) => ({ row: k.row, col: k.col, ...wooting.rapid.get(at(k))! })), min: 100, max: 4000 },
        { kind: "debounce", enabled: wooting.debounce },
      ],
    },
  };
}

/** A Razer mouse: DPI, polling rate and battery only, as AnyGear reads them. */
const deathadder = { dpi: 1600, hz: 1000 };

function deathadderControls(): DeviceControls {
  const choices: number[] = [];
  for (let dpi = 100; dpi <= 35000; dpi += 50) choices.push(dpi);
  return {
    name: "Razer DeathAdder V3 Pro (Wireless)",
    definition: "razer-00b7",
    kind: "mouse",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 76, charging: false },
        { kind: "dpi", value: deathadder.dpi, choices, changeable: true },
        { kind: "polling_rate", hz: deathadder.hz, choices: [125, 500, 1000], changeable: true },
      ],
    },
  };
}

/** A Razer mouse with lighting: a logo and a scroll wheel. */
const basilisk = {
  dpi: 1600,
  stages: { stages: [800, 1600, 3200], default: 1, shift: 1 },
  lights: {
    logo: { effect: 3, brightness: 100, speed: 0, color: [68, 214, 44] as Rgb, colorful: false },
    scroll: { effect: 1, brightness: 60, speed: 0, color: [255, 40, 40] as Rgb, colorful: false },
  } as Record<string, { effect: number; brightness: number; speed: number; color: Rgb; colorful: boolean }>,
};
const RAZER_EFFECTS = [
  { id: 0, name: "Off", color: false, speed: false, colorful: false, per_key: false },
  { id: 1, name: "Static", color: true, speed: false, colorful: false, per_key: false },
  { id: 3, name: "Spectrum", color: false, speed: false, colorful: false, per_key: false },
];

function basiliskControls(): DeviceControls {
  const choices: number[] = [];
  for (let dpi = 100; dpi <= 30000; dpi += 50) choices.push(dpi);
  return {
    name: "Razer Basilisk V3 Pro (Wired)",
    definition: "razer-00aa",
    kind: "mouse",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 54, charging: true },
        { kind: "dpi", value: basilisk.dpi, choices, changeable: true },
        { kind: "dpi_stages", ...basilisk.stages, min: 100, max: 30000, step: 50 },
        {
          kind: "lighting",
          zones: ["logo", "scroll"].map((id) => ({
            id,
            ...basilisk.lights[id],
            color: [...basilisk.lights[id].color] as Rgb,
            effects: RAZER_EFFECTS,
            brightness_max: 100,
            speed_max: 0,
          })),
        },
      ],
    },
  };
}

const blackwidow = { effect: 3, brightness: 80, speed: 0, color: [68, 214, 44] as Rgb, colorful: false };

function blackwidowControls(): DeviceControls {
  return {
    name: "Razer BlackWidow V3",
    definition: "razer-024e",
    kind: "keyboard",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        {
          kind: "lighting",
          zones: [{ id: "backlight", ...blackwidow, color: [...blackwidow.color] as Rgb, effects: [...RAZER_EFFECTS, { id: 2, name: "Breathing", color: true, speed: false, colorful: false, per_key: false }], brightness_max: 100, speed_max: 0 }],
        },
      ],
    },
  };
}

function apexControls(): DeviceControls {
  return {
    name: "SteelSeries Apex Pro",
    definition: "steelseries-apex-pro",
    kind: "keyboard",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: { status: "ready", capabilities: [{ kind: "screen", width: 128, height: 40 }] },
  };
}

const g920 = { range: 900, strength: 100 };

function g920Controls(): DeviceControls {
  return {
    name: "Logitech G920 Driving Force",
    definition: "logitech-g920",
    kind: "wheel",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "wheel_range", degrees: g920.range, min: 180, max: 900 },
        { kind: "ffb_strength", percent: g920.strength },
      ],
    },
  };
}

/** `[id, value, min, max, step]` of the base's own settings, as an R5 out of the box might have them. */
const r5Tuning: [string, number, number, number, number][] = [
  ["torque_limit", 100, 50, 100, 1],
  ["ffb_reverse", 0, 0, 1, 1],
  ["interpolation", 2, 0, 10, 1],
  ["max_speed", 100, 0, 200, 1],
  ["hands_off", 1, 0, 1, 1],
  ["rim_inertia", 2100, 100, 4000, 50],
  ["full_power", 0, 0, 1, 1],
  ["soft_limit", 2, 0, 2, 1],
  ["soft_limit_game", 1, 0, 1, 1],
  ["damping", 20, 0, 100, 1],
  ["friction", 30, 0, 100, 1],
  ["inertia", 150, 100, 500, 10],
  ["spring", 0, 0, 100, 1],
  ["speed_damping", 0, 0, 100, 1],
  ["speed_damping_from", 80, 0, 400, 10],
  ["game_spring", 100, 0, 100, 1],
  ["game_damping", 100, 0, 100, 1],
  ["game_inertia", 100, 0, 100, 1],
  ["game_friction", 100, 0, 100, 1],
];
const r5 = {
  range: 900,
  strength: 70,
  tuning: new Map(r5Tuning.map(([id, value]) => [id, value])),
  curve: [30, 55, 75, 90, 100],
  pedals: ["Clutch", "Brake", "Gas"].map((pedal): PedalRange => ({ pedal, start: 0, end: 100, reversed: false })),
  lights: {
    mode: "revs",
    brightness: 10,
    colors: [...Array(3).fill([0, 255, 0]), ...Array(4).fill([255, 0, 0]), ...Array(3).fill([255, 0, 255])] as Rgb[],
    shift_points: [75, 79, 82, 85, 87, 88, 89, 90, 92, 94],
  } as RimLights,
};

const r5Settings = (): CapabilityState[] => [
  { kind: "wheel_range", degrees: r5.range, min: 90, max: 2700 },
  { kind: "ffb_strength", percent: r5.strength },
  {
    kind: "wheel_tuning",
    settings: r5Tuning.map(([id, , min, max, step]) => ({ id, value: r5.tuning.get(id) ?? min, min, max, step })),
  },
  { kind: "ffb_curve", points: [...r5.curve] },
  { kind: "pedal_ranges", pedals: structuredClone(r5.pedals) },
  { kind: "rim_lights", lights: structuredClone(r5.lights), brightness_max: 15 },
];

/** `?mock=pit-house` is the base while MOZA Pit House holds its settings port. */
function r5Controls(pitHouse = false): DeviceControls {
  return {
    name: "MOZA R5",
    definition: "moza-r5",
    kind: "wheel",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    notice: pitHouse
      ? "Another program is using the wheel base's settings port; close MOZA Pit House and try again"
      : undefined,
    state: {
      status: "ready",
      capabilities: [
        ...(pitHouse ? [] : r5Settings()),
        { kind: "live_input", pedals: ["Clutch", "Brake", "Gas"] },
      ],
    },
  };
}

const g535 = { sidetone: 30, eq: [0, 2, 0, -1, 3], off: 30 };
const G535_HZ = [80, 240, 750, 2200, 6600];

function g535Controls(): DeviceControls {
  return {
    name: "Logitech G535",
    definition: "logitech-g535",
    kind: "headset",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 72, charging: false },
        { kind: "sidetone", percent: g535.sidetone },
        { kind: "equalizer", bands: G535_HZ.map((hz, i) => ({ hz, db: g535.eq[i] })), min: -12, max: 12 },
        { kind: "auto_off", minutes: g535.off },
      ],
    },
  };
}

const superstrike = {
  dpi: 800,
  hz: 1000,
  clicks: ["Left", "Right"].map((name) => ({ name, actuation: 5, rapid_trigger: 3, haptics: 3 })),
};

function superstrikeControls(): DeviceControls {
  return {
    name: "Logitech PRO X2 Superstrike",
    definition: "logitech-pro-x2-superstrike",
    kind: "mouse",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 88, charging: true },
        { kind: "dpi", value: superstrike.dpi, choices: DPI_CHOICES, changeable: true },
        { kind: "polling_rate", hz: superstrike.hz, choices: [125, 250, 500, 1000], changeable: true },
        { kind: "click_feel", buttons: superstrike.clicks.map((b) => ({ ...b })), actuation_max: 10, rapid_trigger_max: 5, haptics_max: 5 },
      ],
    },
  };
}

const aerox: { stages: { stages: number[]; default: number; shift: number }; hz: number | null } = { stages: { stages: [], default: 0, shift: 0 }, hz: null };

/** A mouse that can't report its settings: nothing is shown until AnyGear sets it. */
function aeroxControls(): DeviceControls {
  return {
    name: "SteelSeries Aerox 3 Wireless (dongle)",
    definition: "steelseries-1838",
    kind: "mouse",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 65, charging: false },
        { kind: "dpi_stages", ...aerox.stages, min: 100, max: 18000, step: 100 },
        { kind: "polling_rate", hz: aerox.hz, choices: [125, 250, 500, 1000], changeable: true },
      ],
    },
  };
}

const nova5: { sidetone: number | null; eq: (number | null)[]; off: number | null } = { sidetone: null, eq: Array(10).fill(null), off: null };
const NOVA5_HZ = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/** A headset that can only report its battery. */
function nova5Controls(): DeviceControls {
  return {
    name: "SteelSeries Arctis Nova 5",
    definition: "steelseries-arctis-nova-5",
    kind: "headset",
    experimental: true,
    untested: true,
    through_receiver: false,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 61, charging: false },
        { kind: "sidetone", percent: nova5.sidetone, levels: 10 },
        { kind: "equalizer", bands: NOVA5_HZ.map((hz, i) => ({ hz, db: nova5.eq[i] })), min: -10, max: 10 },
        { kind: "auto_off", minutes: nova5.off, choices: [0, 5, 10, 15, 30, 45, 60, 90] },
      ],
    },
  };
}

const ironclaw = { stages: { stages: [800, 1500, 3000], default: 1, shift: 1 }, brightness: 66 };

/** A Corsair mouse through its receiver: brightness only, and the polling rate locked without the cable. */
function ironclawControls(): DeviceControls {
  return {
    name: "Corsair Ironclaw RGB Wireless",
    definition: "corsair-ironclaw-rgb-wireless",
    kind: "mouse",
    experimental: true,
    untested: true,
    through_receiver: true,
    asleep: false,
    pending: [],
    state: {
      status: "ready",
      capabilities: [
        { kind: "battery", percent: 80, charging: false },
        { kind: "dpi_stages", ...ironclaw.stages, min: 100, max: 18000, step: 50, fixed: true },
        { kind: "polling_rate", hz: 1000, choices: [125, 250, 500, 1000], changeable: false },
        {
          kind: "lighting",
          zones: [{ id: "combined", effect: 0, effects: [], brightness: ironclaw.brightness, brightness_max: 100, speed: 0, speed_max: 0, color: [255, 255, 255], colorful: false }],
        },
      ],
    },
  };
}

export function mockControls(d: Device, mode: string | null): DeviceControls | null {
  if (d.vendor_id === 0x1038 && d.product_id === 0x1610) return apexControls();
  if (d.vendor_id === 0x1038) return d.product_id === 0x2232 ? nova5Controls() : aeroxControls();
  if (d.vendor_id === 0x046d && d.product_id === 0xc0a8) return superstrikeControls();
  if (d.vendor_id === 0x046d && d.product_id === 0x0ac4) return g535Controls();
  if (d.vendor_id === 0x046d && d.product_id === 0xc262) return g920Controls();
  if (d.vendor_id === 0x346e) return r5Controls(mode === "pit-house");
  if (d.vendor_id === 0x1532 && d.product_id === 0x024e) return blackwidowControls();
  if (d.vendor_id === 0x1532 && d.product_id === 0x00aa) return basiliskControls();
  if (d.vendor_id === 0x1b1c) return ironclawControls();
  if (d.vendor_id === 0x1532 && d.product_id === 0x00b7) return deathadderControls();
  if (d.vendor_id === 0x3434 && d.product_id === 0x0100) return q1Controls();
  if (d.vendor_id === 0x046d && d.product_id === 0xc24f) return g29Controls();
  if (d.vendor_id === 0x373b && d.product_id === 0x1220) return rs7Controls();
  if (d.vendor_id === 0x31e3 && d.product_id === 0x1322) return wootingControls();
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
  noteChange(d);
  if (d.product_id === 0x1220) return rs7Set(value);
  if (d.vendor_id === 0x31e3) {
    if (value.kind === "actuation") for (const k of value.value.keys) wooting.depth.set(`${k.row}:${k.col}`, value.value.depth);
    if (value.kind === "rapid_trigger") {
      const { keys, ...rest } = value.value;
      for (const k of keys) wooting.rapid.set(`${k.row}:${k.col}`, rest);
    }
    if (value.kind === "debounce") wooting.debounce = value.value;
    return wootingControls();
  }
  if (d.vendor_id === 0x046d && d.product_id === 0xc262) {
    if (value.kind === "wheel_range") g920.range = value.value;
    if (value.kind === "ffb_strength") g920.strength = value.value;
    return g920Controls();
  }
  if (d.vendor_id === 0x1038) {
    if (d.product_id === 0x2232) {
      if (value.kind === "sidetone") nova5.sidetone = value.value;
      if (value.kind === "equalizer") nova5.eq = [...value.value];
      if (value.kind === "auto_off") nova5.off = value.value;
      return nova5Controls();
    }
    if (value.kind === "dpi_stages") aerox.stages = value.value;
    if (value.kind === "polling_rate") aerox.hz = value.value;
    return aeroxControls();
  }
  if (d.vendor_id === 0x046d && d.product_id === 0xc0a8) {
    if (value.kind === "dpi") superstrike.dpi = value.value;
    if (value.kind === "polling_rate") superstrike.hz = value.value;
    if (value.kind === "click_feel") {
      const { button, ...levels } = value.value;
      Object.assign(superstrike.clicks[button], levels);
    }
    return superstrikeControls();
  }
  if (d.vendor_id === 0x346e) {
    if (value.kind === "wheel_range") r5.range = value.value;
    if (value.kind === "ffb_strength") r5.strength = value.value;
    if (value.kind === "wheel_tuning") r5.tuning.set(value.value.id, value.value.value);
    if (value.kind === "ffb_curve") r5.curve = [...value.value];
    if (value.kind === "pedal_range") {
      const to = value.value;
      r5.pedals = r5.pedals.map((p) => (p.pedal === to.pedal ? { ...to } : p));
    }
    if (value.kind === "rim_lights") r5.lights = structuredClone(value.value);
    return r5Controls();
  }
  if (d.vendor_id === 0x046d && d.product_id === 0x0ac4) {
    if (value.kind === "sidetone") g535.sidetone = value.value;
    if (value.kind === "equalizer") g535.eq = [...value.value];
    if (value.kind === "auto_off") g535.off = value.value;
    return g535Controls();
  }
  if (d.vendor_id === 0x1b1c) {
    if (value.kind === "dpi_stages") ironclaw.stages = { ...ironclaw.stages, stages: [...value.value.stages] };
    if (value.kind === "lighting") ironclaw.brightness = value.value.brightness;
    return ironclawControls();
  }
  if (d.vendor_id === 0x1532 && d.product_id === 0x024e) {
    if (value.kind === "lighting") Object.assign(blackwidow, { ...value.value, color: [...value.value.color] as Rgb });
    return blackwidowControls();
  }
  if (d.vendor_id === 0x1532 && d.product_id === 0x00aa) {
    if (value.kind === "dpi") basilisk.dpi = value.value;
    if (value.kind === "dpi_stages") {
      basilisk.stages = { ...value.value, shift: value.value.default };
      basilisk.dpi = value.value.stages[value.value.default];
    }
    if (value.kind === "lighting") {
      const { zone, ...rest } = value.value;
      basilisk.lights[zone] = { ...rest, color: [...rest.color] as Rgb };
    }
    return basiliskControls();
  }
  if (d.vendor_id === 0x1532) {
    if (value.kind === "dpi") deathadder.dpi = value.value;
    if (value.kind === "polling_rate") deathadder.hz = value.value;
    return deathadderControls();
  }
  if (d.product_id === 0x0100) {
    if (value.kind === "key_map") for (const k of value.value.keys) q1.layers[value.value.layer][k.row][k.col] = k.code;
    if (value.kind === "lighting") q1.light = { effect: value.value.effect, brightness: value.value.brightness, speed: value.value.speed, color: value.value.color };
    if (value.kind === "layout_options") q1.options = value.value;
    return q1Controls();
  }
  if (d.product_id === 0xc24f) {
    if (value.kind === "wheel_range") wheel.degrees = value.value;
    if (value.kind === "wheel_centering") wheel.centering = value.value;
    return g29Controls();
  }
  if (value.kind === "dpi" && superlight.onboard) {
    throw "Onboard memory is on, so the device uses the settings saved in it. Turn onboard memory off to change this.";
  }
  if (value.kind === "dpi") superlight.dpi = value.value;
  if (value.kind === "polling_rate") superlight.hz = value.value;
  if (value.kind === "onboard_memory") {
    superlight.onboard = value.value;
    if (value.value) superlight.dpi = superlight.stages.stages[superlight.stages.default];
  }
  if (value.kind === "dpi_stages") {
    superlight.stages = value.value;
    if (superlight.onboard) superlight.dpi = value.value.stages[value.value.default];
  }
  if (value.kind === "mouse_button") {
    const next = superlight.buttons.map((b, i) => (i === value.value.button ? { ...b, action: value.value.action } : b));
    if (!next.some((b) => b.action.kind === "mouse" && b.action.button === 1)) {
      throw "One button has to stay the left click, or the mouse couldn't click anything.";
    }
    superlight.buttons = next;
  }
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

/** A guided report's plan from the mock device's own settings: reads, plus one or two changes. */
export function mockReportPlan(d: Device): Plan {
  const controls = mockControls(d, null);
  const checks: Check[] = [];
  const caps = controls?.state.status === "ready" ? controls.state.capabilities : [];
  for (const c of caps) {
    if (c.kind === "battery") checks.push({ capability: "battery", kind: "read", question: `Battery at ${c.percent}%`, plausible: true });
    if (c.kind === "dpi") {
      checks.push({ capability: "dpi", kind: "read", question: `DPI ${c.value}`, plausible: true });
      const to = Math.max(100, Math.round(c.value / 100) * 50);
      if (c.changeable && to !== c.value) {
        checks.push({
          capability: "dpi",
          kind: "write",
          question: `DPI is now ${to} (it was ${c.value}). Move the mouse: is the pointer slower?`,
          change: { kind: "dpi", value: to },
          restore: { kind: "dpi", value: c.value },
          requested: to,
          original: c.value,
        });
      }
    }
    if (c.kind === "polling_rate") {
      checks.push({ capability: "polling_rate", kind: "read", question: `Polling rate ${c.hz} Hz`, plausible: true });
      const to = c.choices.find((hz) => hz !== c.hz && hz >= 500) ?? c.choices.find((hz) => hz !== c.hz);
      if (c.hz !== null && c.changeable && to && controls?.kind === "mouse") {
        checks.push({
          capability: "polling_rate",
          kind: "write",
          question: `The polling rate is now ${to} Hz (it was ${c.hz}). Does the mouse still move and click normally?`,
          change: { kind: "polling_rate", value: to },
          restore: { kind: "polling_rate", value: c.hz },
          requested: to,
          original: c.hz,
        });
      }
    }
  }
  return { name: controls?.name ?? d.product ?? "Device", definition: controls?.definition ?? "", checks };
}

/** The report the service would build, near enough for the preview. */
export function mockReport(d: Device, checks: CheckResult[], notes: string): Report {
  const hex = (n: number) => n.toString(16).padStart(4, "0");
  const good = checks.filter((c) => (c.kind === "read" ? c.plausible : c.readback_matched && c.observed !== "no")).length;
  return {
    schema_version: 1,
    report_id: "r-20261203-0badc0de",
    created: "2026-12-03",
    source: "user",
    anygear: { version: "0.8.0", platform: "desktop", os: "Windows" },
    device: { definition_id: mockControls(d, null)?.definition ?? "", vendor_id: hex(d.vendor_id), product_id: hex(d.product_id), connection: "usb" },
    result: good === checks.length ? "all_worked" : good > 0 ? "some_worked" : "nothing_worked",
    checks,
    ...(notes ? { notes } : {}),
  };
}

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

const equalizers = new Map<string, { on: boolean; gains: number[] }>([["out-iem", { on: true, gains: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] }]]);

/** Outputs Equalizer APO still has to be set up for. */
const notSetUp = new Map<string, "equalizer_apo" | "device">([
  ["out-x27", "equalizer_apo"],
  ["out-spdif", "device"],
]);

export async function mockSetUpEqualizer(id: string): Promise<boolean> {
  await new Promise((done) => setTimeout(done, 4000));
  notSetUp.delete(id);
  return false;
}

export function mockAudioEqualizer(id: string, setting?: { on: boolean; gains: number[] }): AudioEqualizer {
  if (setting) equalizers.set(id, setting);
  const { on, gains } = equalizers.get(id) ?? { on: false, gains: Array<number>(10).fill(0) };
  const hz = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  return { on, bands: hz.map((h, i) => ({ hz: h, db: gains[i] })), min: -12, max: 12, missing: notSetUp.get(id) ?? null, others: false };
}

/** A slowly varying fake level for the active endpoints, so meters can be seen moving. */
export function mockAudioLevels(): { id: string; peak: number }[] {
  const t = performance.now() / 1000;
  return audio.filter((d) => d.active && !d.muted).map((d) => ({ id: d.id, peak: 0.25 + 0.2 * Math.sin(t * 3.1) * Math.sin(t * 1.7) }));
}

/** A wheel being driven gently: steering sways, gas and brake take turns. */
export function mockInputs(d: Device): LiveInputs | null {
  const moza = d.vendor_id === 0x346e;
  if (d.product_id !== 0xc24f && !moza) return null;
  const t = performance.now() / 1000;
  const gas = Math.max(0, Math.sin(t * 0.9));
  const brake = Math.max(0, -Math.sin(t * 0.9)) * 0.7;
  return {
    steering: Math.sin(t * 0.6) * 0.35,
    pedals: [
      { name: "Gas", value: gas },
      { name: "Brake", value: brake },
      { name: "Clutch", value: 0 },
    ],
    // Every so often one button is pressed, a different one each time, then the D-pad goes round.
    buttons: Math.sin(t * 2) > 0.6 ? [(Math.floor(t / Math.PI) % 25) + 1] : [],
    button_count: moza ? 128 : 25,
    hat: Math.sin(t * 0.7) > 0.8 ? Math.floor(t * 2) % 8 : null,
  };
}

/** A simulated gear wheel for the force feedback test: nothing below 12%, then an uneven rise. */
export async function mockFfbStep(level: number): Promise<FfbStep> {
  await new Promise((r) => setTimeout(r, 120));
  const l = Math.abs(level);
  const moved = l <= 0.12 ? 0 : 90 * ((l - 0.12) / 0.88) ** 1.6 + (Math.random() - 0.5) * 0.6;
  return { level, moved: Math.max(0, moved) };
}

/** The LUT, worked out the way the service does it (`ffb::lut`), roughly: enough for development. */
export function mockLut(steps: FfbStep[]): FfbLut {
  const curve: [number, number][] = [[0, 0] as [number, number], ...steps.map((s) => [Math.abs(s.level), s.moved] as [number, number])].sort((a, b) => a[0] - b[0]);
  let high = 0;
  for (const c of curve) c[1] = high = Math.max(high, c[1]);
  for (const c of curve) c[1] = c[1] / high < 0.01 ? 0 : c[1] / high;
  const dead = [...curve].reverse().find((c) => c[1] === 0)?.[0] ?? 0;
  const points = Array.from({ length: 101 }, (_, i): [number, number] => {
    const want = i / 100;
    if (i === 0) return [0, 0];
    const at = Math.max(1, curve.findIndex((c) => c[1] >= want - 1e-6));
    const [l0, r0] = curve[at - 1];
    const [l1, r1] = curve[at];
    return [want, r1 - r0 <= 1e-6 ? l1 : l0 + ((want - r0) / (r1 - r0)) * (l1 - l0)];
  });
  return { clipped: false, noisy: false, response: curve, points, dead_zone: dead, text: points.map(([x, y]) => `${x.toFixed(3)}|${y.toFixed(3)}`).join("\n") + "\n" };
}

/** What is in the mock games: Assetto Corsa starts with another tool's LUT, not in use. */
const MOCK_OTHER = "lutgen-g29.lut";
const mockOtherText = Array.from({ length: 21 }, (_, i) => `${i * 5}|${(100 * (i / 20) ** 0.6).toFixed(1)}`).join("\n") + "\n";
const mockFiles: Record<GameStatus["game"], Record<string, string>> = { assetto_corsa: { [MOCK_OTHER]: mockOtherText }, beamng: {} };
const mockActive: Record<GameStatus["game"], string | null> = { assetto_corsa: null, beamng: null };
const isOurs = (text: string | undefined) => !!text?.startsWith("0.000|0.000");

/** Assetto Corsa and BeamNG as if both were installed, with whatever was put in this session. */
export async function mockGames(method: "list" | "install" | "use" | "remove", game?: GameStatus["game"], file?: string, text?: string): Promise<GameStatus[]> {
  await new Promise((r) => setTimeout(r, 150));
  if (game === "assetto_corsa" && file) {
    if (method === "install" && text) [mockFiles.assetto_corsa[file], mockActive.assetto_corsa] = [text, file];
    if (method === "use" && mockFiles.assetto_corsa[file]) mockActive.assetto_corsa = file;
    if (method === "remove") {
      if (isOurs(mockFiles.assetto_corsa[file])) delete mockFiles.assetto_corsa[file];
      mockActive.assetto_corsa = null;
    }
  }
  if (game === "beamng") {
    if (method === "install" && text) [mockFiles.beamng["wheel.lut"], mockActive.beamng] = [text, "wheel.lut"];
    if (method === "remove") [mockFiles.beamng, mockActive.beamng] = [{}, null];
  }
  const acOn = mockActive.assetto_corsa;
  const ac: GameStatus = {
    game: "assetto_corsa",
    name: "Assetto Corsa",
    found: true,
    folder: "C:\\Users\\you\\Documents\\Assetto Corsa\\cfg",
    active: acOn,
    ours: isOurs(acOn ? mockFiles.assetto_corsa[acOn] : undefined),
    notes: acOn ? ["Takes effect the next time Assetto Corsa starts."] : ["Assetto Corsa isn't using a LUT now."],
    can_remove: !!acOn,
  };
  const beamOn = mockActive.beamng;
  const beam: GameStatus = {
    game: "beamng",
    name: "BeamNG.drive",
    found: true,
    folder: "C:\\Users\\you\\AppData\\Local\\BeamNG\\BeamNG.drive\\current\\settings\\inputmaps",
    active: beamOn,
    ours: !!beamOn,
    notes: beamOn
      ? ['BeamNG uses it only with "Use response correction curve" turned on: Options, Controls, your wheel, force feedback settings. Then press Ctrl+L in the game or restart it.']
      : [],
    can_remove: !!beamOn,
  };
  const all = [ac, beam];
  return game && method !== "list" ? all.filter((g) => g.game === game) : all;
}

/** Renames or deletes a mock game's LUT file, refusing what the desktop app refuses. */
export async function mockGameFile(method: "rename" | "delete", game: GameStatus["game"], file: string, to?: string): Promise<void> {
  await new Promise((r) => setTimeout(r, 100));
  const files = mockFiles[game];
  if (!(file in files)) throw new Error(`${file} isn't one of the game's LUT files.`);
  if (method === "delete") {
    if (game === "assetto_corsa" && mockActive.assetto_corsa === file) throw new Error("Assetto Corsa uses this LUT. Switch it to another one, or remove it, first.");
    delete files[file];
    if (mockActive[game] === file) mockActive[game] = null;
    return;
  }
  if (game !== "assetto_corsa") throw new Error("BeamNG.drive only reads a file called wheel.lut, so it can't be renamed.");
  const name = /\.lut$/i.test(to ?? "") ? to! : `${to}.lut`;
  if (name in files) throw new Error(`There's already a file called ${name}.`);
  files[name] = files[file];
  delete files[file];
  if (mockActive.assetto_corsa === file) mockActive.assetto_corsa = name;
}

/** The LUT files in the mock games' folders. */
export async function mockGameLuts(): Promise<GameLut[]> {
  await new Promise((r) => setTimeout(r, 100));
  return (Object.keys(mockFiles) as GameStatus["game"][]).flatMap((game) =>
    Object.entries(mockFiles[game])
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([file, text]) => ({ game, file, text, active: mockActive[game] === file, ours: isOurs(text), backup: false })),
  );
}
