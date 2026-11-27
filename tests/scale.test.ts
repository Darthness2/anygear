import { test } from "node:test";
import assert from "node:assert/strict";
import { SCALE, fromPosition, nearest, stepFrom, toPosition } from "../src/app/scale.ts";

const DPI = Array.from({ length: 511 }, (_, i) => 100 + i * 50); // 100..25600, as the real Superlight

test("ends of the slider are the ends of the list", () => {
  assert.equal(fromPosition(0, DPI), 100);
  assert.equal(fromPosition(SCALE, DPI), 25600);
  assert.equal(toPosition(100, DPI), 0);
  assert.equal(toPosition(25600, DPI), SCALE);
});

test("everyday values get room on a log scale", () => {
  // 800 DPI sits well into the slider instead of in the first sliver.
  assert.ok(toPosition(800, DPI) > 350 && toPosition(800, DPI) < 400);
  assert.ok(toPosition(3200, DPI) - toPosition(400, DPI) > 350);
});

test("positions round-trip to allowed values", () => {
  for (const v of [400, 800, 1600, 3200, 12800]) assert.equal(fromPosition(toPosition(v, DPI), DPI), v);
});

test("typed values snap to the nearest allowed value", () => {
  assert.equal(nearest(1234, DPI), 1250);
  assert.equal(nearest(50, DPI), 100);
  assert.equal(nearest(99999, DPI), 25600);
});

test("stepping moves one allowed value and stops at the ends", () => {
  assert.equal(stepFrom(800, 1, DPI), 850);
  assert.equal(stepFrom(800, -1, DPI), 750);
  assert.equal(stepFrom(100, -1, DPI), 100);
  assert.equal(stepFrom(25600, 1, DPI), 25600);
});
