import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  MEDIA_KEYS,
  actionAllowed,
  actionName,
  keepsLeftClick,
  modifierBit,
  removeStage,
  snapDpi,
  stagesValid,
} from "../src/app/mouseActions.ts";
import type { MouseButton } from "../src/app/types.ts";

const fixture = JSON.parse(readFileSync(new URL("./fixtures/mouse_media.json", import.meta.url), "utf8")) as { usages: number[] };

test("offers the same media keys as the service", () => {
  assert.deepEqual(
    MEDIA_KEYS.map((m) => m.usage).sort((a, b) => a - b),
    [...fixture.usages].sort((a, b) => a - b),
  );
  for (const usage of fixture.usages) assert.ok(actionAllowed({ kind: "media", usage }));
  assert.ok(!actionAllowed({ kind: "media", usage: 0x30 }));
});

test("allows and names button actions", () => {
  assert.ok(actionAllowed({ kind: "mouse", button: 5 }));
  assert.ok(!actionAllowed({ kind: "mouse", button: 6 }));
  assert.ok(actionAllowed({ kind: "key", modifiers: 0x01, key: 0x06 }));
  assert.ok(actionAllowed({ kind: "key", modifiers: 0x02, key: 0 }));
  assert.ok(!actionAllowed({ kind: "key", modifiers: 0, key: 0 }));
  assert.ok(!actionAllowed({ kind: "other" }));
  assert.equal(actionName({ kind: "key", modifiers: 0x01, key: 0x06 }), "Ctrl+C");
  assert.equal(actionName({ kind: "key", modifiers: 0x11, key: 0 }), "Ctrl");
  assert.equal(actionName({ kind: "mouse", button: 4 }), "Back");
  assert.equal(actionName({ kind: "dpi", action: "shift" }), "DPI shift while held");
  assert.equal(actionName({ kind: "media", usage: 0xe9 }), "Volume up");
  assert.equal(modifierBit(0xe1), 0x02);
  assert.equal(modifierBit(0xe7), 0x80);
});

test("keeps a left click", () => {
  const buttons: MouseButton[] = [
    { name: "Left", action: { kind: "mouse", button: 1 } },
    { name: "Right", action: { kind: "mouse", button: 2 } },
  ];
  assert.ok(!keepsLeftClick(buttons, 0, { kind: "off" }));
  assert.ok(keepsLeftClick(buttons, 1, { kind: "off" }));
  assert.ok(keepsLeftClick(buttons, 1, { kind: "mouse", button: 1 }));
});

test("snaps and checks DPI steps", () => {
  assert.equal(snapDpi(825, 100, 25600, 50), 850);
  assert.equal(snapDpi(30000, 100, 25600, 50), 25600);
  assert.equal(snapDpi(10, 100, 25600, 50), 100);
  assert.ok(stagesValid({ stages: [400, 800], default: 1, shift: 0 }, 100, 25600, 50));
  assert.ok(!stagesValid({ stages: [400, 825], default: 0, shift: 0 }, 100, 25600, 50));
  assert.ok(!stagesValid({ stages: [], default: 0, shift: 0 }, 100, 25600, 50));
  assert.ok(!stagesValid({ stages: [400, 800, 1600, 3200, 6400, 12800], default: 0, shift: 0 }, 100, 25600, 50));
  assert.ok(!stagesValid({ stages: [400, 800], default: 2, shift: 0 }, 100, 25600, 50));
});

test("removing a step keeps the start and shift on the same DPI", () => {
  const s = { stages: [400, 800, 1600, 3200], default: 2, shift: 0 };
  assert.deepEqual(removeStage(s, 1), { stages: [400, 1600, 3200], default: 1, shift: 0 });
  assert.deepEqual(removeStage(s, 2), { stages: [400, 800, 3200], default: 2, shift: 0 });
  assert.deepEqual(removeStage({ stages: [400, 800], default: 1, shift: 1 }, 1), { stages: [400], default: 0, shift: 0 });
});
