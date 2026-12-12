import { test } from "node:test";
import assert from "node:assert/strict";
import { curvePath, levels, lutFileName, MODES } from "../src/app/ffbRun.ts";

test("a run rises to full force, each strength both ways, as the service does", () => {
  assert.deepEqual(levels(2), [0.5, -0.5, 1, -1]);
  const run = levels(MODES.quick.strengths);
  assert.equal(run.length, MODES.quick.strengths * 2);
  assert.equal(Math.abs(run[run.length - 1]), 1);
  assert.equal(levels(5000).length, 400, "capped as the service caps it");
});

test("the file is named after the wheel", () => {
  assert.equal(lutFileName("Logitech G29 Driving Force"), "logitech-g29-driving-force.lut");
  assert.equal(lutFileName("***"), "wheel.lut");
});

test("curves are drawn with y going up", () => {
  assert.equal(curvePath([[0, 0], [1, 1]], 100), "M0.0 100.0 L100.0 0.0");
});
