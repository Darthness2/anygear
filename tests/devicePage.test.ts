import assert from "node:assert/strict";
import { test } from "node:test";
import { effectGroup, groupEffects } from "../src/app/effects.ts";
import { mostCommon } from "../src/app/keys.ts";
import type { LightEffect } from "../src/app/types.ts";

const E = (id: number, name: string, extra: Partial<LightEffect> = {}): LightEffect => ({
  id,
  name,
  color: false,
  speed: false,
  colorful: false,
  per_key: false,
  ...extra,
});

test("mostCommon finds the value most items share", () => {
  assert.deepEqual(mostCommon([500, 500, 50, 500, 2000, 50]), { value: 500, count: 3 });
  assert.deepEqual(mostCommon(["Off"]), { value: "Off", count: 1 });
});

test("mostCommon breaks ties by first seen, and is null when empty", () => {
  assert.deepEqual(mostCommon([50, 500, 500, 50]), { value: 50, count: 2 });
  assert.equal(mostCommon([]), null);
});

test("effects fall into still, moving and reacts to typing", () => {
  const effects = [
    E(0, "Off"),
    E(1, "Custom", { per_key: true }),
    E(2, "Static", { color: true }),
    E(4, "Up-down rainbow", { color: true }),
    E(6, "Breathing", { color: true, speed: true }),
    E(30, "Digital rain"),
    E(31, "Light up on press", { color: true, speed: true, colorful: true }),
    E(36, "Cross", { color: true, speed: true, colorful: true }),
  ];
  const groups = groupEffects(effects);
  assert.deepEqual(
    groups.map((g) => [g.title, g.effects.map((e) => e.name)]),
    [
      ["Still", ["Off", "Custom", "Static", "Up-down rainbow"]],
      ["Moving", ["Breathing", "Digital rain"]],
      ["Reacts to typing", ["Light up on press", "Cross"]],
    ],
  );
});

test("unknown effects are moving, a per-key effect is still, and empty groups are left out", () => {
  assert.equal(effectGroup(E(99, "Something new", { speed: true })), "moving");
  assert.equal(effectGroup(E(98, "My colours", { per_key: true })), "still");
  assert.equal(effectGroup(E(97, "Sparkle on press")), "reactive");
  assert.deepEqual(
    groupEffects([E(0, "Off"), E(2, "Breathing")]).map((g) => g.id),
    ["still", "moving"],
  );
});
