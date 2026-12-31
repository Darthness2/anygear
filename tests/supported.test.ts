import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { RAZER_KEYBOARDS, RAZER_MICE, STEELSERIES_MICE, SUPPORTED, VIA_KEYBOARDS } from "../src/web/supported.ts";

test("the website's device list matches the definition files", () => {
  const files = readdirSync("definitions").filter((n) => n.endsWith(".toml"));
  const fromFiles = files
    .map((n) => {
      const text = readFileSync(`definitions/${n}`, "utf8");
      const field = (k: string) => new RegExp(`^${k} = "([^"]*)"`, "m").exec(text)?.[1];
      return { id: field("id"), name: field("name"), kind: field("kind"), tested: field("status") !== "untested" };
    })
    .sort((a, b) => a.id!.localeCompare(b.id!));
  const listed = [...SUPPORTED].sort((a, b) => a.id.localeCompare(b.id));
  assert.deepEqual(listed, fromFiles);
});

test("the website's VIA keyboard count matches the bundled list", () => {
  const lines = readFileSync("definitions/via/keyboards.tsv", "utf8")
    .split("\n")
    .filter((l) => l && !l.startsWith("#"));
  assert.equal(VIA_KEYBOARDS, lines.length);
});

test("the website's Razer mouse count matches the bundled list", () => {
  const lines = readFileSync("definitions/razer/mice.tsv", "utf8")
    .split("\n")
    .filter((l) => l && !l.startsWith("#"));
  assert.equal(RAZER_MICE, lines.length);
});

test("the website's Razer keyboard count matches the bundled list", () => {
  const lines = readFileSync("definitions/razer/keyboards.tsv", "utf8")
    .split("\n")
    .filter((l) => l && !l.startsWith("#"));
  assert.equal(RAZER_KEYBOARDS, lines.length);
});

test("the honest device claim adds up: verified plus need-testers is every device", async () => {
  const { CLAIM, NEED_TESTERS, TOTAL_DEVICES, VERIFIED_DEVICES, about } = await import("../src/web/supported.ts");
  assert.equal(VERIFIED_DEVICES + NEED_TESTERS, TOTAL_DEVICES);
  assert.equal(VERIFIED_DEVICES, SUPPORTED.filter((d) => d.tested).length);
  assert.equal(about(2311), "about 2,300");
  assert.equal(about(2351), "about 2,400");
  assert.match(CLAIM, /^\d+ verified on real hardware, about [\d,]+ need testers$/);
});

test("the SteelSeries mouse count matches its list", () => {
  const lines = readFileSync("definitions/steelseries/mice.tsv", "utf8")
    .split("\n")
    .filter((l) => l.trim() && !l.startsWith("#"));
  assert.equal(STEELSERIES_MICE, lines.length);
});
