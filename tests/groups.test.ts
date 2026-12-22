import { test } from "node:test";
import assert from "node:assert/strict";
import { audioGroup, audioIcon, hidGroup, hidIcon, matches, visibility } from "../src/app/groups.ts";
import type { AudioDevice, Device } from "../src/app/types.ts";

const hid = (usages: [number, number][]): Device => ({
  vendor_id: 1, product_id: 1, manufacturer: null, product: null,
  interfaces: usages.map(([usage_page, usage], i) => ({ usage_page, usage, interface_number: i, path: `p${i}` })),
});
const audio = (direction: "output" | "input", form_factor: string | null): AudioDevice => ({
  id: "x", name: "x", direction, form_factor, is_default: false, volume: 50, muted: false, balance: 0, format: null, active: false, container: null,
});

test("devices land in the group people expect", () => {
  assert.equal(hidGroup(hid([[1, 4]]), null), "racing"); // G29
  assert.equal(hidGroup(hid([[1, 5]]), null), "racing"); // DualSense
  assert.equal(hidGroup(hid([[1, 2], [1, 6]]), null), "input"); // RS7 Air
  assert.equal(hidGroup(hid([[0xff72, 0xa1]]), null), "other"); // lighting chip
  assert.equal(audioGroup(audio("output", "speakers")), "output");
  assert.equal(audioGroup(audio("input", "microphone")), "mic");
});

test("a definition's kind wins over a guess from interfaces", () => {
  // The Superlight's receiver reports keyboard and mouse; its definition says mouse.
  const receiver = hid([[1, 2], [1, 6]]);
  assert.equal(hidIcon(receiver, { kind: "mouse" } as never), "mouse");
  assert.equal(hidIcon(receiver, null), "keyboard");
});

test("audio icons follow the form factor", () => {
  assert.equal(audioIcon(audio("output", "headphones")), "headphones");
  assert.equal(audioIcon(audio("output", "display")), "monitor");
  assert.equal(audioIcon(audio("output", "spdif")), "digital");
  assert.equal(audioIcon(audio("output", null)), "speaker");
  assert.equal(audioIcon(audio("input", null)), "mic");
});

test("search matches any text, ignoring case and spaces", () => {
  assert.ok(matches("iem", "IEMs", "KM-HIFI"));
  assert.ok(matches("  ", "anything"));
  assert.ok(!matches("g29", "IEMs", null));
});

test("devices in use show; others tuck away; hand-made choices win", () => {
  const none = { pinned: [], hidden: [] };
  assert.equal(visibility("a", true, none), "shown");
  assert.equal(visibility("a", false, none), "unused");
  assert.equal(visibility("a", false, { pinned: ["a"], hidden: [] }), "shown");
  assert.equal(visibility("a", true, { pinned: [], hidden: ["a"] }), "hidden", "hiding wins even when in use");
});

test("a device that plays and records becomes one entry; monitors stay apart", async () => {
  const { audioUnits } = await import("../src/app/groups.ts");
  const ep = (id: string, direction: "output" | "input", container: string | null): AudioDevice => ({
    ...audio(direction, null), id, container,
  });
  const units = audioUnits([
    ep("iem-in", "input", "km"), ep("iem-out", "output", "km"),
    ep("x27", "output", "gpu"), ep("f22", "output", "gpu"),
    ep("cam", "input", "cam"), ep("loose", "output", null),
  ]);
  const iem = units.find((u) => u.key === "audio:dev:km");
  assert.deepEqual(iem?.endpoints.map((e) => e.id), ["iem-out", "iem-in"], "output first");
  assert.ok(units.some((u) => u.key === "audio:x27") && units.some((u) => u.key === "audio:f22"));
  assert.ok(units.some((u) => u.key === "audio:cam") && units.some((u) => u.key === "audio:loose"));
  assert.equal(units.length, 5);
});

/** An endpoint as Windows lists it. */
const named = (id: string, direction: "output" | "input", name: string, container: string | null, is_default = false): AudioDevice => ({
  ...audio(direction, null), id, name, container, is_default,
});
/** The ID Windows gives everything it counts as part of the computer itself. */
const COMPUTER = "00000000-0000-0000-FFFF-FFFFFFFFFFFF";

test("a headset in the computer's own container isn't merged with the computer's other sound devices", async () => {
  const { audioUnits } = await import("../src/app/groups.ts");
  const units = audioUnits([
    named("voice", "output", "Headphones (Astro A20 Voice)", COMPUTER, true),
    named("game", "output", "Speakers (Astro A20 Game)", COMPUTER),
    named("monitor", "output", "X27U X2 (NVIDIA High Definition Audio)", COMPUTER),
    named("speakers", "output", "Speakers (Realtek(R) Audio)", COMPUTER),
    named("voice-mic", "input", "Headset Microphone (Astro A20 Voice)", COMPUTER, true),
    named("line-in", "input", "Line In (Realtek(R) Audio)", COMPUTER),
    named("steam-mic", "input", "Microphone (Steam Streaming Microphone)", COMPUTER),
  ]);
  const ids = units.map((u) => u.endpoints.map((e) => e.id));
  assert.deepEqual(ids, [["voice", "game", "voice-mic"], ["speakers", "line-in"], ["monitor"], ["steam-mic"]]);
  assert.equal(new Set(units.map((u) => u.key)).size, units.length, "every entry has its own key");
});

test("an empty container ID says nothing about which device it is", async () => {
  const { audioUnits } = await import("../src/app/groups.ts");
  const none = "00000000-0000-0000-0000-000000000000";
  const units = audioUnits([named("a", "output", "Speakers (One)", none), named("b", "input", "Microphone (Two)", none)]);
  assert.equal(units.length, 2);
});

test("a device's entry shows the output that is in use by default", async () => {
  const { mainEndpoint } = await import("../src/app/groups.ts");
  const voice = named("voice", "output", "Headphones (Astro A20 Voice)", "a20");
  const game = named("game", "output", "Speakers (Astro A20 Game)", "a20", true);
  const mic = named("mic", "input", "Microphone (Astro A20 Voice)", "a20", true);
  assert.equal(mainEndpoint([voice, game, mic]).id, "game");
  assert.equal(mainEndpoint([voice, { ...game, is_default: false }, mic]).id, "voice", "never the microphone when there is an output");
  assert.equal(mainEndpoint([mic]).id, "mic");
});

test("choices on one page never share a name", async () => {
  const { endpointLabels } = await import("../src/app/groups.ts");
  assert.deepEqual(
    endpointLabels([named("a", "output", "Headphones (Astro A20 Voice)", null), named("b", "output", "Speakers (Astro A20 Game)", null)]),
    ["Astro A20 Voice", "Astro A20 Game"],
  );
  assert.deepEqual(
    endpointLabels([named("a", "output", "Speakers (Realtek(R) Audio)", null), named("b", "output", "Headphones (Realtek(R) Audio)", null)]),
    ["Speakers", "Headphones"],
  );
  assert.deepEqual(
    endpointLabels([named("a", "output", "Speakers (X)", null), named("b", "output", "Speakers (2- X)", null)]),
    ["Speakers 1", "Speakers 2"],
  );
});

test("a wireless mouse charging by cable is listed once", async () => {
  const { withoutReceiverTwins } = await import("../src/app/groups.ts");
  const dev = (product_id: number): Device => ({ vendor_id: 0x046d, product_id, manufacturer: null, product: null, interfaces: [] });
  const controls = (through_receiver: boolean, asleep: boolean, definition = "logitech-g-pro-x-superlight") =>
    ({ definition, through_receiver, asleep, state: asleep ? { status: "not_responding" } : { status: "ready", capabilities: [] } }) as never;
  const receiver = dev(0xc539), cable = dev(0xc094), wheel = dev(0xc24f);
  const key = (d: Device) => `${d.vendor_id}:${d.product_id}`;

  // Charging: the receiver says asleep, the cable answers. Only the cable one is listed.
  let r = withoutReceiverTwins([receiver, cable, wheel], {
    [key(receiver)]: controls(true, true), [key(cable)]: controls(false, false), [key(wheel)]: controls(false, false, "logitech-g29"),
  });
  assert.deepEqual(r.devices, [cable, wheel]);
  assert.equal(r.twins.get(key(receiver)), key(cable));

  // Both answering: still one, the cable one.
  r = withoutReceiverTwins([receiver, cable], { [key(receiver)]: controls(true, false), [key(cable)]: controls(false, false) });
  assert.deepEqual(r.devices, [cable]);

  // Only the receiver answers: keep that one instead.
  r = withoutReceiverTwins([receiver, cable], { [key(receiver)]: controls(true, false), [key(cable)]: controls(false, true) });
  assert.deepEqual(r.devices, [receiver]);
  assert.equal(r.twins.get(key(cable)), key(receiver));

  // Cable out, or a different mouse on the receiver, or not asked yet: nothing is left out.
  assert.deepEqual(withoutReceiverTwins([receiver], { [key(receiver)]: controls(true, true) }).devices, [receiver]);
  assert.deepEqual(
    withoutReceiverTwins([receiver, cable], { [key(receiver)]: controls(true, false, "logitech-g502-x"), [key(cable)]: controls(false, false) }).devices,
    [receiver, cable],
  );
  assert.deepEqual(withoutReceiverTwins([receiver, cable], {}).devices, [receiver, cable]);
});
