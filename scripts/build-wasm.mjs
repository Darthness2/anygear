// Builds the device code for the website's app page (crates/anygear-web) as WebAssembly and puts
// it where the page loads it from (src/web/app/anygear_web.wasm, not kept in git). Vercel's
// build machines have no Rust, so there it is installed first, as rust-toolchain.toml asks.
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const TARGET = "wasm32-unknown-unknown";
const bin = join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "bin");
const exe = process.platform === "win32" ? ".exe" : "";

function find(tool) {
  if (spawnSync(tool, ["--version"], { stdio: "ignore" }).status === 0) return tool;
  const local = join(bin, tool + exe);
  return existsSync(local) ? local : null;
}

let cargo = find("cargo");
if (!cargo) {
  if (process.platform === "win32") {
    console.error("Building the website needs Rust: install it from https://rustup.rs");
    process.exit(1);
  }
  console.log("Installing Rust to build the device code for the website…");
  execFileSync(
    "sh",
    [
      "-c",
      `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable --target ${TARGET} -c rustfmt -c clippy`,
    ],
    { stdio: "inherit" },
  );
  cargo = find("cargo");
}

const env = { ...process.env, PATH: `${bin}${process.platform === "win32" ? ";" : ":"}${process.env.PATH}` };
execFileSync(cargo, ["build", "--locked", "-p", "anygear-web", "--target", TARGET, "--profile", "wasm"], {
  stdio: "inherit",
  env,
});
copyFileSync(`target/${TARGET}/wasm/anygear_web.wasm`, "src/web/app/anygear_web.wasm");
