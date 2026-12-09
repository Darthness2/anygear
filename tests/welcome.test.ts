import assert from "node:assert/strict";
import { test } from "node:test";
import { prefsFrom } from "../src/app/prefs.ts";
import { welcomeSteps } from "../src/app/welcomeSteps.ts";

test("the welcome screen shows on first open only", () => {
  assert.equal(prefsFrom(null).welcomed, false);
  // Saved preferences from before the welcome screen existed: they've used AnyGear already.
  assert.equal(prefsFrom(JSON.stringify({ theme: "dark" })).welcomed, true);
  assert.equal(prefsFrom(JSON.stringify({ welcomed: false })).welcomed, false);
  assert.equal(prefsFrom(JSON.stringify({ welcomed: true })).welcomed, true);
  // Damaged storage starts over rather than failing.
  assert.equal(prefsFrom("{not json").welcomed, false);
});

test("the welcome screen has three steps, and the website's asks to add a device", () => {
  for (const web of [false, true]) {
    const steps = welcomeSteps(web);
    assert.equal(steps.length, 3);
    for (const s of steps) assert.ok(s.title.length > 0 && s.text.length > 0);
    assert.match(steps[2].text, /Untested/);
  }
  assert.match(welcomeSteps(true)[1].text, /browser/);
  assert.match(welcomeSteps(false)[1].title, /Plug in/);
});
