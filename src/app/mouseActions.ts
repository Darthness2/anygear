/**
 * What a mouse button can do and how each action reads, plus the checks the Buttons tab and the
 * DPI steps card make before sending anything. The service checks the same things again
 * (crates/anygear-core/src/logitech_onboard.rs); the media keys are shared through
 * tests/fixtures/mouse_media.json so both sides offer the same list. Pure, so it can be tested.
 */
import { MODS } from "./keycodes.ts";
import { keyName } from "./keys.ts";
import type { ButtonAction, DpiAction, MouseButton } from "./types.ts";

export const MOUSE_ACTIONS: { button: number; name: string }[] = [
  { button: 1, name: "Left click" },
  { button: 2, name: "Right click" },
  { button: 3, name: "Middle click" },
  { button: 4, name: "Back" },
  { button: 5, name: "Forward" },
];

export const DPI_ACTIONS: { action: DpiAction; name: string }[] = [
  { action: "up", name: "DPI up" },
  { action: "down", name: "DPI down" },
  { action: "cycle", name: "Cycle DPI steps" },
  { action: "default", name: "Starting DPI step" },
  { action: "shift", name: "DPI shift while held" },
];

/** Media and system keys a button may send (HID consumer usages), in the order offered. */
export const MEDIA_KEYS: { usage: number; name: string }[] = [
  { usage: 0x00cd, name: "Play or pause" },
  { usage: 0x00b5, name: "Next track" },
  { usage: 0x00b6, name: "Previous track" },
  { usage: 0x00b7, name: "Stop" },
  { usage: 0x00e2, name: "Mute" },
  { usage: 0x00e9, name: "Volume up" },
  { usage: 0x00ea, name: "Volume down" },
  { usage: 0x006f, name: "Brightness up" },
  { usage: 0x0070, name: "Brightness down" },
  { usage: 0x0224, name: "Browser back" },
  { usage: 0x0225, name: "Browser forward" },
  { usage: 0x0223, name: "Browser home" },
  { usage: 0x0221, name: "Search" },
  { usage: 0x018a, name: "Mail" },
  { usage: 0x0192, name: "Calculator" },
  { usage: 0x0194, name: "File explorer" },
];

export const LEFT_CLICK: ButtonAction = { kind: "mouse", button: 1 };

export function sameAction(a: ButtonAction, b: ButtonAction): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

const plainKey = (key: number) => (key >= 0x04 && key <= 0xa4) || (key >= 0xe0 && key <= 0xe7);

/** Whether AnyGear lets a button be given this action; mirrors `action_allowed` in the service. */
export function actionAllowed(a: ButtonAction): boolean {
  switch (a.kind) {
    case "mouse":
      return a.button >= 1 && a.button <= 5;
    case "key":
      return (a.key === 0 && a.modifiers !== 0) || plainKey(a.key);
    case "media":
      return MEDIA_KEYS.some((m) => m.usage === a.usage);
    case "dpi":
    case "off":
      return true;
    case "other":
      return false;
  }
}

/** Modifier names held with a key, left-hand bits first ("Ctrl+Shift"). Right-hand ones count the same. */
function modifierNames(bits: number): string[] {
  const merged = (bits | (bits >> 4)) & 0x0f;
  return MODS.filter((m) => merged & m.bit).map((m) => m.label);
}

/** What a button does, in a few words. */
export function actionName(a: ButtonAction): string {
  switch (a.kind) {
    case "mouse":
      return MOUSE_ACTIONS.find((m) => m.button === a.button)?.name ?? `Mouse button ${a.button}`;
    case "key": {
      const parts = modifierNames(a.modifiers);
      if (a.key !== 0) parts.push(keyName(a.key));
      return parts.join("+") || "Nothing";
    }
    case "media":
      return MEDIA_KEYS.find((m) => m.usage === a.usage)?.name ?? "A media key";
    case "dpi":
      return DPI_ACTIONS.find((d) => d.action === a.action)?.name ?? "DPI";
    case "off":
      return "Nothing";
    case "other":
      return "Something set elsewhere (kept)";
  }
}

/** Whether giving `index` this action still leaves a button that clicks left. */
export function keepsLeftClick(buttons: MouseButton[], index: number, action: ButtonAction): boolean {
  return buttons.some((b, i) => sameAction(i === index ? action : b.action, LEFT_CLICK));
}

/** Modifier bit for a modifier key's HID usage (0xE0 left Ctrl to 0xE7 right Windows). */
export function modifierBit(usage: number): number {
  return usage >= 0xe0 && usage <= 0xe7 ? 1 << (usage - 0xe0) : 0;
}

/** The nearest DPI the mouse takes: within its range, on its step. */
export function snapDpi(value: number, min: number, max: number, step: number): number {
  const s = Math.max(1, step);
  const v = Math.min(max, Math.max(min, value));
  return Math.min(max, min + Math.round((v - min) / s) * s);
}

export interface Stages {
  stages: number[];
  default: number;
  shift: number;
}

/** Whether a set of DPI steps can be saved: one to five steps, each one the mouse takes, and
 *  the starting and shift steps among them. */
export function stagesValid(s: Stages, min: number, max: number, step: number): boolean {
  const n = s.stages.length;
  return (
    n >= 1 &&
    n <= 5 &&
    s.default >= 0 &&
    s.default < n &&
    s.shift >= 0 &&
    s.shift < n &&
    s.stages.every((d) => snapDpi(d, min, max, step) === d)
  );
}

/** Removes step `i`, keeping the starting and shift steps on the same DPI where they can. */
export function removeStage(s: Stages, i: number): Stages {
  const stages = s.stages.filter((_, j) => j !== i);
  const fix = (k: number) => (k === i ? Math.min(i, stages.length - 1) : k > i ? k - 1 : k);
  return { stages, default: Math.max(0, fix(s.default)), shift: Math.max(0, fix(s.shift)) };
}
