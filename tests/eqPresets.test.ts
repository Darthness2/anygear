import assert from "node:assert/strict";
import { test } from "node:test";
import { curvePath, EQ_PRESETS, presetFor } from "../src/app/eqPresets.ts";

const TEN = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

test("presets fit any equaliser's bands and range", () => {
  const bass = EQ_PRESETS.find((p) => p.name === "More bass")!;
  assert.deepEqual(presetFor(bass.gains, TEN, -12, 12), bass.gains);
  // A headset with five bands of its own and a small range.
  assert.deepEqual(presetFor(bass.gains, [20, 125, 500, 2000, 20000], -3, 3), [3, 3, 0, 0, 0]);
  for (const p of EQ_PRESETS) assert.ok(presetFor(p.gains, [80, 240, 750, 2200, 6600], -7, 7).every((g) => Number.isInteger(g) && Math.abs(g) <= 7));
});

test("every preset is different, so only one shows as chosen", () => {
  for (const bands of [TEN, [80, 240, 750, 2200, 6600]]) {
    assert.equal(new Set(EQ_PRESETS.map((p) => presetFor(p.gains, bands, -7, 7).join())).size, EQ_PRESETS.length);
  }
});

test("the curve starts at the first band's gain and ends at the last's", () => {
  const path = curvePath([0, 12, -12], -12, 12);
  assert.ok(path.startsWith("M0 50L0.5 50"));
  assert.ok(path.endsWith("L3 100"));
});
