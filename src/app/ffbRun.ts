/**
 * Measuring a wheel's force feedback for a LUT: the force levels of a run and the file's name.
 * Pure, so it can be tested. The service does the measuring and makes the LUT (`ffb.rs`).
 */

/** One measured force level, as the service returns it. */
export interface FfbStep {
  level: number;
  moved: number;
  /** The push reached the end of the wheel's range. */
  clipped?: boolean;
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
  /** Some pushes reached the end of the range, so the strongest forces read low. */
  clipped: boolean;
  /** The measurements disagree more than a still wheel's would. */
  noisy: boolean;
}

/** A racing game AnyGear can put the LUT in (desktop app only), as the shell finds it. */
export interface GameStatus {
  game: "assetto_corsa" | "beamng";
  name: string;
  found: boolean;
  folder: string | null;
  /** The LUT the game will use, if any. */
  active: string | null;
  /** The LUT in use is one AnyGear put there. */
  ours: boolean;
  notes: string[];
  can_remove: boolean;
}

/** How thorough a run is: strengths measured, each both ways. */
export const MODES = {
  quick: { strengths: 25, label: "Quick", time: "about 45 seconds" },
  precise: { strengths: 60, label: "Precise", time: "about 2 minutes" },
} as const;
export type Mode = keyof typeof MODES;

/** The force levels of a run over `strengths`, weakest first, each once each way (as the service's `ffb::levels`). */
export function levels(strengths: number = MODES.quick.strengths): number[] {
  const n = Math.min(200, Math.max(2, Math.round(strengths)));
  return Array.from({ length: n }, (_, i) => (i + 1) / n).flatMap((l) => [l, -l]);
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
