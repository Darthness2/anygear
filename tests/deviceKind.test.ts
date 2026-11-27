import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceKind, kindRank } from "../src/app/deviceKind.ts";
import type { Device } from "../src/app/types.ts";

/** Builds a device from [usage_page, usage] pairs, using real readings from the owner's desk. */
function device(usages: [number, number][]): Device {
  return {
    vendor_id: 1,
    product_id: 1,
    manufacturer: null,
    product: null,
    interfaces: usages.map(([usage_page, usage], i) => ({ usage_page, usage, interface_number: i, path: `p${i}` })),
  };
}

test("G29 is a wheel or joystick", () => {
  assert.equal(deviceKind(device([[0x01, 0x04], [0xff00, 0x01], [0xff00, 0x02]])), "Wheel or joystick");
});

test("DualSense is a controller", () => {
  assert.equal(deviceKind(device([[0x01, 0x05]])), "Controller");
});

test("RS7 Air reports mouse and keyboard, so it is not confidently labelled", () => {
  const rs7 = device([[0x01, 0x02], [0x01, 0x06], [0x01, 0x06], [0x01, 0x80], [0x0c, 0x01], [0xff60, 0x61]]);
  assert.equal(deviceKind(rs7), "Keyboard or mouse");
});

test("mouse-only and keyboard-only devices", () => {
  assert.equal(deviceKind(device([[0x01, 0x02], [0xff00, 0x01]])), "Mouse");
  assert.equal(deviceKind(device([[0x01, 0x06]])), "Keyboard");
});

test("consumer-page-only device is media controls", () => {
  assert.equal(deviceKind(device([[0x0c, 0x01], [0x0c, 0x01]])), "Media controls");
});

test("vendor-only or empty device is other", () => {
  assert.equal(deviceKind(device([[0xff72, 0xa1]])), "Other");
  assert.equal(deviceKind(device([])), "Other");
});

test("accessories sort ahead of extras", () => {
  assert.ok(kindRank("Keyboard or mouse") < kindRank("Wheel or joystick"));
  assert.ok(kindRank("Wheel or joystick") < kindRank("Media controls"));
  assert.ok(kindRank("Media controls") < kindRank("Other"));
});
