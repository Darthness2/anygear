import assert from "node:assert/strict";
import { test } from "node:test";
import { Recorder, freeTrigger, leftHeld, macroProblem, stepName, triggerName, type Macro } from "../src/app/macros.ts";

const m = (over: Partial<Macro> = {}): Macro => ({ name: "Reload", trigger: 0x68, repeat: "once", steps: [{ kind: "key_down", key: 0x15 }], ...over });

test("records presses with the time between them and lets go of held keys", () => {
  const r = new Recorder(true);
  assert.equal(r.key("ShiftLeft", true, 1000), true);
  r.key("KeyA", true, 1084);
  r.key("KeyA", true, 1100, true); // a held key repeating
  r.key("KeyA", false, 1150);
  assert.equal(r.key("F13", true, 1200), false, "trigger keys can't be recorded");
  assert.deepEqual(r.finish(), [
    { kind: "key_down", key: 0xe1 },
    { kind: "wait", ms: 80 },
    { kind: "key_down", key: 0x04 },
    { kind: "wait", ms: 70 },
    { kind: "key_up", key: 0x04 },
    { kind: "key_up", key: 0xe1 },
  ]);
});

test("records without waits when timing is off", () => {
  const r = new Recorder(false);
  r.key("KeyB", true, 0);
  r.key("KeyB", false, 500);
  assert.deepEqual(r.finish(), [
    { kind: "key_down", key: 0x05 },
    { kind: "key_up", key: 0x05 },
  ]);
});

test("checks macros as the service does", () => {
  assert.equal(macroProblem(m()), null);
  assert.match(macroProblem(m({ name: " " }))!, /name/);
  assert.match(macroProblem(m({ steps: [] }))!, /empty/);
  assert.match(macroProblem(m({ steps: [{ kind: "key_down", key: 0x68 }] }))!, /can't press/);
  assert.match(macroProblem(m({ repeat: "toggle" }))!, /wait/);
  assert.equal(macroProblem(m({ repeat: "toggle", steps: [{ kind: "wait", ms: 50 }] })), null);
});

test("names steps and triggers, and finds a free trigger", () => {
  assert.equal(stepName({ kind: "key_down", key: 0x04 }), "Press A");
  assert.equal(stepName({ kind: "mouse_up", button: 1 }), "Release left click");
  assert.equal(stepName({ kind: "wait", ms: 120 }), "Wait 120 ms");
  assert.equal(triggerName(0x73), "F24");
  assert.equal(freeTrigger([m()]), 0x69);
  assert.equal(freeTrigger([m()], "Reload"), 0x68);
  assert.deepEqual(leftHeld([{ kind: "key_down", key: 0x04 }, { kind: "mouse_down", button: 1 }, { kind: "mouse_up", button: 1 }]), ["A"]);
});
