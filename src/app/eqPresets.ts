/** Equaliser presets and the curve, shared by headsets' own equalisers and the computer's. */

/** A preset as gains in dB for a ±12 dB equaliser, at each octave from 31 Hz to 16 kHz. */
const OCTAVES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

export const EQ_PRESETS: { name: string; gains: number[] }[] = [
  { name: "Flat", gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { name: "More bass", gains: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] },
  { name: "Clearer voices", gains: [-4, -3, -2, 0, 2, 3, 4, 3, 0, -1] },
  { name: "Footsteps", gains: [-5, -4, -3, -1, 0, 2, 4, 5, 3, 0] },
  { name: "More treble", gains: [0, 0, 0, 0, 0, 1, 2, 4, 5, 5] },
];

/** A preset's gain at any frequency: straight lines between its octaves, flat past the ends. */
function at(gains: number[], hz: number): number {
  const i = OCTAVES.findIndex((o) => o >= hz);
  if (i === 0) return gains[0];
  if (i < 0) return gains[gains.length - 1];
  const t = Math.log2(hz / OCTAVES[i - 1]) / Math.log2(OCTAVES[i] / OCTAVES[i - 1]);
  return gains[i - 1] + (gains[i] - gains[i - 1]) * t;
}

/** A preset for an equaliser with these bands and range, in whole dB. */
export function presetFor(gains: number[], bands: number[], min: number, max: number): number[] {
  // `+ 0` turns -0 into 0.
  return bands.map((hz) => Math.min(max, Math.max(min, Math.round(at(gains, hz)))) + 0);
}

/** A smooth SVG path through one point per band, in a box `bands.length` wide and 100 high. */
export function curvePath(gains: number[], min: number, max: number): string {
  const y = (g: number) => 100 - ((g - min) / (max - min)) * 100;
  const points = gains.map((g, i) => [i + 0.5, y(g)] as const);
  if (points.length === 0) return "";
  const r = (n: number) => Number(n.toFixed(2));
  // Level handles halfway to the next band: the line never goes past a band's own gain.
  return points.reduce((path, [x, v], i) => {
    if (i === 0) return `M0 ${r(v)}L${r(x)} ${r(v)}`;
    const [px, pv] = points[i - 1];
    return `${path}C${r(px + 0.5)} ${r(pv)} ${r(x - 0.5)} ${r(v)} ${r(x)} ${r(v)}`;
  }, "") + `L${gains.length} ${r(points[points.length - 1][1])}`;
}
