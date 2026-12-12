/**
 * Measuring a wheel's force feedback for a LUT: the force levels of a run and the file's name.
 * Pure, so it can be tested. The service does the measuring and makes the LUT (`ffb.rs`).
 */

/** One measured force level, as the service returns it. */
export interface FfbStep {
  level: number;
  moved: number;
}

/** The correction the service makes from a run. */
export interface FfbLut {
  /** The measured response, cleaned up: [force, response], both 0 to 1. */
  response: [number, number][];
  /** [force the game asks for, force to send], both 0 to 1. */
  points: [number, number][];
  /** The weakest force that moved the wheel, 0 to 1. */
  dead_zone: number;
  /** The file: one `requested|sent` line per point. */
  text: string;
}

/** How many force levels a run measures: about 45 seconds on a wheel. */
export const STEPS = 50;

/** The force levels of a run, weakest first, alternating direction (as the service's `ffb::levels`). */
export function levels(count = STEPS): number[] {
  const n = Math.min(200, Math.max(2, Math.round(count)));
  return Array.from({ length: n }, (_, i) => ((i + 1) % 2 === 0 ? -1 : 1) * ((i + 1) / n));
}

/** A file name for a wheel's LUT, from its name: `logitech-g29-driving-force.lut`. */
export function lutFileName(deviceName: string): string {
  const slug = deviceName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return `${slug || "wheel"}.lut`;
}

/** An SVG path through [x, y] points (0 to 1), drawn in a `size`-wide square with y going up. */
export function curvePath(points: [number, number][], size: number): string {
  return points
    .map(([x, y], i) => `${i === 0 ? "M" : "L"}${(x * size).toFixed(1)} ${((1 - y) * size).toFixed(1)}`)
    .join(" ");
}
