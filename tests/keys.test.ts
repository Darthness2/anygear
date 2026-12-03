import assert from "node:assert/strict";
import { test } from "node:test";
import { keyLabel, keyName, layoutKeys, listOf, mm, pairPartners } from "../src/app/keys.ts";

// The RS7 Air's base layer, as the keyboard reports it (0 = no key at that position).
const RS7_AIR = [
  [0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x49, 0x4c],
  [0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, 0x4d],
  [0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31, 0x4b],
  [0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x00, 0x28, 0x4e],
  [0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5, 0x00, 0x52, 0x00],
  [0xe0, 0xe3, 0xe2, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0xe6, 0x5221, 0x00, 0x50, 0x51, 0x4f],
];

const keys = RS7_AIR.flatMap((row, r) => row.map((code, c) => ({ row: r, col: c, code }))).filter((k) => k.code !== 0);

test("labels keys the way they are printed", () => {
  assert.equal(keyLabel(0x1a), "W");
  assert.equal(keyLabel(0x27), "0");
  assert.equal(keyLabel(0x45), "F12");
  assert.equal(keyLabel(0x52), "↑");
  assert.equal(keyLabel(0x5221), "Fn");
  assert.equal(keyName(0xe1), "Left Shift");
  assert.equal(keyName(0x2c), "Space");
});

test("lays out the RS7 Air as a 75% board", () => {
  const { keys: placed, width, rows } = layoutKeys(keys);
  assert.equal(placed.length, 81);
  assert.equal(rows, 6);
  assert.equal(width, 16);
  const at = (code: number) => placed.find((k) => k.code === code)!;
  // Arrows on the right edge, up above down.
  assert.equal(at(0x4f).x + at(0x4f).w, 16);
  assert.equal(at(0x52).x, at(0x51).x);
  assert.equal(at(0x52).y + 1, at(0x51).y);
  // Space bar after three 1.25u modifiers.
  assert.equal(at(0x2c).x, 3.75);
  assert.equal(at(0x2c).w, 6.25);
  // Every row of the main block ends where the next begins.
  assert.equal(at(0x2a).x + at(0x2a).w, at(0x4d).x);
  // The function row is spread to the full width, in groups, its last key over End.
  assert.equal(at(0x4c).x, at(0x4d).x);
  assert.equal(at(0x3a).x, 1.25);
});

test("formats depths in millimetres", () => {
  assert.equal(mm(500), "0.50");
  assert.equal(mm(50), "0.05");
  assert.equal(mm(1), "0.001");
  assert.equal(mm(3300), "3.30");
});

test("pair partners are the other keys of chosen keys' snap tap pairs", () => {
  const a = { row: 3, col: 1 };
  const d = { row: 3, col: 3 };
  const q = { row: 2, col: 1 };
  const e = { row: 2, col: 3 };
  const pairs = [
    { first: a, second: d },
    { first: q, second: e },
  ];
  assert.deepEqual(pairPartners([a], pairs), [d]);
  assert.deepEqual(pairPartners([d, e], pairs), [a, q]);
  assert.deepEqual(pairPartners([a, d], pairs), [], "both chosen: nothing extra");
  assert.deepEqual(pairPartners([{ row: 0, col: 0 }], pairs), []);
});

test("names are listed the way people say them", () => {
  assert.equal(listOf([]), "");
  assert.equal(listOf(["A"]), "A");
  assert.equal(listOf(["A", "D"]), "A and D");
  assert.equal(listOf(["A", "D", "Q"]), "A, D and Q");
});
