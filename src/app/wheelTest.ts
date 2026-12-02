/**
 * The wheel's test views, as pure functions so they can be tested: how many rev lights the gas
 * pedal lights, which arms of the D-pad a hat direction presses, and how far a pedal has gone.
 */

/** Rev lights lit for a gas pedal pressed this far (0 to 1): evenly spaced, all of them only at the end. */
export function lightsForGas(value: number, leds: number): number {
  if (!(value > 0)) return 0;
  return Math.min(leds, Math.floor(value * (leds + 1)));
}

export type Arm = "up" | "right" | "down" | "left";

/** The D-pad arms a hat direction presses (0 up, clockwise in eighths): a diagonal presses two. */
export function hatArms(hat: number | null): Arm[] {
  if (hat === null || hat < 0 || hat > 7) return [];
  const arms: Arm[] = [];
  if (hat === 7 || hat <= 1) arms.push("up");
  if (hat >= 1 && hat <= 3) arms.push("right");
  if (hat >= 3 && hat <= 5) arms.push("down");
  if (hat >= 5 && hat <= 7) arms.push("left");
  return arms;
}

/** The lowest and highest a pedal has read since the view opened (0 to 1). */
export interface Reach {
  low: number;
  high: number;
}

/** Widens each pedal's reach with a new reading; returns the same object when nothing changed. */
export function widen(reach: Record<string, Reach>, pedals: { name: string; value: number }[]): Record<string, Reach> {
  let next = reach;
  for (const { name, value } of pedals) {
    const was = reach[name];
    if (was && value >= was.low && value <= was.high) continue;
    if (next === reach) next = { ...reach };
    next[name] = was ? { low: Math.min(was.low, value), high: Math.max(was.high, value) } : { low: value, high: value };
  }
  return next;
}

/** Whether a pedal has gone from fully up to fully down (within 1%). */
export function fullTravel(r: Reach | undefined): boolean {
  return !!r && r.low <= 0.01 && r.high >= 0.99;
}
