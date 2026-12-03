import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  accepted,
  capabilityNames,
  checkReport,
  derive,
  lint,
  loadDefinitions,
  readEvidence,
  renderTsv,
  statusOf,
} from "../scripts/evidence.mjs";

const schema = JSON.parse(readFileSync("evidence/schema/device-report.v1.schema.json", "utf8"));
const defs = loadDefinitions();
const capabilities = capabilityNames();
const fixture = (name: string) => JSON.parse(readFileSync(`tests/fixtures/evidence/${name}.json`, "utf8"));
const check = (report: unknown) => checkReport(report, { schema, defs, capabilities });

test("the evidence folder is valid and the status file and definitions agree with it", () => {
  const { reports, errors } = readEvidence();
  assert.deepEqual(errors, []);
  const derived = derive(reports, defs);
  assert.equal(readFileSync("definitions/evidence-status.tsv", "utf8").replaceAll("\r\n", "\n"), renderTsv(derived));
  for (const id of ["logitech-g-pro-x-superlight", "logitech-g29", "atk-rs7-air"]) {
    assert.equal(statusOf(derived, id), "experimental", id);
  }
  for (const def of defs.values()) {
    if ("file" in def) assert.equal(def.status, statusOf(derived, def.id), def.file);
  }
  // The Superlight was only tried through its receiver: its cable connection stays "not tried".
  assert.deepEqual(derived.get("logitech-g-pro-x-superlight")!.matches, ["wireless:4093"]);
});

test("a good report passes and each bad one says why it doesn't", () => {
  assert.deepEqual(check(fixture("good")), []);
  // What anygear_core::report builds (its test compares against this same file).
  assert.deepEqual(check(fixture("from-core")), []);
  const cases: [string, RegExp][] = [
    ["bad-serial", /notes: looks like it contains a serial number/],
    ["bad-unknown-field", /unknown field "serial_number"/],
    ["bad-capability", /doesn't list "rev_lights"/],
    ["bad-id", /046d:c08c \(usb\) matches none of logitech-g502-hero/],
  ];
  for (const [name, message] of cases) {
    const errors = check(fixture(name));
    assert.ok(errors.some((e: string) => message.test(e)), `${name}: ${errors.join("; ")}`);
  }
});

test("personal data is refused wherever free text goes", () => {
  const good = fixture("good");
  for (const notes of [
    "mail me at someone@example.com",
    "my IP is 192.168.1.20",
    "MAC 00:1a:2b:3c:4d:5e",
    "container {4b2c7f9e-1d3a-4e5f-8a6b-0c1d2e3f4a5b}",
    String.raw`path \\?\hid#vid_046d&pid_c08b`,
    String.raw`found in C:\Users\someone\AppData`,
  ]) {
    assert.equal(lint({ ...good, notes }).length, 1, notes);
  }
  assert.deepEqual(lint({ ...good, notes: "DPI 800 felt slower; firmware 2.02 on Windows 11." }), []);
  const big = { ...good, checks: [{ ...good.checks[0], requested: "x".repeat(200) }] };
  assert.ok(check(big).some((e: string) => /longer than 120/.test(e)));
});

test("files in evidence/ need a reporter and the right place", () => {
  const errors = checkReport(fixture("good"), { schema, defs, capabilities, file: "evidence/wrong/r-1.json" });
  assert.ok(errors.some((e: string) => /"reporter" is missing/.test(e)));
  assert.ok(errors.some((e: string) => /should be at evidence\/logitech-g502-hero\/r-20261204-3fa9c1d2.json/.test(e)));
});

/** A report from `who` on `os` that verifies DPI, for the status rules below. */
function report(who: string, os: string, extra: object[] = []) {
  const r = fixture("good");
  r.reporter = who;
  r.anygear.os = os;
  r.checks = [r.checks[0], ...extra];
  return r;
}

test("status follows the evidence: experimental from one verified capability, confirmed from three people on two systems", () => {
  const id = "logitech-g502-hero";
  const read = (r: object[]) => derive(r, defs).get(id);
  const readOnly = report("a", "Windows");
  readOnly.checks = [{ ...readOnly.checks[0], observed: "not_checked" }];
  assert.equal(read([readOnly])!.status, "untested");
  assert.deepEqual(read([readOnly])!.readBack, ["dpi"]);
  assert.equal(read([report("a", "Windows")])!.status, "experimental");
  const three = [report("a", "Windows"), report("b", "Windows"), report("c", "Linux")];
  assert.equal(read(three)!.status, "confirmed");
  assert.equal(read([report("a", "Windows"), report("b", "Windows"), report("c", "Windows")])!.status, "experimental");
  assert.equal(read([report("a", "Windows"), report("a", "Linux"), report("c", "Linux")])!.status, "experimental");
  // Seen not working is a known issue that holds confirmation back, until someone sees it work.
  const broken = report("d", "Windows", [fixture("good").checks[1]]);
  assert.deepEqual(read([...three, broken])!.issues, ["mouse_buttons"]);
  assert.equal(read([...three, broken])!.status, "experimental");
  const fixed = report("e", "macOS", [{ ...fixture("good").checks[1], observed: "yes" }]);
  assert.deepEqual(read([...three, broken, fixed])!.issues, []);
  // nothing_worked reports are kept but count for nothing.
  const nothing = report("f", "Windows");
  nothing.checks = [{ ...nothing.checks[0], readback_matched: false, observed: "no", restored: true }];
  assert.equal(accepted(nothing), false);
});
