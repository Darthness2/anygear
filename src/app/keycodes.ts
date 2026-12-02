/**
 * What a key can be set to on the Keymap tab, and how any keycode reads. Codes use QMK's
 * numbering (since QMK 0.19), as the service's own gate does (crates/anygear-core/src/keycodes.rs);
 * both are tested against tests/fixtures/keycodes.json. Pure, so it can be tested.
 */
import { keyLabel, keyName } from "./keys.ts";

export const NO = 0x0000;
export const TRANSPARENT = 0x0001;

const basic = (c: number) => (c >= 0x04 && c <= 0xa4) || (c >= 0xe0 && c <= 0xe7);
const plain = (c: number) => c >= 0x04 && c <= 0xa4;
const media = (c: number) => c >= 0xa5 && c <= 0xc2;
const lighting = (c: number) => c >= 0x7820 && c <= 0x782a;

const MODS_FROM = 0x0100;
const MODS_TO = 0x1fff;
const LAYER_TAP_FROM = 0x4000;
const LAYER_TAP_TO = 0x4fff;
export const TO = 0x5200;
export const MOMENTARY = 0x5220;
export const TOGGLE = 0x5260;

const layerOf = (code: number, base: number) => (code >= base && code < base + 0x20 ? code - base : null);

/** Whether a key on `layer` of a keyboard with `layers` layers may be set to `code`. */
export function assignable(code: number, layer: number, layers: number): boolean {
  if (code === NO || basic(code) || media(code) || lighting(code)) return true;
  if (code === TRANSPARENT) return layer > 0;
  if (code >= MODS_FROM && code <= MODS_TO) return ((code >> 8) & 0x0f) !== 0 && plain(code & 0xff);
  if (code >= LAYER_TAP_FROM && code <= LAYER_TAP_TO) return ((code >> 8) & 0x0f) < layers && plain(code & 0xff);
  for (const base of [TO, MOMENTARY, TOGGLE]) {
    const target = layerOf(code, base);
    if (target !== null) return target < layers;
  }
  return false;
}

/** Modifier bits in a shortcut: Ctrl, Shift, Alt, Windows. */
export const MODS = [
  { bit: 0x01, label: "Ctrl", short: "Ctrl" },
  { bit: 0x02, label: "Shift", short: "Shift" },
  { bit: 0x04, label: "Alt", short: "Alt" },
  { bit: 0x08, label: "Windows", short: "Win" },
] as const;

export const shortcut = (mods: number, key: number) => ((mods & 0x1f) << 8) | key;

const MEDIA: Record<number, [string, string]> = {
  0xa5: ["Power", "System power"],
  0xa6: ["Sleep", "System sleep"],
  0xa7: ["Wake", "System wake"],
  0xa8: ["Mute", "Mute"],
  0xa9: ["Vol+", "Volume up"],
  0xaa: ["Vol−", "Volume down"],
  0xab: ["Next", "Next track"],
  0xac: ["Prev", "Previous track"],
  0xad: ["Stop", "Stop"],
  0xae: ["Play", "Play or pause"],
  0xaf: ["Player", "Media player"],
  0xb0: ["Eject", "Eject"],
  0xb1: ["Mail", "Mail"],
  0xb2: ["Calc", "Calculator"],
  0xb3: ["Files", "File explorer"],
  0xb4: ["Search", "Web search"],
  0xb5: ["Web", "Browser home"],
  0xb6: ["Web ←", "Browser back"],
  0xb7: ["Web →", "Browser forward"],
  0xb8: ["Web ✕", "Browser stop"],
  0xb9: ["Reload", "Browser refresh"],
  0xba: ["Favs", "Browser favourites"],
  0xbb: ["FF", "Fast forward"],
  0xbc: ["Rew", "Rewind"],
  0xbd: ["Bri+", "Screen brightness up"],
  0xbe: ["Bri−", "Screen brightness down"],
  0xbf: ["Panel", "Control panel"],
  0xc0: ["Assist", "Assistant"],
  0xc1: ["Mission", "Mission Control"],
  0xc2: ["Launch", "Launchpad"],
};

const LIGHTS: Record<number, [string, string]> = {
  0x7820: ["Light", "Lights on or off"],
  0x7821: ["Effect+", "Next lighting effect"],
  0x7822: ["Effect−", "Previous lighting effect"],
  0x7823: ["Hue+", "Light colour forward"],
  0x7824: ["Hue−", "Light colour back"],
  0x7825: ["Sat+", "Light saturation up"],
  0x7826: ["Sat−", "Light saturation down"],
  0x7827: ["Light+", "Light brightness up"],
  0x7828: ["Light−", "Light brightness down"],
  0x7829: ["Speed+", "Effect speed up"],
  0x782a: ["Speed−", "Effect speed down"],
};

const EXTRA: Record<number, [string, string]> = {
  0x53: ["Num", "Num Lock"],
  0x54: ["/", "Keypad divide"],
  0x55: ["*", "Keypad multiply"],
  0x56: ["-", "Keypad minus"],
  0x57: ["+", "Keypad plus"],
  0x58: ["Enter", "Keypad Enter"],
  0x63: [".", "Keypad point"],
  0x65: ["Menu", "Menu"],
};

function basicDescribe(code: number): [string, string] {
  if (code >= 0x59 && code <= 0x62) {
    const d = code === 0x62 ? "0" : String(code - 0x58);
    return [d, `Keypad ${d}`];
  }
  if (code >= 0x68 && code <= 0x73) {
    const f = `F${code - 0x68 + 13}`;
    return [f, f];
  }
  if (EXTRA[code]) return EXTRA[code];
  const label = keyLabel(code);
  return label === "?" ? [`${code.toString(16)}`, `Key 0x${code.toString(16)}`] : [label, keyName(code)];
}

const layerName = (layers: string[] | undefined, n: number) => layers?.[n] ?? `layer ${n + 1}`;

/** [label printed on the key, name for messages and screen readers]. */
export function describeCode(code: number, layers?: string[]): [string, string] {
  if (code === NO) return ["Off", "Does nothing"];
  if (code === TRANSPARENT) return ["", `Same as ${layerName(layers, 0)}`];
  if (basic(code)) return basicDescribe(code);
  if (MEDIA[code]) return MEDIA[code];
  if (LIGHTS[code]) return LIGHTS[code];
  if (code >= MODS_FROM && code <= MODS_TO) {
    const mods = (code >> 8) & 0x0f;
    const [kl, kn] = basicDescribe(code & 0xff);
    const on = MODS.filter((m) => mods & m.bit);
    return [`${on.map((m) => m.short).join("+")}+${kl}`, `${on.map((m) => m.label).join("+")}+${kn}`];
  }
  if (code >= LAYER_TAP_FROM && code <= LAYER_TAP_TO) {
    const [kl, kn] = basicDescribe(code & 0xff);
    return [kl, `${kn} when tapped, ${layerName(layers, (code >> 8) & 0x0f)} when held`];
  }
  const mo = layerOf(code, MOMENTARY);
  if (mo !== null) return ["Fn", `Hold for ${layerName(layers, mo)}`];
  const tg = layerOf(code, TOGGLE);
  if (tg !== null) return [`TG${tg + 1}`, `Toggle ${layerName(layers, tg)}`];
  const to = layerOf(code, TO);
  if (to !== null) return [`L${to + 1}`, `Switch to ${layerName(layers, to)}`];
  if ((code & 0xff00) === 0x5700 && (code & 0xff) < 40) return ["MT", "Mod-tap or toggle"];
  if (code >= 0x7e05 && code < 0x7e05 + 20) return ["DKS", "DKS"];
  return ["Func", "One of the keyboard’s own functions"];
}

export const codeLabel = (code: number, layers?: string[]) => describeCode(code, layers)[0];
export const codeName = (code: number, layers?: string[]) => describeCode(code, layers)[1];

const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

export type GroupId = "keys" | "symbols" | "function" | "navigation" | "modifiers" | "media" | "lighting" | "layers" | "shortcut" | "off";

/** The picker's groups of plain choices. Layers, shortcut and off are built on the tab. */
export const GROUPS: { id: GroupId; title: string; codes: number[] }[] = [
  { id: "keys", title: "Letters and numbers", codes: [...range(0x04, 0x1d), ...range(0x1e, 0x27)] },
  {
    id: "symbols",
    title: "Symbols and editing",
    codes: [0x29, 0x2b, 0x39, 0x2c, 0x28, 0x2a, ...range(0x2d, 0x38).filter((c) => c !== 0x32), 0x65],
  },
  { id: "function", title: "Function keys", codes: [...range(0x3a, 0x45), ...range(0x68, 0x73)] },
  { id: "navigation", title: "Navigation and keypad", codes: [...range(0x46, 0x52), ...range(0x53, 0x63)] },
  { id: "modifiers", title: "Modifiers", codes: range(0xe0, 0xe7) },
  { id: "media", title: "Media and system", codes: [...range(0xa8, 0xc2), 0xa5, 0xa6] },
  { id: "lighting", title: "Lighting", codes: range(0x7820, 0x782a) },
];

/** Layer keys a key on `current` can be: hold, toggle or switch to each other layer. */
export function layerChoices(layers: string[], current: number): number[] {
  const out: number[] = [];
  layers.forEach((_, n) => {
    if (n === current) return;
    out.push(MOMENTARY + n, TOGGLE + n, TO + n);
  });
  return out;
}

const EVENT_CODES: Record<string, number> = {
  Enter: 0x28, Escape: 0x29, Backspace: 0x2a, Tab: 0x2b, Space: 0x2c, Minus: 0x2d, Equal: 0x2e,
  BracketLeft: 0x2f, BracketRight: 0x30, Backslash: 0x31, Semicolon: 0x33, Quote: 0x34,
  Backquote: 0x35, Comma: 0x36, Period: 0x37, Slash: 0x38, CapsLock: 0x39, PrintScreen: 0x46,
  ScrollLock: 0x47, Pause: 0x48, Insert: 0x49, Home: 0x4a, PageUp: 0x4b, Delete: 0x4c, End: 0x4d,
  PageDown: 0x4e, ArrowRight: 0x4f, ArrowLeft: 0x50, ArrowDown: 0x51, ArrowUp: 0x52, NumLock: 0x53,
  NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadSubtract: 0x56, NumpadAdd: 0x57, NumpadEnter: 0x58,
  Numpad0: 0x62, NumpadDecimal: 0x63, IntlBackslash: 0x64, ContextMenu: 0x65,
  ControlLeft: 0xe0, ShiftLeft: 0xe1, AltLeft: 0xe2, MetaLeft: 0xe3,
  ControlRight: 0xe4, ShiftRight: 0xe5, AltRight: 0xe6, MetaRight: 0xe7,
  AudioVolumeMute: 0xa8, AudioVolumeUp: 0xa9, AudioVolumeDown: 0xaa, MediaTrackNext: 0xab,
  MediaTrackPrevious: 0xac, MediaStop: 0xad, MediaPlayPause: 0xae,
};

/**
 * The keycode for a key pressed in the app (a KeyboardEvent's `code`), for "Press a key". Only
 * the chosen code is sent to the service, never what was typed.
 */
export function codeFromEvent(eventCode: string): number | null {
  const letter = /^Key([A-Z])$/.exec(eventCode);
  if (letter) return 0x04 + letter[1].charCodeAt(0) - 65;
  const digit = /^Digit([0-9])$/.exec(eventCode);
  if (digit) return digit[1] === "0" ? 0x27 : 0x1e + Number(digit[1]) - 1;
  const numpad = /^Numpad([1-9])$/.exec(eventCode);
  if (numpad) return 0x59 + Number(numpad[1]) - 1;
  const f = /^F([0-9]{1,2})$/.exec(eventCode);
  if (f) {
    const n = Number(f[1]);
    if (n >= 1 && n <= 12) return 0x3a + n - 1;
    if (n >= 13 && n <= 24) return 0x68 + n - 13;
  }
  return EVENT_CODES[eventCode] ?? null;
}
