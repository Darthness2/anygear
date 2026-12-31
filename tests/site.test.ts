import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { allDevices, fromToml, matches, type Filter } from "../src/web/deviceList.ts";
import { browserName, bugReportUrl, deviceReportLink, deviceReportUrl, deviceRequestUrl, osName } from "../src/web/links.ts";
import { RAZER_KEYBOARDS, RAZER_MICE, STEELSERIES_MICE, SUPPORTED, VIA_KEYBOARDS } from "../src/web/supported.ts";

const toml = readdirSync("definitions")
  .filter((n) => n.endsWith(".toml"))
  .map((n) => readFileSync(`definitions/${n}`, "utf8"));
const devices = allDevices({
  toml,
  via: readFileSync("definitions/via/keyboards.tsv", "utf8"),
  razer: readFileSync("definitions/razer/mice.tsv", "utf8"),
  razerKeyboards: readFileSync("definitions/razer/keyboards.tsv", "utf8"),
  steelseries: readFileSync("definitions/steelseries/mice.tsv", "utf8"),
  evidence: readFileSync("definitions/evidence-status.tsv", "utf8"),
});
const all: Filter = { query: "", kind: "all", testedOnly: false, everything: true };

test("the device list has every definition, tested ones first", () => {
  assert.equal(devices.length, SUPPORTED.length + VIA_KEYBOARDS + RAZER_MICE + RAZER_KEYBOARDS + STEELSERIES_MICE);
  const tested = SUPPORTED.filter((d) => d.tested).length;
  assert.ok(devices.slice(0, tested).every((d) => d.tested));
  assert.ok(devices.slice(tested).every((d) => !d.tested));
});

test("a definition file says what the device can do and where to find it", () => {
  const g502 = fromToml(readFileSync("definitions/logitech-g502-x-plus.toml", "utf8"))!;
  assert.equal(g502.kind, "mouse");
  assert.deepEqual(g502.ids, ["046d:c095"]);
  assert.equal(g502.receiver, true);
  assert.ok(g502.can.includes("DPI") && g502.can.includes("Button remapping"));
  const atk = fromToml(readFileSync("definitions/atk-rs7-air.toml", "utf8"))!;
  assert.equal(atk.id, "atk-rs7-air");
  assert.ok(atk.can.includes("Rapid trigger"));
});

test("a tested device says what was seen working, by how many people and over which connection", () => {
  const superlight = devices.find((d) => d.id === "logitech-g-pro-x-superlight")!;
  assert.equal(superlight.status, "experimental");
  assert.ok(superlight.verified.includes("DPI") && superlight.verified.includes("Battery"));
  assert.equal(superlight.testedBy, 1);
  assert.deepEqual(superlight.triedOver, ["receiver"]);
  assert.equal(devices.find((d) => d.id === "logitech-g502-hero")!.status, "untested");
});

test("well-known devices come first; small makers' keyboards wait for a search", () => {
  const start: Filter = { query: "", kind: "all", testedOnly: false };
  const shown = devices.filter((d) => matches(d, start));
  assert.ok(shown.length > 200 && shown.length < 800, String(shown.length));
  assert.ok(shown.every((d) => d.common));
  assert.ok(shown.some((d) => d.name.startsWith("Keychron")));
  const firstUntested = devices.findIndex((d) => !d.tested);
  assert.ok(devices.slice(firstUntested, firstUntested + 50).every((d) => d.common), "no hobby boards near the top");
  // A niche board is still found by name or USB ID, and listed when everything is asked for.
  const niche = devices.find((d) => !d.common)!;
  assert.ok(devices.some((d) => d === niche && matches(d, { ...start, query: niche.ids[0] })));
  assert.ok(matches(niche, { ...start, everything: true }));
});

test("devices are found by name, USB ID in any spelling, or feature", () => {
  const find = (query: string, f: Partial<Filter> = {}) => devices.filter((d) => matches(d, { ...all, ...f, query }));
  assert.ok(find("superlight").some((d) => d.name === "Logitech G Pro X Superlight"));
  for (const q of ["046d:c095", "046D-C095", "046d_c095"]) assert.equal(find(q)[0]?.name, "Logitech G502 X Plus", q);
  assert.ok(find("1532:00b7").length === 1);
  assert.ok(find("rapid trigger").every((d) => d.kind === "keyboard"));
  assert.equal(find("deathadder", { kind: "keyboard" }).length, 0);
  assert.ok(find("", { testedOnly: true }).length >= 3);
  assert.equal(find("no such device anywhere").length, 0);
});

/** The field ids of an issue form, read from its YAML. */
function formIds(file: string): Set<string> {
  const text = readFileSync(`.github/ISSUE_TEMPLATE/${file}`, "utf8");
  return new Set([...text.matchAll(/^\s+id: ([\w-]+)$/gm)].map((m) => m[1]));
}

test("report links fill in fields the issue forms have", () => {
  const cases: [string, string][] = [
    [
      bugReportUrl({
        version: "0.8.0",
        where: "Desktop app on Windows",
        device: { name: "Razer Viper", id: "1532:0078", definition: "razer-0078" },
        problem: "The mouse didn't answer.",
      }),
      "bug_report.yml",
    ],
    [deviceReportUrl({ version: "0.8.0", where: "Website", device: { name: "Keychron Q1", id: "3434:0100" } }), "device_report.yml"],
    // A guided report fills in the result, what was tried and the report itself.
    [deviceReportLink({ version: "0.8.0", where: "Website" }, { result: "all_worked", summary: "- DPI 800: seen working", json: "{}" }).url, "device_report.yml"],
    [deviceRequestUrl({ name: "SteelSeries Rival 3", id: "1038:1824" }), "device_request.yml"],
  ];
  for (const [url, file] of cases) {
    const params = new URL(url).searchParams;
    assert.equal(params.get("template"), file);
    const ids = formIds(file);
    for (const key of params.keys()) if (key !== "template") assert.ok(ids.has(key), `${file} has no field "${key}"`);
  }
  const bug = new URL(cases[0][0]).searchParams;
  assert.equal(bug.get("device"), "Razer Viper (1532:0078, razer-0078)");
  assert.match(bug.get("what") ?? "", /didn't answer/);
});

test("reports name the browser and system without anything personal", () => {
  const edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/137.0.0.0 Safari/537.36 Edg/137.0.0.0";
  assert.equal(browserName(edge), "Edge 137");
  assert.equal(osName(edge), "Windows");
  const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";
  assert.equal(browserName(mac), "Chrome 138");
  assert.equal(osName(mac), "macOS");
  assert.equal(osName("Mozilla/5.0 (X11; Linux x86_64)"), "Linux");
});
