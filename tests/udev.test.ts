import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { udevRules } from "../scripts/udev-rules.mjs";

test("the Linux device rules cover every definition (run node scripts/udev-rules.mjs)", () => {
  assert.equal(readFileSync("src-tauri/linux/70-anygear.rules", "utf8"), udevRules());
});

test("the Linux packages install the device rules", () => {
  const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  for (const kind of ["deb", "rpm"]) {
    const linux = conf.bundle.linux[kind];
    assert.equal(linux.files["/usr/lib/udev/rules.d/70-anygear.rules"], "linux/70-anygear.rules");
    assert.equal(linux.postInstallScript, "linux/postinst.sh");
  }
});
