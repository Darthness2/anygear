import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { SUPPORTED } from "../src/web/supported.ts";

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
