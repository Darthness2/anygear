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

/** A LUT file already in a game's settings folder (desktop app only), as the shell finds it. */
export interface GameLut {
  game: GameStatus["game"];
  file: string;
  /** The file's lines; null when it is too big to be a LUT. */
  text: string | null;
  /** The game uses this one. */
  active: boolean;
  /** AnyGear made it. */
  ours: boolean;
  /** The copy AnyGear kept of what it replaced. */
  backup: boolean;
}

/** A LUT AnyGear made, kept on this computer so it can be seen and used again. */
export interface SavedLut {
  id: string;
  /** A name the person gave it. */
  name?: string;
  /** The wheel's name. */
  wheel: string;
  /** When it was made (ISO 8601). */
  made: string;
  mode: Mode;
  dead_zone: number;
  clipped: boolean;
  noisy: boolean;
  text: string;
}

/** The most LUTs kept; the oldest go first. */
export const MAX_SAVED = 20;

/** Adds a LUT to the kept ones, newest first. */
export function addSaved(list: SavedLut[], lut: SavedLut): SavedLut[] {
  return [lut, ...list.filter((l) => l.id !== lut.id)].slice(0, MAX_SAVED);
}

/** The kept LUTs from storage; anything that doesn't look like one is dropped. */
export function readSaved(raw: string | null): SavedLut[] {
  try {
    const list: unknown = JSON.parse(raw ?? "[]");
    if (!Array.isArray(list)) return [];
    return list
      .filter(
        (l): l is SavedLut =>
          !!l && typeof l.id === "string" && typeof l.text === "string" && typeof l.made === "string" && parseLut(l.text) !== null,
      )
      .map(
        (l): SavedLut => ({
          id: l.id,
          ...(typeof l.name === "string" && l.name.trim() ? { name: l.name.trim().slice(0, 60) } : {}),
          wheel: String(l.wheel ?? ""),
          made: l.made,
          mode: l.mode === "precise" ? "precise" : "quick",
          dead_zone: Number(l.dead_zone) || 0,
          clipped: l.clipped === true,
          noisy: l.noisy === true,
          text: l.text,
        }),
      )
      .slice(0, MAX_SAVED);
  } catch {
    return [];
  }
}

/**
 * The points of a LUT file, scaled to 0 to 1 both ways: `x|y` lines, any tool's (some use 0 to
 * 100, or put comments and blank lines in). Null when there are fewer than two points.
 */
export function parseLut(text: string): [number, number][] | null {
  const points: [number, number][] = [];
  for (const line of text.split(/\r?\n/)) {
    const [a, b] = line.split(/[;#]/)[0].split("|");
    if (b === undefined) continue;
    const x = Number(a.trim());
    const y = Number(b.trim());
    if (a.trim() === "" || b.trim() === "" || !Number.isFinite(x) || !Number.isFinite(y)) continue;
    points.push([x, y]);
  }
  if (points.length < 2) return null;
  points.sort((p, q) => p[0] - q[0]);
  const maxX = Math.max(...points.map((p) => Math.abs(p[0])));
  const maxY = Math.max(...points.map((p) => Math.abs(p[1])));
  if (maxX <= 0 || maxY <= 0) return null;
  return points.map(([x, y]) => [x / maxX, y / maxY]);
}

/** The curve's value at `x`, between its points. */
function at(points: [number, number][], x: number): number {
  if (x <= points[0][0]) return points[0][1];
  for (let i = 1; i < points.length; i++) {
    const [x1, y1] = points[i];
    if (x <= x1) {
      const [x0, y0] = points[i - 1];
      return x1 === x0 ? y1 : y0 + ((x - x0) / (x1 - x0)) * (y1 - y0);
    }
  }
  return points[points.length - 1][1];
}

/** Two LUT files make the same curve (to within rounding). */
export function sameLut(a: string, b: string): boolean {
  const p = parseLut(a);
  const q = parseLut(b);
  if (!p || !q) return false;
  for (let i = 0; i <= 50; i++) if (Math.abs(at(p, i / 50) - at(q, i / 50)) > 0.003) return false;
  return true;
}

/** How much a LUT lifts light forces: what it sends when the game asks for 10%. */
export function lift(points: [number, number][]): number {
  return at(points, 0.1);
}
