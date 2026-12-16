/**
 * Software macros in the app: how steps read, recording key presses in the AnyGear window, and
 * the checks the service makes again before keeping a macro
 * (crates/anygear-core/src/macros.rs). Pure, so it can be tested.
 */
import { codeFromEvent } from "./keycodes.ts";
import { keyName } from "./keys.ts";

export type MacroStep =
  | { kind: "key_down"; key: number }
  | { kind: "key_up"; key: number }
  | { kind: "mouse_down"; button: number }
  | { kind: "mouse_up"; button: number }
  | { kind: "wait"; ms: number };

export type Repeat = "once" | "toggle";

/** Mirrors `anygear_core::macros::Macro`. */
export interface Macro {
  name: string;
  /** F13 (0x68) to F24 (0x73); null until one is picked. */
  trigger: number | null;
  repeat: Repeat;
  steps: MacroStep[];
}

/** What `macros.list` returns. */
export interface MacroList {
  macros: Macro[];
  /** Why macros can't be played on this computer; null when they can. */
  problem: string | null;
}

export const F13 = 0x68;
export const TRIGGERS = Array.from({ length: 12 }, (_, i) => F13 + i);
export const MAX_STEPS = 500;
export const MAX_WAIT = 60_000;

export const BUTTONS: { button: number; name: string }[] = [
  { button: 1, name: "Left click" },
  { button: 2, name: "Right click" },
  { button: 3, name: "Middle click" },
  { button: 4, name: "Back button" },
  { button: 5, name: "Forward button" },
];

/** Keys a macro may press; mirrors `key_allowed` in the service (no trigger or system keys). */
export function keyAllowed(key: number): boolean {
  return (key >= 0x04 && key <= 0x65) || (key >= 0xe0 && key <= 0xe7);
}

export function triggerName(key: number): string {
  return `F${key - F13 + 13}`;
}

/** A step in a few words. */
export function stepName(s: MacroStep): string {
  switch (s.kind) {
    case "key_down":
      return `Press ${keyName(s.key)}`;
    case "key_up":
      return `Release ${keyName(s.key)}`;
    case "mouse_down":
      return `Press ${BUTTONS.find((b) => b.button === s.button)?.name.toLowerCase() ?? "a mouse button"}`;
    case "mouse_up":
      return `Release ${BUTTONS.find((b) => b.button === s.button)?.name.toLowerCase() ?? "a mouse button"}`;
    case "wait":
      return `Wait ${s.ms} ms`;
  }
}

/** Why the service would refuse this macro, in words for people; null when it's fine. */
export function macroProblem(m: Macro): string | null {
  const name = m.name.trim();
  if (!name || name.length > 40) return "Give the macro a name of up to 40 characters.";
  if (m.steps.length === 0) return "The macro is empty. Record something first.";
  if (m.steps.length > MAX_STEPS) return "That macro is too long: 500 steps at most.";
  for (const s of m.steps) {
    if ((s.kind === "key_down" || s.kind === "key_up") && !keyAllowed(s.key)) return "The macro has a key AnyGear can't press.";
    if (s.kind === "wait" && (s.ms < 0 || s.ms > MAX_WAIT)) return "A wait can be 60 seconds at most.";
  }
  if (m.repeat === "toggle" && !m.steps.some((s) => s.kind === "wait" && s.ms >= 10)) {
    return "A macro that repeats needs a wait in it, so it can't flood the computer.";
  }
  return null;
}

/** Keys and buttons pressed but never released: playing lets go of them at the end anyway. */
export function leftHeld(steps: MacroStep[]): string[] {
  const held = new Map<string, string>();
  for (const s of steps) {
    if (s.kind === "key_down") held.set(`k${s.key}`, keyName(s.key));
    if (s.kind === "key_up") held.delete(`k${s.key}`);
    if (s.kind === "mouse_down") held.set(`b${s.button}`, BUTTONS.find((b) => b.button === s.button)?.name ?? "a button");
    if (s.kind === "mouse_up") held.delete(`b${s.button}`);
  }
  return [...held.values()];
}

/**
 * Records key presses in the AnyGear window. Each press or release after the first is preceded
 * by the time since the last one, rounded to 10 ms, when `timing` is on. Held keys repeating
 * and keys a macro can't press are left out.
 */
export class Recorder {
  steps: MacroStep[] = [];
  private last: number | null = null;
  private down = new Set<number>();
  private timing: boolean;
  constructor(timing: boolean) {
    this.timing = timing;
  }

  /** Returns true when the event was recorded (so the page should swallow it). */
  key(code: string, down: boolean, at: number, repeat = false): boolean {
    const key = codeFromEvent(code);
    if (key === null || !keyAllowed(key)) return false;
    if (repeat || (down && this.down.has(key)) || (!down && !this.down.has(key))) return true;
    if (this.timing && this.last !== null) {
      const ms = Math.min(MAX_WAIT, Math.round((at - this.last) / 10) * 10);
      if (ms > 0) this.steps.push({ kind: "wait", ms });
    }
    this.last = at;
    if (down) this.down.add(key);
    else this.down.delete(key);
    this.steps.push({ kind: down ? "key_down" : "key_up", key });
    return true;
  }

  /** Stops: keys still held are released, so the macro never leaves one down. */
  finish(): MacroStep[] {
    for (const key of this.down) this.steps.push({ kind: "key_up", key });
    this.down.clear();
    return this.steps.slice(0, MAX_STEPS);
  }
}

/** A click as two steps with a short wait, for "Add a click". */
export function click(button: number): MacroStep[] {
  return [{ kind: "mouse_down", button }, { kind: "wait", ms: 20 }, { kind: "mouse_up", button }];
}

/** The first trigger key no macro uses, or null when all twelve are taken. */
export function freeTrigger(macros: Macro[], except?: string): number | null {
  return TRIGGERS.find((t) => !macros.some((m) => m.trigger === t && m.name !== except)) ?? null;
}
