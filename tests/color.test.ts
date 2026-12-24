import assert from "node:assert/strict";
import { test } from "node:test";
import { fromHex, hsvToRgb, rgbToHsv, toHex } from "../src/app/color.ts";
import { sectionOf, sectionsFor } from "../src/app/sections.ts";

test("converts between RGB and HSV both ways", () => {
  for (const rgb of [[255, 0, 0], [25, 0, 255], [236, 243, 255], [0, 0, 0], [128, 128, 128]] as [number, number, number][]) {
    assert.deepEqual(hsvToRgb(rgbToHsv(rgb)), rgb);
  }
  assert.equal(Math.round(rgbToHsv([0, 0, 255]).h), 240);
});

test("reads and writes hex colours", () => {
  assert.equal(toHex([25, 0, 255]), "#1900FF");
  assert.deepEqual(fromHex("#1900ff"), [25, 0, 255]);
  assert.deepEqual(fromHex("f08"), [255, 0, 136]);
  assert.equal(fromHex("#12345"), null);
  assert.equal(fromHex("zzzzzz"), null);
});

test("splits a Hall effect keyboard into five sections", () => {
  const rs7 = ["actuation", "rapid_trigger", "dead_zone", "key_pairs", "tap_hold", "dks", "lighting", "key_colors", "keyboard_options", "polling_rate", "key_map"];
  assert.deepEqual(
    sectionsFor(rs7).map((s) => s.title),
    ["Key travel", "Keymap", "Lighting", "Advanced keys", "Settings"],
  );
});

test("gives a mouse sensitivity and settings, and a wheel steering", () => {
  assert.deepEqual(sectionsFor(["battery", "dpi", "polling_rate", "onboard_memory"]).map((s) => s.id), ["sensitivity", "settings"]);
  assert.deepEqual(
    sectionsFor(["battery", "dpi", "polling_rate", "onboard_memory", "dpi_stages", "mouse_buttons"]).map((s) => s.title),
    ["Sensitivity", "Buttons", "Settings"],
  );
  assert.equal(sectionOf("dpi_stages"), "sensitivity");
  assert.deepEqual(sectionsFor(["wheel_range", "wheel_centering", "live_input"]).map((s) => s.title), ["Steering", "Pedals", "Buttons"]);
  assert.deepEqual(
    sectionsFor(["wheel_range", "wheel_centering", "live_input", "rev_lights"]).map((s) => s.title),
    ["Steering", "Pedals", "Buttons and lights"],
  );
  // A MOZA base whose settings port is taken still shows the turning wheel.
  assert.deepEqual(sectionsFor(["live_input"]).map((s) => s.title), ["Steering", "Pedals", "Buttons"]);
  assert.equal(sectionOf("live_input"), "pedals");
  assert.equal(sectionOf("rev_lights"), "wheel_buttons");
  assert.deepEqual(
    sectionsFor(["wheel_range", "live_input", "rev_lights", "ffb_lut"]).map((s) => s.title),
    ["Steering", "Pedals", "Buttons and lights", "Force feedback"],
  );
  assert.equal(sectionOf("battery"), null);
  assert.equal(sectionOf("key_pairs"), "advanced");
});
