import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { assignable, codeFromEvent, codeName, GROUPS, layerChoices, shortcut } from "../src/app/keycodes.ts";

const fixture = JSON.parse(readFileSync(new URL("./fixtures/keycodes.json", import.meta.url), "utf8")) as {
  layers: number;
  allowed: [number, number, string][];
  refused: [number, number, string][];
};

test("allows and refuses the same codes as the service", () => {
  for (const [layer, code, note] of fixture.allowed) assert.ok(assignable(code, layer, fixture.layers), `${code.toString(16)} ${note}`);
  for (const [layer, code, note] of fixture.refused) assert.ok(!assignable(code, layer, fixture.layers), `${code.toString(16)} ${note}`);
});

test("offers only codes the service accepts", () => {
  for (const g of GROUPS) for (const c of g.codes) assert.ok(assignable(c, 0, 4), `${g.id} ${c.toString(16)}`);
  for (const c of layerChoices(["Windows", "Windows Fn", "Mac", "Mac Fn"], 0)) assert.ok(assignable(c, 0, 4));
});

const LAYERS = ["Windows", "Windows Fn", "Mac", "Mac Fn"];

test("names keys people will see", () => {
  assert.equal(codeName(0x5221, LAYERS), "Hold for Windows Fn");
  assert.equal(codeName(0x5260 + 2, LAYERS), "Toggle Mac");
  assert.equal(codeName(shortcut(0x01 | 0x02, 0x06)), "Ctrl+Shift+C");
  assert.equal(codeName(0xa8), "Mute");
  assert.equal(codeName(0x0001, LAYERS), "Same as Windows");
  assert.equal(codeName(0x0000), "Does nothing");
  assert.equal(codeName(0x7e40), "One of the keyboard’s own functions");
  assert.equal(codeName(0x6a), "F15");
});

test("turns a pressed key into its code", () => {
  assert.equal(codeFromEvent("KeyA"), 0x04);
  assert.equal(codeFromEvent("Digit0"), 0x27);
  assert.equal(codeFromEvent("F13"), 0x68);
  assert.equal(codeFromEvent("ShiftRight"), 0xe5);
  assert.equal(codeFromEvent("Fn"), null);
});
