# Desktop App Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri 2 desktop app, in the AnyGear design language, that shows the devices connected right now and keeps the list current, by talking to `anygeard`.

**Architecture:** The owner moved the desktop app ahead of the Superlight work (2026-11-27), so this is the first part of design milestone 2, without profiles or auto-start. `src-tauri/` joins the Cargo workspace and exposes two commands, `list_devices` and `service_status`, which connect through `anygear-ipc` (starting the service if needed). The React UI lives in `src/app/`, built by its own Vite config into `dist-app/`, so the website build never ships it. It polls `list_devices` every 2 seconds, because the service has no change notifications yet.

**Tech Stack:** Tauri 2, React 19, TypeScript, Vite; shared tokens from `src/styles/`.

**Spec:** `docs/superpowers/specs/2026-11-27-anygear-design.md` (sections 5.1, 5.2, 5.8) and `DESIGN.md`.

## Global Constraints

- The app never opens a device; it only calls the service.
- All colours, sizes and fonts come from `src/styles/tokens.css`; colour only for state.
- No setting is shown as changeable until the service can change it. Devices say plainly that settings aren't supported yet.
- `npm run build` (website) must not include the app; `vercel.json` is unchanged.
- Version `0.1.0` in `package.json`, the Cargo workspace and `tauri.conf.json`.

## Review Focus

1. The service isn't running and can't be started: the app shows what happened and a Retry button, not a blank window (Task 3).
2. A device is unplugged while it is selected: selection falls back to the first device, or the empty state (Task 3).
3. No devices at all: an empty state that says so (Task 3).
4. `anygear list | other-program` on Windows when the service isn't running: the command finishes instead of hanging on the inherited pipe (Task 1).
5. A device with both mouse and keyboard interfaces (the RS7 Air, the Logitech receiver) is not confidently mislabelled (Task 3, `deviceKind` tests).

---

### Task 1: Move service start-up into `anygear-ipc` and fix handle inheritance

**Files:** move `crates/anygear-cli/src/connect.rs` to `crates/anygear-ipc/src/launch.rs`; modify both crates' `lib.rs`/`main.rs` and `Cargo.toml`.

**Interfaces:** Produces `anygear_ipc::{connect_or_start, find_daemon, ConnectError}` with the signatures and messages already in `connect.rs`.

- [ ] Move the module and its three tests; the CLI imports from `anygear_ipc`.
- [ ] On Windows, before spawning, clear `HANDLE_FLAG_INHERIT` on this process's standard input, output and error handles (`windows-sys`), so the service cannot hold a caller's pipe open.
- [ ] `cargo test --workspace` passes; manually, with no service running, `anygear list | more` returns.
- [ ] Commit.

### Task 2: Tauri shell and app build

**Files:** create `src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,src/main.rs,src/lib.rs,icons/*}`, `app.html`, `vite.app.config.ts`; modify root `Cargo.toml` (members), `package.json` (scripts, deps), `.gitignore` (`/dist-app`), `.vercelignore`.

**Interfaces:** Tauri commands
`list_devices() -> Result<Vec<PhysicalDevice>, String>` and `service_status() -> Result<ServiceStatus, String>`. Each connects with `connect_or_start(&Endpoint::default_for_user()?, find_daemon())` per call.

- [ ] Scripts: `dev:app` (Vite on port 1421 with `vite.app.config.ts`), `build:app` (into `dist-app/`), `tauri`.
- [ ] `tauri.conf.json`: product name `AnyGear`, identifier `app.anygear.desktop`, window 1120×740, minimum 880×560, `beforeDevCommand` builds `anygear-daemon` then runs `dev:app`.
- [ ] Icons generated with `tauri icon` from the favicon.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with `src-tauri` included.
- [ ] Commit.

### Task 3: Device screens

**Files:** create `src/app/{main.tsx,App.tsx,app.css,backend.ts,deviceKind.ts,mock.ts}`, `tests/deviceKind.test.ts`.

**Interfaces:**
- `backend.ts`: `listDevices(): Promise<Device[]>`, `serviceStatus(): Promise<{version: string}>`. In a plain browser during development only, these return `mock.ts` data so the UI can be checked without Tauri.
- `deviceKind(device): "Wheel or joystick" | "Controller" | "Mouse" | "Keyboard" | "Keyboard or mouse" | "Media controls" | "Other"`, from generic-desktop usages (0x04 joystick, 0x05 gamepad, 0x02 mouse, 0x06 keyboard) and the consumer page (0x0C). Mouse plus keyboard gives `"Keyboard or mouse"`.

Layout (DESIGN.md): sidebar of devices (status dot, name, kind) and a detail pane (name, maker, mono ID, kind, interfaces table, and a "Settings" panel saying settings aren't supported for this device yet). Status line at the bottom of the sidebar shows the service version. The detail header carries the crosshair-corner gesture.

- [ ] Tests: G29 interfaces → wheel; DualSense → controller; RS7 Air (mouse + keyboard) → "Keyboard or mouse"; KM-HIFI (consumer only) → media; vendor-only → other.
- [ ] States: loading, service error with Retry, no devices, selected device removed.
- [ ] Commit.

### Task 4: Verify

- [ ] Browser check of the mock UI in dark and light, and at the minimum window size.
- [ ] `npm run tauri dev`: the real window lists the real devices; unplugging a device removes it within about 2 seconds.
- [ ] Push; CI green on all three OSes.
