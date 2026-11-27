// Builds anygeard for the target being bundled and places it where Tauri's externalBin expects it:
// src-tauri/binaries/anygeard-<target-triple>[.exe]. The installed app finds it beside its own exe.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const hostTriple = () =>
  execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (\S+)$/m)[1];

// Tauri sets this for beforeBuildCommand; it matches any --target passed to `tauri build`.
const triple = process.env.TAURI_ENV_TARGET_TRIPLE || hostTriple();
const crossTarget = triple !== hostTriple();
const exe = triple.includes("windows") ? ".exe" : "";

const args = ["build", "--release", "-p", "anygear-daemon"];
if (crossTarget) args.push("--target", triple);
execFileSync("cargo", args, { stdio: "inherit" });

const built = crossTarget
  ? join("target", triple, "release", `anygeard${exe}`)
  : join("target", "release", `anygeard${exe}`);
mkdirSync(join("src-tauri", "binaries"), { recursive: true });
const dest = join("src-tauri", "binaries", `anygeard-${triple}${exe}`);
copyFileSync(built, dest);
console.log(`sidecar ready: ${dest}`);
