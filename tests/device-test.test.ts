import assert from "node:assert/strict";
import { test } from "node:test";
import { readResult, reportName, resultLine, summary, worked, writeResult, type Check } from "../src/app/deviceTest.ts";
import { MAX_LINK, deviceReportLink } from "../src/web/links.ts";

const battery: Check = { capability: "battery", kind: "read", question: "Battery at 72%", plausible: true };
const dpi: Check = {
  capability: "dpi",
  kind: "write",
  question: "The pointer should now move about half as far. Does it?",
  change: { kind: "dpi", value: 800 },
  restore: { kind: "dpi", value: 1600 },
  requested: 800,
  original: 1600,
};

test("a check's result is what the service's report takes", () => {
  assert.deepEqual(readResult(battery), { capability: "battery", kind: "read", plausible: true });
  assert.deepEqual(writeResult(dpi, true, "yes"), {
    capability: "dpi",
    kind: "write",
    requested: 800,
    original: 1600,
    readback_matched: true,
    observed: "yes",
    restored: true,
  });
  // A read the service didn't call sensible is never upgraded by the app.
  assert.equal(readResult({ ...battery, plausible: undefined }).plausible, false);
});

test("results read plainly, and only a change nobody saw fail counts as working", () => {
  assert.equal(resultLine(battery, readResult(battery)), "Battery at 72%: read");
  assert.equal(resultLine(dpi, writeResult(dpi, true, "yes")), "DPI 800: seen working");
  assert.equal(resultLine(dpi, writeResult(dpi, true, "not_checked")), "DPI 800: kept, not watched");
  assert.equal(resultLine(dpi, writeResult(dpi, false, "not_checked")), "DPI 800: the device didn’t keep it");
  assert.equal(worked(writeResult(dpi, true, "not_checked")), true);
  assert.equal(worked(writeResult(dpi, true, "no")), false);
  assert.equal(worked(writeResult(dpi, false, "not_checked")), false);
  const text = summary([battery, dpi], [readResult(battery), writeResult(dpi, true, "yes")]);
  assert.match(text, /every change was put back/);
  assert.match(text, /- Battery at 72%: read\n- DPI 800: seen working$/);
  assert.equal(reportName({ name: "G502 HERO", definition: "x", checks: [] }, { report_id: "r-1", result: "all_worked" }), "G502 HERO r-1");
});

test("the GitHub link carries the report, or leaves it out when it would be too long", () => {
  const ctx = { version: "0.8.0", device: { name: "G502 HERO", id: "046d:c08b", definition: "logitech-g502-hero" }, where: "Desktop app on Windows" };
  const json = JSON.stringify({ report_id: "r-1", checks: [] }, null, 2);
  const link = deviceReportLink(ctx, { result: "some_worked", summary: "- DPI 800: seen working", json });
  assert.equal(link.fits, true);
  const q = new URL(link.url).searchParams;
  assert.equal(q.get("template"), "device_report.yml");
  assert.equal(q.get("report"), json);
  assert.equal(q.get("result"), "Some things worked");
  assert.equal(q.get("what"), "- DPI 800: seen working");

  const long = deviceReportLink(ctx, { result: "all_worked", summary: "s", json: "x".repeat(MAX_LINK) });
  assert.equal(long.fits, false);
  assert.ok(long.url.length <= MAX_LINK);
  assert.equal(new URL(long.url).searchParams.get("report"), null);
  assert.equal(new URL(long.url).searchParams.get("what"), "s");
  // The desktop app's shorter limit.
  assert.equal(deviceReportLink(ctx, { result: "all_worked", summary: "s", json: "x".repeat(2500) }, 2000).fits, false);
});
