import assert from "node:assert/strict";
import { test } from "node:test";
import { evidenceDetail, verifiedLine } from "../src/app/evidence.ts";

test("the status badge says what was verified and over which connection", () => {
  const e = { verified: ["polling_rate", "dpi"], read_back: ["mouse_buttons"], verified_matches: ["wireless:4093"], reporters: 1, known_issues: [] };
  assert.equal(verifiedLine(e), "DPI, polling rate verified (wireless)");
  assert.match(evidenceDetail(e), /read back, not yet watched: Button remapping\. Tested by 1 person\./);
  assert.equal(verifiedLine(undefined), null);
  assert.equal(verifiedLine({ ...e, verified: ["live_input"], verified_matches: ["usb:c24f"] }), "Input test verified (cable)");
  assert.match(evidenceDetail({ ...e, known_issues: ["dpi"], reporters: 3 }), /Known issue: DPI\. Tested by 3 people\./);
});
