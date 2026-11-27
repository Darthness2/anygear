# AnyGear design

Date: 2026-11-27
Status: draft, awaiting approval

Items marked **(call)** were decided by Claude while writing this and have not been explicitly agreed. Everything else was decided in conversation.

## 1. Intent

AnyGear is a desktop app for Windows, Linux and macOS that configures any plugged-in accessory (keyboards, mice, racing wheels and more) regardless of brand. It replaces the pile of vendor apps (G HUB, Synapse, iCUE and the like) with one app.

No app can know every device up front, so AnyGear is a platform: a core that understands a handful of protocol families, plus a community-maintained library of device definitions. A built-in test lets any user fingerprint a device the community doesn't have yet and submit it.

Success, in the owner's words: 99% of the app is free, and it makes a little money, WinRAR-style.

## 2. Goals, non-goals, anti-goals

**Goals**

- One app that configures devices from different brands on all three OSes.
- Adding a device that uses a known protocol needs a data file, not code.
- A user with an unsupported device can run a test and submit it in a few minutes.
- Settings keep applying when the window is closed.
- A small, optional income that never limits what the app does to a device.

**Non-goals (not in this design)**

- Firmware updates.
- A force feedback effects engine. Force feedback stays with the OS and vendor driver; AnyGear only changes wheel settings.
- Replacing OS input drivers.
- Software macros and per-app profile switching. These are planned (milestone 8) but need input interception, which is its own design.
- Accounts, cloud sync, mobile apps.
- Payment and the support prompt (deferred to a later release, section 9).

**Anti-goals (the project has failed if these happen)**

- A device is damaged by AnyGear.
- A feature that touches a device is locked behind payment.
- Keystrokes or other typed input leave the user's machine.
- The app needs administrator rights during normal use.

## 3. Constraints

- **Input is standard, configuration is not.** Settings go over vendor-specific commands, so each protocol family needs its own driver, usually worked out from existing open projects or from captured USB traffic.
- **Hardware in hand.** Initial development targets the owner's devices: Logitech G Pro X Superlight (first generation), Logitech G29, ATK RS7 Air and Redragon RDK708 RGB Pro. The two keyboard model names are as given by the owner; their protocols have not been investigated yet.
- **Test machines.** The development machine is Windows 11 and the owner also has a Mac, so real-device testing covers Windows and macOS. Linux is built and tested in CI only and ships labelled as untested on hardware until someone with a Linux machine confirms it.
- **Vendor software conflicts.** Two programs writing to one device fight each other. AnyGear must detect running vendor software and warn.
- **OS permissions.** Linux needs udev rules for device access. macOS needs the Input Monitoring permission to open keyboards and mice. Windows blocks opening the standard keyboard and mouse interfaces but allows the vendor-specific ones that configuration uses.
- **Licence compatibility.** Protocol knowledge from other projects can always be reimplemented. Copying code requires a compatible licence, which must be checked per project before copying; in particular Linux kernel code is GPL-2.0-only and cannot be copied into a GPL-3.0 project.

## 4. Approaches considered

1. **Single window app.** All device logic inside the Tauri app. Fastest to build, but settings stop applying when the window closes.
2. **Tray app built to split later.** Device logic in its own library, used by a Tauri app that stays in the tray. One thing to install, and a later move to a service is possible.
3. **Background service plus UI from day one (chosen).** A background service owns the devices; the UI and a command-line tool are clients. Most robust, enables a CLI, and no later split is needed. The cost is more setup per OS before the first device works.

The owner chose option 3.

## 5. Architecture

### 5.1 Components

A single Cargo workspace:

| Crate | Kind | Responsibility |
|---|---|---|
| `anygear-core` | library | Device discovery, transport, protocol family drivers, definition loading, capability model, profiles |
| `anygear-ipc` | library | Message types and a client for talking to the service |
| `anygear-daemon` | binary `anygeard` | The background service: owns devices, watches hotplug, applies profiles, serves the IPC API |
| `anygear-cli` | binary `anygear` | Command-line client |
| `anygear-app` | Tauri 2 app | The UI; a client only, it never opens a device itself |

Device definitions live in a top-level `definitions/` directory in the same repository **(call)**, so one pull request can add a device and CI can validate it. They can move to their own repository later if volume demands it.

UI frontend: React with TypeScript, built with Vite **(call)**, chosen for the largest pool of possible contributors.

### 5.2 The service runs per user, not as a system service **(call)**

`anygeard` runs as a background process in the user's own session, started at login:

- Windows: a per-user auto-start entry, not a Windows Service.
- Linux: a systemd user unit, plus a udev rules file installed once (the only step needing admin rights).
- macOS: a LaunchAgent.

If the UI or CLI finds the service is not running, it starts it and then connects **(call)**, so the app works even when auto-start is off.

Reasons: it meets the "no administrator rights during normal use" anti-goal, it keeps the security surface small, and later per-app profile switching needs to see the user's foreground window, which a system-level service cannot.

### 5.3 IPC

- Transport: a named pipe on Windows, a Unix domain socket on Linux and macOS, reachable only by the current user.
- Protocol: JSON-RPC 2.0, one message per line. **(call)**
- The service pushes notifications for device added, removed and changed (battery level, for example).

Initial method set (names may be refined by the builder):

- `devices.list`, `devices.get`
- `capability.get`, `capability.set`
- `profiles.list`, `profiles.save`, `profiles.apply`
- `probe.run` (the community test, section 7)
- `service.status` (version, detected vendor software)

### 5.4 Device access

`anygear-core` talks to devices through a `Transport` trait. The real implementation uses the `hidapi` crate. A mock implementation replays recorded request and response pairs for tests.

Where an OS driver already owns a setting (for example the Linux kernel exposing wheel range for Logitech wheels), the family driver may use that interface instead of raw HID. This is the builder's choice per family and OS.

### 5.5 Protocol families and device definitions

Two layers:

- **Protocol family driver (Rust code, in `anygear-core`).** Implements one protocol, such as Logitech HID++ 2.0. Reviewed like any code.
- **Device definition (TOML data, in `definitions/`).** Describes one device: how to match it, which family it uses, and which capabilities it has with their parameters.

Illustrative shape (field names are the builder's to finalise):

```toml
id = "logitech-g-pro-x-superlight"
name = "Logitech G Pro X Superlight"
kind = "mouse"
family = "logitech-hidpp20"
status = "confirmed"        # or "experimental"

[[match]]
vendor_id = 0x046d
product_id = 0x0000         # placeholder; real IDs come from the device

[capabilities.dpi]
min = 100
max = 25600
step = 50
```

Rules:

- Definitions are data only. A definition cannot contain raw bytes to send to a device **(call)**; it can only switch on capabilities that its family driver implements. This is the main protection against a bad or malicious submission damaging hardware. A restricted "simple command" family for devices with trivial protocols can be designed later.
- Families that describe themselves (HID++ 2.0 reports its own features) need only a thin definition. The driver's own discovery is the source of truth; the definition adds the name, layout and limits.
- Definitions are bundled into each release **(call)**. Fetching new definitions without updating the app is a later addition, and will need signed definition bundles.
- `status = "experimental"` definitions work but show a warning in the UI until confirmed by several users.

### 5.6 Capability model

The UI and CLI never deal with protocols. Every device exposes a list of capabilities from a shared vocabulary, and the UI draws one panel per capability. Initial vocabulary:

`battery`, `dpi`, `polling_rate`, `onboard_profiles`, `button_remap`, `key_remap`, `lighting`, `actuation`, `wheel_range`, `wheel_autocenter`, `wheel_leds`.

New capabilities are added to the vocabulary as families need them.

### 5.7 Profiles

A profile is a named set of capability values per device, stored as a file in the user's config directory. The service applies the active profile when a device connects. Profiles are local files only; there is no sync.

### 5.8 Repository layout and hosting (mirrors Absolute Chess)

The owner asked for AnyGear to be structured like their Absolute Chess project. That project is one repository holding a Vite and React frontend at the root, a Tauri shell in `src-tauri/`, Vercel functions in `api/`, and VPS deployment files in `deploy/`. AnyGear follows the same shape, adding `crates/` for the Rust workspace that the chess project does not need.

```
crates/            Rust workspace: anygear-core, anygear-ipc, anygear-daemon, anygear-cli
src/               React and TypeScript frontend, shared by the desktop app and the website (milestone 2)
src/web/           website-only pages (milestone 5)
src-tauri/         the Tauri desktop shell, a member of the Cargo workspace (milestone 2)
definitions/       device definition files
api/               Vercel functions; files starting with "_" are helpers, not routes (milestone 4)
deploy/            VPS files: nginx config, installer publishing, build scripts, release-notes/<version>.txt (milestone 5)
tests/             frontend and function tests, run with `node --test`
scripts/           build-time helpers
docs/              design documents and plans
AGENTS.md          architecture and working handoff, kept current as the project grows
```

Hosting, as in Absolute Chess:

- **Vercel serves the website.** The `main` branch auto-builds to the project's `vercel.app` address as the preview. A `release` branch is the production branch and receives the real domain. Pushing `main` never publishes the official site.
- **The VPS serves installers.** An `origin.<domain>` host on the VPS, behind Nginx, serves installer files and a `latest.json` manifest from `/releases/`. `vercel.json` rewrites `/releases/*` to it. Website releases do not touch installers.
- **Versions stay in sync** across `package.json`, the Cargo workspace and `tauri.conf.json`.

AnyGear needs no accounts, database or mail, so none of the chess project's account services are mirrored. Whether AnyGear shares the chess project's VPS or uses its own directory and Nginx site on it is decided at milestone 5.

## 6. Safety rules

- The service never writes to a device that has no matching definition.
- Probing an unknown device uses read-only queries only.
- No firmware update features.
- If known vendor software is running, the UI shows a warning and names it.
- Every write goes through a family driver that validates the value against the definition's limits first.

## 7. The community test ("Add my device")

Available from the UI and as `anygear probe` in the CLI. Steps:

1. **Fingerprint.** Collect vendor and product IDs, name strings, interfaces, usage pages and HID report descriptors. Serial numbers are removed.
2. **Family match.** Send each known family's read-only identification query. If one answers, the device is probably supportable with a definition alone.
3. **Guided verification.** If a family matched, walk the user through checks ("set DPI to 800, did the cursor slow down?") and record the answers.
4. **Result.** Produce a report file and, if a family matched, a draft definition file.
5. **Submit.** The user submits from inside the app, with no GitHub account and no AnyGear account. Before sending, the app shows exactly what will be uploaded.

The test never records input reports (keystrokes, movement).

### 7.1 Submission service

In-app submission was the owner's decision. It works the way bug reports do in the owner's Absolute Chess project, which the owner asked this project to mirror:

- The app sends the report and any draft definition over HTTPS to `POST /api/device-report`, a Vercel function in `api/`.
- The function cleans and validates the upload (size limit, field checks, per-address rate limit) and stores it as a private JSON file in the project's Vercel Blob store, under `device-reports/<production|preview>/<day>/`. The owner reads submissions in the Vercel dashboard.
- The app shows a confirmation. There is no public tracking page in the first version **(call)**.
- A maintainer turns an accepted report into a pull request against `definitions/`.
- If the endpoint is unreachable, the app saves the report locally and offers to retry.

The owner's VPS is available if something later needs a long-running process or large file storage, such as capture wizard uploads.

## 8. Capture wizard (later milestone)

For devices whose protocol is unknown. Records USB traffic while the user changes settings in the vendor's own software, labelling each step. Windows and Linux only. Output is a labelled capture for a contributor to decode. It records only during wizard steps and strips input data before anything is uploaded. Needs its own design before it is built.

## 9. Money

Payment is left out of the first releases by the owner's decision. Nothing in milestones 0 to 8 builds it, and the app shows no support prompt until there is somewhere to pay **(call)**.

The intended model for a later release, recorded so early work doesn't rule it out:

- Everything that touches a device is free, permanently.
- The UI shows an occasional, dismissible "support AnyGear" prompt that never blocks anything. The service and CLI never prompt.
- A one-time supporter licence removes the prompt. Because the app is open source this is an honour system, by intent.

The provider, prompt timing and licence check get their own design when payment is added.

## 10. Licence and name

- Licence: GPL-3.0-or-later **(call on the exact version; open source was the owner's decision)**.
- Name: AnyGear. The owner registered `anygear.app` on 2026-11-27; `anygear.com` is parked for sale by someone else. A quick trademark search on 2026-11-27 found one live US mark, ANYGEAR (registration 5316310, owner Luo Hui), for hardware goods such as bicycle locks and ladders, not software. Overseas registers were not searched.
- The working folder is still called `OpenKeys`; renaming it is cosmetic and left to the owner.

## 11. Website (later milestone)

Hosted as described in section 5.8: Vercel for the site, the owner's VPS for installer downloads. A static site: what AnyGear is, downloads, and a supported-devices list generated from `definitions/`. No user accounts. A supporter licence purchase page is added when payment is.

## 12. Milestones

This is several projects in sequence. Each milestone ends with something usable and gets its own implementation plan. On 2026-11-27 the owner chose to start the desktop app (the device list part of milestone 2) before milestone 1.

| # | Milestone | Done when |
|---|---|---|
| 0 | Skeleton | Workspace builds on all three OSes in CI; `anygeard` runs; `anygear list` shows connected HID devices through the service |
| 1 | Logitech HID++ 2.0 | Superlight battery, DPI and polling rate can be read and set from the CLI |
| 2 | UI | Tauri app lists devices, shows capability panels, saves and applies profiles; service auto-starts at login |
| 3 | Logitech wheels | G29 rotation range, auto-centre and rev lights can be set |
| 4 | Community test | "Add my device" produces a report and draft definition and submits it from inside the app; the submission endpoint is live; CI validates definitions |
| 5 | Release | Installers for all three OSes and the website live |
| 6 | ATK keyboard | ATK RS7 Air protocol investigated and a family driver written |
| 7 | Capture wizard and Redragon | Wizard designed and built; Redragon RDK708 RGB Pro supported using it |
| 8 | Software features | Macros and per-app profile switching, after their own design |

## 13. Testing

- Family drivers are tested against the mock transport using recorded exchanges, so tests run without hardware.
- Every definition is validated against the schema in CI.
- IPC is tested by running the service and a client in the same test.
- Each milestone has a short manual checklist run on the real device before it is called done.

## 14. Left to the builder

- Exact crate choices and versions beyond `hidapi` and Tauri 2.
- Final IPC method names, error codes and message shapes.
- The full definition schema.
- UI layout and visual design (to be designed at milestone 2).
- Whether a given family uses raw HID or an OS-provided interface on each OS.

## 15. Open questions for the owner

None blocking. Payment (section 9) is deferred to a later release and will be designed then.
