/**
 * Lighting effects sorted into the groups people look for: still, moving, and those that react
 * to typing. Worked out from what each effect reports and its name. Pure, so it can be tested.
 */
import type { LightEffect } from "./types.ts";

export type EffectGroupId = "still" | "moving" | "reactive";

export interface EffectGroup {
  id: EffectGroupId;
  title: string;
  effects: LightEffect[];
}

const TITLES: Record<EffectGroupId, string> = {
  still: "Still",
  moving: "Moving",
  reactive: "Reacts to typing",
};

/** Effects that hold still. The two rainbows are fixed gradients across the board. */
const STILL_NAMES = new Set(["Off", "Custom", "Static", "Focus", "Up-down rainbow", "Left-right rainbow"]);

/** Effects that light keys as they are pressed. */
const REACTIVE_NAMES = new Set(["Light up on press", "Cross", "Ripple on press", "Rainbow on press"]);

export function effectGroup(effect: LightEffect): EffectGroupId {
  if (REACTIVE_NAMES.has(effect.name) || /\bon press\b/i.test(effect.name)) return "reactive";
  if (effect.per_key || STILL_NAMES.has(effect.name)) return "still";
  return "moving";
}

/** The effects in groups, in page order, each keeping the device's own order. Empty groups are left out. */
export function groupEffects(effects: LightEffect[]): EffectGroup[] {
  return (["still", "moving", "reactive"] as const)
    .map((id) => ({ id, title: TITLES[id], effects: effects.filter((e) => effectGroup(e) === id) }))
    .filter((g) => g.effects.length > 0);
}
