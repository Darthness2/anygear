import assert from "node:assert/strict";
import { test } from "node:test";
import { fullTravel, hatArms, lightsForGas, widen } from "../src/app/wheelTest.ts";

test("the gas pedal lights the rev lights evenly, all of them only at the end", () => {
  assert.equal(lightsForGas(0, 5), 0);
  assert.equal(lightsForGas(0.1, 5), 0);
  assert.equal(lightsForGas(0.2, 5), 1);
  assert.equal(lightsForGas(0.5, 5), 3);
  assert.equal(lightsForGas(0.84, 5), 5);
  assert.equal(lightsForGas(1, 5), 5);
  assert.equal(lightsForGas(Number.NaN, 5), 0);
});

test("a hat direction presses one D-pad arm, or two on a diagonal", () => {
  assert.deepEqual(hatArms(null), []);
  assert.deepEqual(hatArms(0), ["up"]);
  assert.deepEqual(hatArms(1), ["up", "right"]);
  assert.deepEqual(hatArms(4), ["down"]);
  assert.deepEqual(hatArms(7), ["up", "left"]);
  assert.deepEqual(hatArms(8), []);
});

test("pedal reach widens only when a reading is new", () => {
  const start = widen({}, [{ name: "Gas", value: 0 }]);
  assert.deepEqual(start, { Gas: { low: 0, high: 0 } });
  assert.equal(widen(start, [{ name: "Gas", value: 0 }]), start, "unchanged");
  const pressed = widen(start, [{ name: "Gas", value: 1 }]);
  assert.deepEqual(pressed.Gas, { low: 0, high: 1 });
  assert.ok(fullTravel(pressed.Gas));
  assert.ok(!fullTravel(widen({}, [{ name: "Brake", value: 0.3 }]).Brake));
  assert.ok(!fullTravel(undefined));
});
