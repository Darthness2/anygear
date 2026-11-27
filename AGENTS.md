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
| `crates/anygear-core` | Device model, discovery; later protocol families, definitions, profiles |
| `crates/anygear-ipc` | JSON-RPC 2.0 messages, the per-user endpoint, the client |
| `crates/anygear-daemon` | The service, binary `anygeard` |
| `crates/anygear-cli` | The command-line tool, binary `anygear` |
| `docs/` | Design and plans |

Planned, mirroring the owner's Absolute Chess repository: `src/` (React and TypeScript UI), `src/web/` (website pages), `src-tauri/` (desktop shell), `definitions/`, `api/` (Vercel functions), `deploy/` (VPS files), `tests/`, `scripts/`. See design section 5.8.

## IPC

One JSON-RPC 2.0 message per line. Windows: named pipe `anygear-<username>`. Linux: `$XDG_RUNTIME_DIR/anygear/anygeard.sock`. macOS: `~/Library/Application Support/AnyGear/anygeard.sock`. Methods so far: `devices.list`, `service.status`.

## Checks

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. CI runs all three on Windows, Linux and macOS. Family drivers are tested against a mock transport; real-device checks are manual and recorded per milestone.

## Hosting (from milestone 4 on)

Domain: `anygear.app`, registered by the owner on 2026-11-27. Not pointed anywhere yet. `.app` domains only load over HTTPS. Vercel serves the website: `main` is the preview, a `release` branch is production. The owner's VPS serves installers from an `origin.` host. Device reports go to a Vercel function that stores private JSON in Vercel Blob. Nothing is deployed yet.

## State

Milestone 0 done on Windows: the service runs and `anygear list` shows real devices. Next: milestone 1, Logitech HID++ 2.0 (battery, DPI, polling rate on the G Pro X Superlight).
