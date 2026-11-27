/**
 * A slider position (0 to SCALE) for a list of allowed values, on a logarithmic scale so that
 * everyday values (400 to 3200 DPI) get as much room as the extreme ones.
 */
export const SCALE = 1000;

export function toPosition(value: number, choices: number[]): number {
  const min = choices[0];
  const max = choices[choices.length - 1];
  if (!min || max <= min) return 0;
  const t = (Math.log(value) - Math.log(min)) / (Math.log(max) - Math.log(min));
  return Math.round(Math.min(1, Math.max(0, t)) * SCALE);
}

/** The allowed value nearest to a slider position. */
export function fromPosition(position: number, choices: number[]): number {
  const min = choices[0];
  const max = choices[choices.length - 1];
  if (!min || max <= min) return min ?? 0;
  const t = Math.min(1, Math.max(0, position / SCALE));
  return nearest(Math.exp(Math.log(min) + t * (Math.log(max) - Math.log(min))), choices);
}

/** The allowed value nearest to any number (for typed input). */
export function nearest(target: number, choices: number[]): number {
  let best = choices[0];
  for (const c of choices) if (Math.abs(c - target) < Math.abs(best - target)) best = c;
  return best;
}

/** The allowed value `steps` places away from `value`, clamped to the list. */
export function stepFrom(value: number, steps: number, choices: number[]): number {
  const i = choices.indexOf(nearest(value, choices));
  return choices[Math.min(choices.length - 1, Math.max(0, i + steps))];
}
