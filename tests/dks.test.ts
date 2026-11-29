import assert from "node:assert/strict";
import { test } from "node:test";
import { clickPoint, decode, encode } from "../src/app/dks.ts";

// Patterns ATK's own DKS editor produces.
const CASES: [string, { from: number; to: number }[], number][] = [
  ["tap at ①", [{ from: 0, to: 0 }], 0b1],
  ["hold ① to ②", [{ from: 0, to: 1 }], 0b11],
  ["hold ① to ③", [{ from: 0, to: 2 }], 0b11111],
  ["hold ① to ④ (a normal key)", [{ from: 0, to: 3 }], 0xff],
  ["tap at ②", [{ from: 1, to: 1 }], 0b1000],
  ["hold ② to ③", [{ from: 1, to: 2 }], 0b11000],
  ["hold ② to ④", [{ from: 1, to: 3 }], 0xf8],
  ["hold ③ to ④", [{ from: 2, to: 3 }], 0b11000000],
  ["tap at ④", [{ from: 3, to: 3 }], 0x200],
  ["tap at ① and ④", [{ from: 0, to: 0 }, { from: 3, to: 3 }], 0x201],
  ["hold ① to ② then tap at ②", [{ from: 0, to: 1 }, { from: 1, to: 1 }], 0b1011],
];

for (const [name, segments, bits] of CASES) {
  test(`encodes and decodes ${name}`, () => {
    assert.equal(encode(segments), bits);
    assert.deepEqual(decode(bits), segments);
  });
}

test("clicking cycles a point from tap through longer holds to off", () => {
  let s = clickPoint([], 0);
  assert.deepEqual(s, [{ from: 0, to: 0 }]);
  s = clickPoint(s, 0);
  assert.deepEqual(s, [{ from: 0, to: 1 }]);
  s = clickPoint(clickPoint(s, 0), 0);
  assert.deepEqual(s, [{ from: 0, to: 3 }]);
  assert.deepEqual(clickPoint(s, 0), []);
});

test("a hold stops at the next action's point, and points inside a hold can't be clicked", () => {
  const s = [{ from: 0, to: 0 }, { from: 2, to: 2 }];
  const longer = clickPoint(clickPoint(s, 0), 0);
  assert.deepEqual(longer, [{ from: 0, to: 2 }, { from: 2, to: 2 }]);
  assert.deepEqual(clickPoint(longer, 0), [{ from: 2, to: 2 }]);
  assert.deepEqual(clickPoint(longer, 1), longer);
});
