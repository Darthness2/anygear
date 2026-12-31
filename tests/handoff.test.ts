import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";

// HANDOFF.md is what a new agent reads first, so it may not fall behind a release.

const read = (path: string) => readFileSync(path, "utf8");
const version: string = JSON.parse(read("package.json")).version;
const handoff = read("HANDOFF.md");

test("the handoff is for the version being released", () => {
  assert.equal(
    handoff.match(/^\*\*Current release: (\S+)\*\*/m)?.[1],
    version,
    "Update HANDOFF.md for this version: the top line, What changed, and Open work",
  );
  assert.equal(handoff.match(/^## What changed in (\S+)$/m)?.[1], version, "Update What changed in HANDOFF.md");
});

test("every file names the same version, and it has release notes", () => {
  assert.equal(JSON.parse(read("package-lock.json")).version, version);
  assert.equal(JSON.parse(read("src-tauri/tauri.conf.json")).version, version);
  assert.equal(read("Cargo.toml").match(/^version = "(.+)"$/m)?.[1], version);
  assert.ok(existsSync(`deploy/release-notes/${version}.txt`), `Add deploy/release-notes/${version}.txt`);
});

test("the files the handoff links to exist, and agents are sent to it", () => {
  for (const [, path] of handoff.matchAll(/\]\((?!https?:)([^)#]+)\)/g)) assert.ok(existsSync(path), path);
  assert.match(read("AGENTS.md").slice(0, 600), /HANDOFF\.md/);
  assert.match(read("CLAUDE.md"), /HANDOFF\.md/);
});
