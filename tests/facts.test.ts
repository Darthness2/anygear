import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceFacts } from "../src/app/facts.ts";
import type { CapabilityState, DeviceControls } from "../src/app/types.ts";

const controls = (capabilities: CapabilityState[], kind = "mouse"): DeviceControls => ({
  name: "x", definition: "x", kind, experimental: false, through_receiver: false, asleep: false, pending: [],
  state: { status: "ready", capabilities },
});

test("a mouse shows DPI, polling rate and battery", () => {
  const facts = deviceFacts(controls([
    { kind: "battery", percent: 72, charging: false },
    { kind: "dpi", value: 800, choices: [], changeable: true },
    { kind: "polling_rate", hz: 1000, choices: [], changeable: true },
  ]));
  assert.deepEqual(facts.map((f) => [f.label, f.value]), [["DPI", "800"], ["Polling rate", "1000 Hz"], ["Battery", "72%"]]);
});

test("low battery is marked, charging is not", () => {
  assert.equal(deviceFacts(controls([{ kind: "battery", percent: 9, charging: false }]))[0].state, "warn");
  assert.equal(deviceFacts(controls([{ kind: "battery", percent: 9, charging: true }]))[0].label, "Charging");
  assert.equal(deviceFacts(controls([{ kind: "battery", percent: null, charging: false }])).length, 0);
});

test("a keyboard shows its lighting effect, brightness and polling rate", () => {
  const effects = [
    { id: 0, name: "Off", color: false, speed: false, colorful: false, per_key: false },
    { id: 36, name: "Cross", color: true, speed: true, colorful: true, per_key: false },
  ];
  const zone = (effect: number) => ({
    id: "keys", effect, effects, brightness: 14, brightness_max: 100, speed: 0, speed_max: 255, color: [25, 0, 255] as [number, number, number], colorful: false,
  });
  const lit = deviceFacts(controls([{ kind: "lighting", zones: [zone(36)] }, { kind: "polling_rate", hz: 8000, choices: [], changeable: true }], "keyboard"));
  assert.deepEqual(lit.map((f) => f.value), ["Cross", "14%", "8000 Hz"]);
  const off = deviceFacts(controls([{ kind: "lighting", zones: [zone(0)] }], "keyboard"));
  assert.deepEqual(off.map((f) => f.value), ["Off"]);
});

test("a wheel says when rotation and centring are not set", () => {
  const facts = deviceFacts(controls([
    { kind: "wheel_range", degrees: null, min: 40, max: 900 },
    { kind: "wheel_centering", percent: 40 },
  ], "wheel"));
  assert.deepEqual(facts.map((f) => [f.label, f.value, !!f.unset]), [["Rotation", "Not set", true], ["Centring", "40%", false]]);
});

test("nothing is invented for a device that reports nothing", () => {
  assert.deepEqual(deviceFacts(null), []);
  assert.deepEqual(deviceFacts({ ...controls([]), state: { status: "not_responding" } }), []);
});
