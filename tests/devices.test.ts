import { test } from "node:test";
import assert from "node:assert/strict";
import { FOUND_ON_ONE_DESK, formatId, makerCount } from "../src/web/devices.ts";

test("ids are lowercase, zero-padded hex like the CLI prints", () => {
  assert.equal(formatId(0x046d, 0xc547), "046d:c547");
  assert.equal(formatId(0x1, 0xab), "0001:00ab");
});

test("the home page list is real-looking and mixed-brand", () => {
  assert.ok(FOUND_ON_ONE_DESK.length >= 4);
  assert.ok(makerCount(FOUND_ON_ONE_DESK) >= 4);
  for (const d of FOUND_ON_ONE_DESK) {
    assert.ok(d.vendorId > 0 && d.vendorId <= 0xffff);
    assert.ok(d.productId > 0 && d.productId <= 0xffff);
    assert.ok(d.name.trim().length > 0);
  }
});
