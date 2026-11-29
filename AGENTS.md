# AnyGear — architecture and working handoff

## Product

AnyGear configures any plugged-in accessory (keyboards, mice, wheels) regardless of brand, on Windows, Linux and macOS. It is open source (GPL-3.0-or-later). Everything that touches a device is free, permanently. The full design is `docs/superpowers/specs/2026-11-27-anygear-design.md`; milestone plans are in `docs/superpowers/plans/`.

## Hard rules

- Only the service (`anygeard`) touches devices. Clients go through IPC.
- Never write to a device that has no matching definition. Probing unknown devices is read-only.
- Device definitions are data. They cannot carry raw bytes to send.
- Serial numbers and typed input never cross IPC or leave the machine.
- No firmware update features.
- The service runs per user and must not need administrator rights in normal use.

## Layout

| Path | What it is |
| --- | --- |
| `crates/anygear-core` | Device model, discovery, `transport` (hidapi + scripted mock), `hidpp` + `logitech` (HID++ 2.0 family), `atk` (ATK Hall effect keyboards, family `atk-he`), `definitions` (bundled TOML gate), `controls` |
| `crates/anygear-core/src/audio/` | Audio devices through the OS audio system: Windows Core Audio (`windows.rs`, including the undocumented IPolicyConfig for default devices), Linux `pactl` (`linux.rs`); macOS not yet. Methods `audio.list`, `audio.set`, `audio.formats`, `audio.levels` (live peaks, cheap enough for the app to poll about 12 times a second while an audio page is open). Each endpoint carries a `container` id; the app shows a device's output and microphone on one page when they share it. Container ids are stable per device, so treat them like serial numbers: local only, never in device reports. These change OS settings, not hardware, so they need no definition. |
| `crates/anygear-core/src/remembering.rs` | Keeps sleeping wireless devices editable: last known settings plus queued changes applied on wake |
| `definitions/` | Device definition files; every file must be listed in `BUNDLED` in `definitions.rs` |
| `crates/anygear-ipc` | JSON-RPC 2.0 messages, the per-user endpoint, the client |
| `crates/anygear-daemon` | The service, binary `anygeard` |
| `crates/anygear-cli` | The command-line tool, binary `anygear` |
| `DESIGN.md` | The design language for the website and the desktop app |
| `src/styles/` | Shared design tokens and base components; never hard-code colours or sizes |
| `src-tauri/` | The Tauri 2 desktop shell (`anygear-app`): frameless window (own title bar), tray icon with Sound output menu and close-to-tray (`tray.rs`), start at sign-in (autostart plugin, launches with `--minimized`), updater, window size and place remembered (window-state plugin, visibility excluded) |
| `src/app/` | The desktop app UI, built by `vite.app.config.ts` into `dist-app/` (never shipped with the website) |
| `src/web/` | The website (Vite, React, TypeScript); the desktop UI will share `src/styles/` |
| `tests/` | Website tests, `node --test` |
| `index.html`, `vite.config.ts`, `vercel.json`, `.vercelignore` | Website build and Vercel config |
| `docs/` | Design and plans |

Planned, mirroring the owner's Absolute Chess repository: `src-tauri/` (desktop shell), `definitions/`, `api/` (Vercel functions), `deploy/` (VPS files), `tests/`, `scripts/`. See design section 5.8.

## IPC

One JSON-RPC 2.0 message per line. Windows: named pipe `anygear-<username>`. Linux: `$XDG_RUNTIME_DIR/anygear/anygeard.sock`. macOS: `~/Library/Application Support/AnyGear/anygeard.sock`. Methods so far: `devices.list`, `service.status`, `device.controls` and `device.set` (params `vendor_id`, `product_id`, and for set a `value` like `{"kind":"dpi","value":800}`; keyboards take `actuation`, `rapid_trigger`, `dead_zone`, `key_pair`, `clear_key_pair`, `tap_hold`, `dks` and `plain_key`, with distances in micrometres). Device errors use code -32000 with a message written for people.

## Checks

Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; CI runs all three on Windows, Linux and macOS. Website: `npm ci`, `npm test`, `npm run build` (Node 24+); `npm run dev` serves it on port 1420. Desktop app: `npm run tauri dev` (builds `anygeard`, serves the UI on 1421); in a plain browser during development `src/app/backend.ts` uses mock data (`?mock=empty`, `?mock=error`). Family drivers are tested against a mock transport; real-device checks are manual and recorded per milestone.

## Hosting (from milestone 4 on)

Domain: `anygear.app`, registered by the owner on 2026-11-27. Not pointed anywhere yet. `.app` domains only load over HTTPS. Vercel project `anygear` in team `apath`: `main` deploys to the preview at anygear.vercel.app, the `release` branch is production. Advance `release` only when the owner asks to publish. `anygear.app` DNS (IONOS) points at Vercel since 2026-11-27. The website loads Vercel Analytics and Speed Insights from the shared footer (`src/web/Chrome.tsx`); the desktop app must not. In-app updates: the app checks `releases/latest/download/latest.json` (so releases are published as full releases, still named "preview") and verifies each update against the public key in `tauri.conf.json`. The private key lives only on the owner's machine (`%USERPROFILE%\.taurinygear-updater.key`, no password) and as the GitHub secret `TAURI_SIGNING_PRIVATE_KEY` (no password secret is used; a `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secret holding `""` exists but is ignored); the release workflow refuses to publish without it. Losing the key means installed apps can no longer update. Before installing, the app calls `prepare_update`, which sets a flag so the app stops starting the service (its 2-second refresh used to restart it mid-update) and shuts the service down. The Windows installer also kills `anygeard.exe` in its pre-install and pre-uninstall hooks (`src-tauri/windows/hooks.nsh`). Release notes live in `deploy/release-notes/<version>.txt` and the release workflow requires one for the version being published. Keep `package.json`, the Cargo workspace and `tauri.conf.json` versions in sync. The Vercel MCP connection in this environment cannot read or create projects (403/404); check deploys through GitHub commit statuses instead. The owner's VPS serves installers from an `origin.` host. Device reports go to a Vercel function that stores private JSON in Vercel Blob. Nothing is deployed yet.

## State

Logitech HID++ support (battery, DPI, polling rate, onboard memory) verified on the owner's real Superlight on 2026-11-27 (reads, plus DPI, polling rate and onboard memory changed and restored). The Superlight sleeps about a minute after it stops moving; `cargo run -p anygear-core --example record_superlight` waits for it and prints a read-only recording. Downloads: `.github/workflows/release.yml` run by hand builds test installers as workflow artifacts; with `publish` on (or a pushed `v*` tag) it publishes a GitHub prerelease, which `/download` reads. Logitech G29: rotation range and centring through the classic wheel commands (`logitech_wheel.rs`); the wheel can't report them, so the service remembers them in `settings.json` (`store.rs`). Accepted by the real wheel on 2026-11-27; the physical effect was not observed. Desktop app shell done (2026-11-27, moved ahead of the Superlight work by the owner): device list and details, refreshed every 2 seconds. ATK RS7 Air (373b:1220, Hall effect): per-key actuation point, per-key rapid trigger (press and release), top and bottom dead zones, and snap tap / SOCD pairs (20 slots), through ATK's commands on the VIA raw HID collection (0xFF60; custom id 0x96 with a channel byte). Layouts follow ATK's web app as documented by the MIT atk68 and AGPL keyboard-protocol projects (protocol facts only, no code copied). Verified on the owner's keyboard on 2026-11-28 (firmware 2.02): every read, and each kind of write changed, read back and restored (`cargo run -p anygear-core --example atk_selftest`). `atk_probe` is a read-only dump; `atk_set_depth <row> <col> <um>` sets one key. A full read is about 0.5 s (some 190 exchanges), a change about 0.7 s. Another program talking to the keyboard at the same moment (ATK's web app, a probe) can make a read fail; replies are matched by key so they are never misread, and the app keeps the last good settings on screen. Mod-tap and toggle (Vial tap-dance table `FE 0D 01/02`, 40 entries: 0-19 mod-tap, 20-39 toggle) and DKS (channel 0x0F, 20 entries, 10-bit timeline per action, see `src/app/dks.ts`) are bound to a key by its keymap code TD(n) = 0x5700+n or DKS(n) = 0x7E05+n, set with VIA set-keycode (0x05) and read back with 0x04; layouts confirmed in ATK HUB 3.2.34's own code (OpenATK gets the slot numbering and DKS byte order wrong). The RS7 Air ignores per-entry DKS travel points (reads back 0) and uses its own, so AnyGear never sends points. Removing one sets the key back to a plain code and empties the entry. Verified on 2026-11-28 with `atk_selftest_keys` (each set on Insert, read back, removed, keyboard unchanged); the typed behaviour itself was not tested by pressing keys. Not done yet: polling rate (the keyboard restarts), full key remapping, lighting, macros. 
Milestone 0 done on Windows: the service runs and `anygear list` shows real devices. Next: milestone 1, Logitech HID++ 2.0 (battery, DPI, polling rate on the G Pro X Superlight).
