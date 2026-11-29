/**
 * Dynamic keystroke (DKS) timelines. A key's travel has four points: ① pressed past the top
 * point, ② pressed past the bottom point, ③ rising back past the bottom point, ④ rising back
 * past the top point. Each action fires at a point (a tap) or holds from one point to a later
 * one. The keyboard stores this as 10 bits (layout from ATK's own app):
 *
 *   bits 0, 3, 6, 9  the action fires at points ① to ④
 *   bits 1, 4, 7     it stays held through the gap after points ① to ③
 *   bits 2, 5        that hold carries on past points ② and ③
 */

/** A tap (`from === to`) or a hold from one point to a later one. Points are 0 to 3. */
export interface Segment {
  from: number;
  to: number;
}

const EVENT = [0, 3, 6, 9];

export const POINTS = ["Starts to press", "Bottoms out", "Starts to rise", "Fully released"];

export function encode(segments: Segment[]): number {
  let bits = 0;
  for (const { from, to } of segments) {
    bits |= 1 << EVENT[from];
    for (let g = from; g < to; g++) {
      bits |= 1 << (EVENT[g] + 1);
      if (g + 1 < to) bits |= (1 << (EVENT[g] + 2)) | (1 << EVENT[g + 1]);
    }
  }
  return bits;
}

export function decode(bits: number): Segment[] {
  const on = (b: number) => ((bits >> b) & 1) === 1;
  const out: Segment[] = [];
  let p = 0;
  while (p < 4) {
    if (!on(EVENT[p])) {
      p++;
      continue;
    }
    let to = p;
    while (to < 3 && on(EVENT[to] + 1)) {
      to++;
      // Held past this point too? Otherwise the hold ends here.
      if (to === 3 || !on(EVENT[to] - 1)) break;
    }
    out.push({ from: p, to });
    // A hold that ends at a point leaves that point free for an action of its own.
    p = to === p ? p + 1 : to;
  }
  return out;
}

/**
 * Clicking a point: on an empty point adds a tap; on a segment's start makes it hold one point
 * longer, and past the last possible point removes it.
 */
export function clickPoint(segments: Segment[], p: number): Segment[] {
  const at = segments.find((s) => s.from === p);
  if (at) {
    const next = segments.filter((s) => s.from > p).map((s) => s.from);
    const limit = Math.min(3, ...next);
    if (at.to < limit) return segments.map((s) => (s === at ? { ...s, to: s.to + 1 } : s));
    return segments.filter((s) => s !== at);
  }
  if (segments.some((s) => s.from < p && s.to > p)) return segments;
  return [...segments, { from: p, to: p }].sort((a, b) => a.from - b.from);
}

/** In words, for screen readers and summaries. */
export function describe(segments: Segment[]): string {
  if (segments.length === 0) return "never";
  const n = (p: number) => ["①", "②", "③", "④"][p];
  return segments.map((s) => (s.from === s.to ? `tap at ${n(s.from)}` : `hold ${n(s.from)} to ${n(s.to)}`)).join(", ");
}
