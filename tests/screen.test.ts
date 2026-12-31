import assert from "node:assert/strict";
import { test } from "node:test";
import { pack, place, toDots } from "../src/app/screen.ts";
import { sectionsFor } from "../src/app/sections.ts";

const grey = (...values: number[]) => values.flatMap((v) => [v, v, v, 255]);

test("solid shading cuts at half brightness, and swapping turns it round", () => {
  const row = grey(0, 100, 128, 255);
  assert.deepEqual([...toDots(row, 4, 1, "solid", false)], [0, 0, 1, 1]);
  assert.deepEqual([...toDots(row, 4, 1, "solid", true)], [1, 1, 0, 0]);
});

test("transparent parts are black", () => {
  assert.deepEqual([...toDots([255, 255, 255, 0], 1, 1, "solid", false)], [0]);
});

test("dots keep a grey's brightness and leave black and white alone", () => {
  const lit = (v: number) => toDots(grey(...Array(128 * 40).fill(v)), 128, 40, "dots", false).reduce((a, b) => a + b, 0) / (128 * 40);
  assert.equal(lit(0), 0);
  assert.equal(lit(255), 1);
  assert.ok(Math.abs(lit(64) - 0.25) < 0.02, String(lit(64)));
});

test("eight dots make a byte, the leftmost in the high bit", () => {
  assert.deepEqual([...pack(Uint8Array.from([1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]))], [0x81, 0x40]);
  assert.equal(pack(new Uint8Array(128 * 40)).length, 640);
});

test("a picture fills the screen or fits whole inside it, centred", () => {
  const screen = { width: 128, height: 40 };
  assert.deepEqual(place({ width: 100, height: 100 }, screen, false), { x: 44, y: 0, width: 40, height: 40 });
  assert.deepEqual(place({ width: 100, height: 100 }, screen, true), { x: 0, y: -44, width: 128, height: 128 });
});

test("a keyboard with a screen gets a Screen tab", () => {
  assert.deepEqual(sectionsFor(["screen"]).map((s) => s.title), ["Screen"]);
});
