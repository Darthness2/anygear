import { test } from "node:test";
import assert from "node:assert/strict";
import { addSaved, curvePath, levels, lift, lutFileName, MAX_SAVED, MODES, parseLut, readSaved, sameLut, type SavedLut } from "../src/app/ffbRun.ts";
import { holdDevice, withHeld } from "../src/app/held.ts";
import type { Device } from "../src/app/types.ts";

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

test("LUT files from any tool are read and scaled", () => {
  assert.deepEqual(parseLut("0.000|0.000\n0.500|0.700\n1.000|1.000\n"), [[0, 0], [0.5, 0.7], [1, 1]]);
  assert.deepEqual(parseLut("; made by lutgen\r\n0|0\r\n\r\n50|35 # mid\r\n100|50\r\n"), [[0, 0], [0.5, 0.7], [1, 1]]);
  assert.equal(parseLut("hello"), null);
  assert.equal(parseLut("0|0"), null);
});

test("the same curve is recognised whatever the rounding or scale", () => {
  const ours = Array.from({ length: 101 }, (_, i) => `${(i / 100).toFixed(3)}|${Math.sqrt(i / 100).toFixed(3)}`).join("\n");
  const coarse = Array.from({ length: 11 }, (_, i) => `${i * 10}|${(Math.sqrt(i / 10) * 100).toFixed(2)}`).join("\n");
  assert.ok(sameLut(ours, ours));
  assert.ok(!sameLut(ours, "0|0\n1|1"));
  assert.ok(!sameLut(ours, coarse), "11 points miss the curve between them");
  assert.ok(sameLut("0|0\n0.5|0.5\n1|1", "0|0\n100|100"));
  assert.ok(Math.abs(lift(parseLut(ours)!) - Math.sqrt(0.1)) < 0.01);
});

test("kept LUTs are newest first, capped and checked when read back", () => {
  const lut = (id: string): SavedLut => ({ id, wheel: "G29", made: "2026-12-13T10:00:00Z", mode: "quick", dead_zone: 0.1, clipped: false, noisy: false, text: "0.000|0.000\n1.000|1.000\n" });
  let list: SavedLut[] = [];
  for (let i = 0; i < MAX_SAVED + 3; i++) list = addSaved(list, lut(String(i)));
  assert.equal(list.length, MAX_SAVED);
  assert.equal(list[0].id, String(MAX_SAVED + 2));
  assert.deepEqual(readSaved(JSON.stringify(list)), list);
  assert.deepEqual(readSaved("not json"), []);
  assert.deepEqual(readSaved(JSON.stringify([{ id: "x", text: "nope", made: "" }, lut("ok")])).map((l) => l.id), ["ok"]);
});

test("a kept LUT's own name is read back, trimmed and capped", () => {
  const base = { id: "a", wheel: "G29", made: "2026-12-13T10:00:00Z", mode: "quick", dead_zone: 0.1, clipped: false, noisy: false, text: "0.000|0.000\n1.000|1.000\n" };
  assert.equal(readSaved(JSON.stringify([{ ...base, name: "  Wet track  " }]))[0].name, "Wet track");
  assert.equal(readSaved(JSON.stringify([{ ...base, name: "x".repeat(80) }]))[0].name?.length, 60);
  assert.equal(readSaved(JSON.stringify([{ ...base, name: "   " }]))[0].name, undefined);
  assert.equal(readSaved(JSON.stringify([base]))[0].name, undefined);
});

test("a wheel that reconnects stays listed until it's let go", () => {
  const wheel = { vendor_id: 0x046d, product_id: 0xc24f } as Device;
  const mouse = { vendor_id: 0x046d, product_id: 0xc547 } as Device;
  const release = holdDevice(wheel);
  assert.deepEqual(withHeld([mouse]), [mouse, wheel], "away: still listed");
  assert.deepEqual(withHeld([wheel, mouse]), [wheel, mouse], "here: listed once");
  release();
  assert.deepEqual(withHeld([mouse]), [mouse]);
});
