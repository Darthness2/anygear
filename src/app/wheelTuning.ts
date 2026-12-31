import type { PedalRange, RimLights, Rgb, TuningSetting } from "./types.ts";

/** What each of a wheel base's own settings is called and does. Pure, so it can be tested. */

interface Common {
  id: string;
  title: string;
  note: string;
}
export type TuningRow = Common &
  ({ control: "slider"; unit?: string; zero?: string } | { control: "switch" } | { control: "choice"; choices: string[] });

/** On the Steering tab, beside the rotation range. */
export const LIMIT_ROWS: TuningRow[] = [
  { id: "soft_limit", title: "Soft limit strength", note: "How firmly the wheel stops at the end of its rotation range.", control: "choice", choices: ["Soft", "Middle", "Hard"] },
  { id: "soft_limit_game", title: "Keep game forces at the limit", note: "Lets the game’s force feedback through while the wheel is against its limit.", control: "switch" },
];

export const TUNING_GROUPS: { title: string; note: string; rows: TuningRow[] }[] = [
  {
    title: "Wheelbase response",
    note: "How the base turns a game’s forces into movement.",
    rows: [
      { id: "torque_limit", title: "Maximum torque", note: "The most force the base will ever use, whatever the game asks for.", control: "slider", unit: "%" },
      { id: "interpolation", title: "Force feedback interpolation", note: "Smooths the steps between a game’s forces. Higher is smoother but less sharp.", control: "slider", zero: "Off" },
      { id: "max_speed", title: "Maximum wheel speed", note: "How fast the wheel may turn by itself.", control: "slider", unit: "%" },
      { id: "rim_inertia", title: "Steering wheel inertia", note: "Match it to the wheel you have on, so hands-off protection can tell when you let go. A heavier wheel needs a higher number.", control: "slider" },
      { id: "hands_off", title: "Hands-off protection", note: "Calms the wheel when you let go of it, so it doesn’t swing by itself.", control: "switch" },
      { id: "ffb_reverse", title: "Reverse force feedback", note: "Only for games that push the wheel the wrong way.", control: "switch" },
      { id: "full_power", title: "Performance output", note: "Reserved keeps some power back; Full uses all of it.", control: "choice", choices: ["Reserved", "Full"] },
    ],
  },
  {
    title: "Base effects",
    note: "Always on, in every game.",
    rows: [
      { id: "damping", title: "Damping", note: "Resistance that grows as the wheel turns faster. Stops it from oscillating.", control: "slider", unit: "%" },
      { id: "friction", title: "Friction", note: "The same resistance at any speed.", control: "slider", unit: "%" },
      { id: "inertia", title: "Inertia", note: "Makes the wheel feel heavier to start and stop.", control: "slider" },
      { id: "spring", title: "Wheel spring", note: "Pulls the wheel back to the middle.", control: "slider", unit: "%" },
      { id: "speed_damping", title: "Speed-dependent damping", note: "Extra damping as the car goes faster.", control: "slider", unit: "%" },
      { id: "speed_damping_from", title: "Speed-dependent damping starts at", note: "The car’s speed from which it’s added.", control: "slider", unit: "km/h" },
    ],
  },
  {
    title: "Game effects",
    note: "How much of each effect a game sends gets through.",
    rows: [
      { id: "game_spring", title: "Game spring", note: "Centring forces.", control: "slider", unit: "%" },
      { id: "game_damping", title: "Game damping", note: "Resistance to turning.", control: "slider", unit: "%" },
      { id: "game_inertia", title: "Game inertia", note: "Weight.", control: "slider", unit: "%" },
      { id: "game_friction", title: "Game friction", note: "Drag, as on a parked car.", control: "slider", unit: "%" },
    ],
  },
];

/** The rows the base has a setting for, each with it. */
export function present(rows: TuningRow[], settings: TuningSetting[]): { row: TuningRow; setting: TuningSetting }[] {
  return rows.flatMap((row) => {
    const setting = settings.find((s) => s.id === row.id);
    return setting ? [{ row, setting }] : [];
  });
}

/** A value as the page says it: "20%", "80 km/h", "On", "Hard". */
export function tuningText(row: TuningRow, value: number): string {
  if (row.control === "switch") return value ? "On" : "Off";
  if (row.control === "choice") return row.choices[value] ?? String(value);
  if (value === 0 && row.zero) return row.zero;
  return row.unit === "%" ? `${value}%` : row.unit ? `${value} ${row.unit}` : String(value);
}

/** The forces a game asks for, in percent, that the force curve has a point for. */
export const CURVE_INPUTS = [20, 40, 60, 80, 100];
export const MAX_COMPENSATION = 10;

/**
 * The curve that centre dead zone compensation `n` (0 to 10) stands for: small forces are made
 * stronger, so that they're felt around the middle. The strongest point stays as it is.
 */
export function compensated(n: number, points: number[]): number[] {
  return CURVE_INPUTS.map((x, i) => (x === 100 ? (points[i] ?? 100) : Math.floor(x + (n * x * (100 - x)) / 1600 + 0.5)));
}

/** The compensation a curve stands for, null for a curve of its own. */
export function compensationOf(points: number[]): number | null {
  for (let n = 0; n <= MAX_COMPENSATION; n++) if (compensated(n, points).join() === points.join()) return n;
  return null;
}

/** Moves one end of a pedal's range, keeping it before (or after) the other. */
export function withEnd(range: PedalRange, end: "start" | "end", to: number): PedalRange {
  return end === "start"
    ? { ...range, start: Math.max(0, Math.min(to, range.end - 1)) }
    : { ...range, end: Math.min(100, Math.max(to, range.start + 1)) };
}

/** When the first to the last light comes on, in percent of the revs, as Pit House's presets have it. */
export const SHIFT_PRESETS: [string, number[]][] = [
  ["Early", [65, 69, 72, 75, 78, 80, 83, 85, 88, 91]],
  ["Normal", [75, 79, 82, 85, 87, 88, 89, 90, 92, 94]],
  ["Late", [80, 83, 86, 89, 91, 92, 93, 94, 96, 97]],
];

export const shiftPreset = (points: number[]): string | null => SHIFT_PRESETS.find(([, p]) => p.join() === points.join())?.[0] ?? null;

/** The lights with one colour changed, or all of them when `at` is null. */
export const withColor = (lights: RimLights, at: number | null, color: Rgb): RimLights => ({
  ...lights,
  colors: lights.colors.map((c, i) => (at === null || i === at ? color : c)),
});
