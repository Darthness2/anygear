import { test } from "node:test";
import assert from "node:assert/strict";
import { classifyAsset, detectPlatform, downloadsFor, pickRelease, type Release } from "../src/web/releases.ts";

const asset = (name: string) => ({ name, size: 5_000_000, browser_download_url: `https://example.test/${name}` });

function release(tag: string, names: string[], draft = false): Release {
  return { tag_name: tag, name: tag, draft, prerelease: true, published_at: "2026-11-27T00:00:00Z", html_url: "x", assets: names.map(asset) };
}

test("Tauri's installer names are recognised", () => {
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_x64-setup.exe"))?.platform, "windows");
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_x64_en-US.msi"))?.platform, "windows");
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_aarch64.dmg"))?.label, "Mac with Apple silicon");
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_x64.dmg"))?.label, "Mac with Intel processor");
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_amd64.AppImage"))?.platform, "linux");
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_amd64.deb"))?.platform, "linux");
  assert.equal(classifyAsset(asset("AnyGear-0.1.0-1.x86_64.rpm"))?.platform, "linux");
});

test("signatures and update archives are not offered", () => {
  assert.equal(classifyAsset(asset("AnyGear_0.1.0_x64-setup.exe.sig")), null);
  assert.equal(classifyAsset(asset("AnyGear.app.tar.gz")), null);
  assert.equal(classifyAsset(asset("latest.json")), null);
});

test("drafts and releases without installers are skipped", () => {
  const picked = pickRelease([
    release("v0.3.0", ["AnyGear_0.3.0_x64-setup.exe"], true),
    release("v0.2.0", ["notes.txt"]),
    release("v0.1.0", ["AnyGear_0.1.0_x64-setup.exe"]),
  ]);
  assert.equal(picked?.tag_name, "v0.1.0");
  assert.equal(pickRelease([]), null);
});

test("a release marked as a pre-release is passed over while a full one exists", () => {
  const pulled = { ...release("v0.9.0", ["AnyGear_0.9.0_x64-setup.exe"]), prerelease: true };
  const good = { ...release("v0.8.7", ["AnyGear_0.8.7_x64-setup.exe"]), prerelease: false };
  assert.equal(pickRelease([pulled, good])?.tag_name, "v0.8.7");
  assert.equal(pickRelease([pulled])?.tag_name, "v0.9.0");
});

test("recommended files come first", () => {
  const list = downloadsFor(release("v0.1.0", ["AnyGear_0.1.0_x64_en-US.msi", "AnyGear_0.1.0_x64-setup.exe"]));
  assert.equal(list[0].fileName, "AnyGear_0.1.0_x64-setup.exe");
});

test("platform detection", () => {
  assert.equal(detectPlatform("", "Windows"), "windows");
  assert.equal(detectPlatform("", "macOS"), "macos");
  assert.equal(detectPlatform("Mozilla/5.0 (X11; Linux x86_64)"), "linux");
  assert.equal(detectPlatform("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"), "macos");
  assert.equal(detectPlatform("Mozilla/5.0 (Linux; Android 14)"), null);
  assert.equal(detectPlatform("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)"), null);
});
