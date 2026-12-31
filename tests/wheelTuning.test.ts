import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { sectionOf, sectionsFor } from "../src/app/sections.ts";
import { LIMIT_ROWS, SHIFT_PRESETS, TUNING_GROUPS, compensated, compensationOf, present, shiftPreset, tuningText, withColor, withEnd } from "../src/app/wheelTuning.ts";

const rows = [...LIMIT_ROWS, ...TUNING_GROUPS.flatMap((g) => g.rows)];

test("names every setting the driver has, and no other", () => {
  const source = readFileSync("crates/anygear-core/src/moza.rs", "utf8");
  const table = source.slice(source.indexOf("const TUNING:"), source.indexOf("impl Tuning"));
  const ids = [...table.matchAll(/(?:base|main)\(\s*"(\w+)"/g)].map((m) => m[1]);
  assert.equal(ids.length, 19);
  assert.deepEqual(rows.map((r) => r.id).sort(), ids.sort());
});

test("shows only what the base answered", () => {
  const settings = [{ id: "damping", value: 20, min: 0, max: 100, step: 1 }];
  assert.deepEqual(TUNING_GROUPS.map((g) => present(g.rows, settings).length), [0, 1, 0]);
});

test("says values in words", () => {
  const text = (id: string, v: number) => tuningText(rows.find((r) => r.id === id)!, v);
  assert.equal(text("damping", 20), "20%");
  assert.equal(text("speed_damping_from", 80), "80 km/h");
  assert.equal(text("interpolation", 0), "Off");
  assert.equal(text("hands_off", 1), "On");
  assert.equal(text("soft_limit", 2), "Hard");
  assert.equal(text("rim_inertia", 2100), "2100");
});

test("centre dead zone compensation is a shape of the force curve", () => {
  assert.deepEqual(compensated(0, [1, 2, 3, 4, 100]), [20, 40, 60, 80, 100]);
  assert.deepEqual(compensated(10, [20, 40, 60, 80, 95]), [30, 55, 75, 90, 95]);
  for (let n = 0; n <= 10; n++) assert.equal(compensationOf(compensated(n, [0, 0, 0, 0, 100])), n);
  assert.equal(compensationOf([10, 40, 60, 80, 100]), null);
});

test("a pedal's minimum stays below its maximum", () => {
  const p = { pedal: "Brake", start: 10, end: 60, reversed: false };
  assert.equal(withEnd(p, "start", 80).start, 59);
  assert.equal(withEnd(p, "end", 5).end, 11);
  assert.equal(withEnd(p, "end", 90).end, 90);
});

test("shift timings and colours", () => {
  for (const [name, points] of SHIFT_PRESETS) assert.equal(shiftPreset(points), name);
  assert.equal(shiftPreset([1, 2]), null);
  const lights = { mode: "revs" as const, brightness: 5, colors: [[1, 1, 1], [2, 2, 2]] as [number, number, number][], shift_points: [] };
  assert.deepEqual(withColor(lights, 1, [9, 9, 9]).colors, [[1, 1, 1], [9, 9, 9]]);
  assert.deepEqual(withColor(lights, null, [9, 9, 9]).colors, [[9, 9, 9], [9, 9, 9]]);
});

test("a MOZA base has its force settings together on one tab", () => {
  const kinds = ["wheel_range", "ffb_strength", "wheel_tuning", "ffb_curve", "live_input", "pedal_ranges", "rim_lights"];
  assert.deepEqual(sectionsFor(kinds).map((s) => s.title), ["Steering", "Pedals", "Buttons and lights", "Force feedback"]);
  assert.equal(sectionOf("ffb_strength", kinds), "ffb");
  assert.equal(sectionOf("ffb_strength", ["wheel_range", "ffb_strength"]), "steering");
});
