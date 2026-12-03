import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { layoutChoices, optionName, packChoices, placeVia, viaLayoutId, type ViaLayout } from "../src/app/viaLayout.ts";

test("finds a VIA keyboard's layout file from its definition", () => {
  assert.equal(viaLayoutId("via-3434-0100"), "3434-0100");
  assert.equal(viaLayoutId("atk-rs7-air"), null);
  assert.equal(viaLayoutId(undefined), null);
});

test("reads layout choices as VIA packs them, the last option lowest", () => {
  // Three options: on/off, three choices (2 bits), on/off.
  assert.deepEqual(layoutChoices([2, 3, 2], 0b1_10_0), [1, 2, 0]);
  assert.deepEqual(layoutChoices([2, 3, 2], 0b0_01_1), [0, 1, 1]);
  assert.deepEqual(layoutChoices([2, 3, 2], null), [0, 0, 0]);
  // A choice past the last one falls back to the first.
  assert.deepEqual(layoutChoices([3], 3), [0]);
});

test("packs layout choices back into the same number", () => {
  assert.equal(packChoices([2, 3, 2], [1, 2, 0]), 0b1_10_0);
  assert.equal(packChoices([2, 3, 2], [0, 1, 1]), 0b0_01_1);
  // Jels60: four on/off options and a bottom row with five choices (3 bits).
  const counts = [2, 2, 2, 2, 5];
  for (const choices of [[1, 1, 1, 1, 4], [0, 0, 0, 0, 0], [1, 0, 1, 0, 2]]) {
    assert.deepEqual(layoutChoices(counts, packChoices(counts, choices)), choices);
  }
});

test("puts spaces back into layout option names", () => {
  assert.equal(optionName("SplitBackspace"), "Split Backspace");
  assert.equal(optionName("ISOEnter"), "ISO Enter");
  assert.equal(optionName("Split_Right_Shift"), "Split Right Shift");
  assert.equal(optionName("7u Spacebar"), "7u Spacebar");
});

test("draws the keys of the choices in use, once each, from 0,0", () => {
  const layout: ViaLayout = {
    o: [2],
    k: [
      [0, 0, 1, 1, 1, 1, -1, 0],
      [0, 1, 2, 1, 2, 1, 0, 0], // a 2u backspace...
      [0, 1, 2, 1, 1, 1, 0, 1], // ...or split in two
      [0, 2, 3, 1, 1, 1, 0, 1],
      [1, 0, 1, 2, 1, 2, -1, 0], // a tall key
    ],
  };
  const codes = new Map([["0:0", 0x29]]);
  const whole = placeVia(layout, 0, codes);
  assert.deepEqual(
    whole.keys.map((k) => [k.row, k.col, k.x, k.y, k.w, k.h, k.code]),
    [
      [0, 0, 0, 0, 1, 1, 0x29],
      [0, 1, 1, 0, 2, 1, 0],
      [1, 0, 0, 1, 1, 2, 0],
    ],
  );
  assert.equal(whole.width, 3);
  assert.equal(whole.rows, 3);
  const split = placeVia(layout, 1, codes);
  assert.deepEqual(
    split.keys.map((k) => [k.row, k.col, k.w]),
    [
      [0, 0, 1],
      [0, 1, 1],
      [0, 2, 1],
      [1, 0, 1],
    ],
  );
});

test("turned keys keep their turning point and widen the board", () => {
  const board = placeVia({ o: [], k: [[0, 0, 0, 0, 1, 1, -1, 0, 90, 0, 0]] }, null, new Map());
  const [k] = board.keys;
  assert.equal(k.r, 90);
  // Turned a quarter about its top left corner, it sits left of where it was drawn.
  assert.equal(k.ox, 0);
  assert.equal(k.x, 1);
  assert.equal(board.width, 1);
  assert.equal(board.rows, 1);
});

test("every bundled VIA keyboard has a layout with keys on its matrix", () => {
  const gate = readFileSync("definitions/via/keyboards.tsv", "utf8")
    .split("\n")
    .filter((l) => l && !l.startsWith("#"))
    .map((l) => l.split("\t"));
  const layouts = JSON.parse(readFileSync("definitions/via/layouts.json", "utf8")) as Record<string, ViaLayout>;
  assert.equal(Object.keys(layouts).length, gate.length);
  for (const [id, rows, cols] of gate) {
    const layout = layouts[id];
    assert.ok(layout && layout.k.length > 0, `${id} has a layout`);
    for (const [row, col] of layout.k) assert.ok(row < Number(rows) && col < Number(cols), `${id} ${row},${col}`);
  }
});
