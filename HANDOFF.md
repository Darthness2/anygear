# AnyGear handoff

**Current release: 0.9.1** (2027-01-02)

Start here if you are an agent or a person new to this repository. This page says where the project
stands and how to work in it. It is updated with every release, and CI fails if it isn't.
[AGENTS.md](AGENTS.md) holds the detail: every folder, the IPC methods, and the protocol facts for
each device family. It is long (about 65 KB), so search it for the area you're changing.

## What AnyGear is

One free, open-source (GPL-3.0-or-later) app that sets up keyboards, mice, wheels and headsets of any
brand, on Windows, macOS and Linux, and in Chrome or Edge at [anygear.app/app](https://anygear.app/app).
The goal for 1.0 is that people can uninstall G HUB and Synapse, unless they need licensed audio
effects (Blue VO!CE, THX, DTS) or firmware updates, which AnyGear won't do.

## Rules you must not break

- Only the service (`anygeard`) touches devices; the website's `/app` page is the one exception.
- Never write to a device without a matching definition. Unknown devices are only read.
- Definitions are data and never carry raw bytes to send.
- Serial numbers and typed input never leave the machine.
- No firmware updates. No administrator rights in normal use.
- Never type a device's status by hand. It follows from the reports in `evidence/`.
- Say "verified" only for devices tried on real hardware. Never say AnyGear "works with" the untested ones.
- Device facts come from public sources you name, or a real device. Never copy another project's code.
- This repository is public. Keep personal details, and anything about people who test devices, out of it.

## Get it running

You need Node 24 or newer and Rust (`rust-toolchain.toml` picks the version and targets). On Linux,
install these first, or the Rust build stops at `hidapi`:

```sh
sudo apt-get install -y libudev-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

Then:

```sh
npm ci
npm run build:app                  # the desktop shell embeds this, so it comes before cargo
node scripts/prepare-sidecar.mjs   # builds the service the desktop app bundles
```

| To do this | Run |
| --- | --- |
| See the app's screens with made-up devices, no hardware needed | `npm run dev:app`, then open port 1421 |
| Run the website and its `/app` page | `npm run dev`, then open port 1420 |
| Run the real desktop app | `npm run tauri dev` |

Before a pull request, run what CI runs:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p anygear-web -p anygear-core --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace
npm test
node scripts/evidence.mjs --check
npm run build && npm run smoke     # smoke needs Playwright's Chromium
```

## Where things are

| Path | What it is |
| --- | --- |
| `crates/anygear-core` | Device drivers, definitions, profiles. Most device work happens here |
| `crates/anygear-daemon`, `-ipc`, `-cli`, `-web` | The service, its messages, the command-line tool, the browser build |
| `definitions/` | One TOML file per device, plus generated lists for VIA, Razer and SteelSeries |
| `src/app/`, `src-tauri/` | The desktop app's screens and its Tauri shell |
| `src/web/`, `api/` | The website and its device report endpoint |
| `DESIGN.md`, `src/styles/` | The design language. Read it before changing any screen |
| `RELEASING.md` | Publishing, pulling back a bad release, the update key |

To add a device that speaks a protocol AnyGear knows, follow "Adding a device" in
[CONTRIBUTING.md](CONTRIBUTING.md).

## What changed in 0.9.1

- Sound devices have tabs: Output settings, Input settings and EQ (`src/app/AudioPage.tsx`). A headset's own
  equaliser has an EQ tab too, and its sidetone one of its own.
- On Windows, AnyGear sets up [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) by itself when
  someone presses "Set up EQ": it downloads a pinned version, checks it, asks for administrator rights once
  and switches it on for that output (`audio/apo_setup.rs`, `src-tauri/src/equalizer_setup.rs`).
- Lighting for the Redragon K708 Pro, by cable and through its 2.4 GHz receiver (`evision.rs`).

Older releases are in `deploy/release-notes/`.

## Open work

Check [open pull requests](https://github.com/Darthness2/anygear/pulls) and
[issues](https://github.com/Darthness2/anygear/issues) too, as they change between releases.

**Known bugs**

- Microsoft Defender may block AnyGear on Windows. On one PC it blocked the 0.8.13 update's download
  (`Trojan:Win32/Wacatac.C!ml`), then removed the installed 0.8.12 app (`Trojan:Win32/Bearfoos.A!ml`).
  Both were the published files, with valid update signatures and built by the Release run, and nothing
  showed tampering. `!ml` names come from Defender's machine learning. A fresh 0.8.12 install
  and the 0.8.12 setup file were blocked there as well. On clean GitHub machines (Windows 11 on ARM and
  Windows Server 2025) with the same Defender engine, definitions (1.469.58.0) and settings, both versions
  installed and ran. The PC had received extra detections from Microsoft's cloud just before the first
  blocks. Once newer definitions were installed there, 0.8.12 installed and ran undetected for the few
  minutes it was watched, so those temporary detections are the likely cause, though that isn't proven.
  0.8.13 hasn't been tried again there, and stays marked as a pre-release. The published 0.8.14 wasn't
  detected on clean GitHub machines, and updating to it inside the app worked on that PC. Test builds
  of 0.8.15 and 0.9.0, each set up over the open version before it on Windows Server 2025, weren't detected
  either (definitions 1.469.66.0 and 1.469.75.0). Nothing in
  AnyGear is proven to prevent another false alarm. All three files were reported to
  Microsoft on 2027-01-01, with no verdict yet. Report each new false alarm to
  [Microsoft](https://www.microsoft.com/en-us/wdsi/filesubmission) as a software developer. Signing the
  installers is the lasting fix. Never tell people to turn their antivirus off or add an exclusion.
- The installer's check covers the setup `.exe`, not the `.msi`, and can't help if an antivirus removes
  AnyGear after setup has finished.
- After a LUT test on the Logitech G29, BeamNG's force feedback can feel wrong until the wheel is turned
  off and on. Two fixes failed: leaving a zero force playing (0.8.4) and restarting the wheel over USB
  (0.8.12). It isn't proven that the test causes it. Find out whether it also happens without a test
  before trying a third fix.

**Waiting for a try on real hardware**

- Setting up the equaliser on someone's own Windows PC, and hearing it on a real headset or speakers. On a
  GitHub Windows Server 2025 machine with a virtual sound card, the setup worked without a restart and the
  levels were right, as they were on Linux. Not tried: Windows 10 and 11, other screen scalings, other
  languages, and a PC with an older Equalizer APO. The real permission prompt never showed there either.
- Clicking through the Windows setup by hand with AnyGear open. Only unattended runs were tried.
- Setup putting the old version back after an antivirus block. It was tried under Wine with a script
  standing in for the antivirus.
- Everything new in 0.8.13. The MOZA R5 itself has worked on a real base since 0.8.11, but its new
  settings haven't been tried, and the other bases' pedal layout is inferred from the R5.
- Redragon K708 Pro lighting (`evision.rs`), by cable and through its 2.4 GHz receiver. The owner has one.
- The LK67 fix. Its cause is likely but not confirmed.
- Importing G HUB profiles. DPI steps, polling rate, plain buttons and steering range were checked against
  a real settings file, but remapped buttons, recorded macros and app switching only against public facts,
  and no imported profile has been applied to a real device.
- Per-app profiles on macOS. On Windows they do switch on a real PC.

**Not built yet**

- An equaliser for microphones, and any equaliser on macOS or on Windows on ARM.
- Corsair colours and the Vanguard 96's screen. The screen's protocol isn't public, so it needs a
  recording of Corsair's Web Hub changing the picture.
- Logitech G-keys, the Logitech PRO wheel, and Razer button remapping.
- Importing Synapse profiles. The format isn't public, so it needs a real `.synapse4` export.
- Importing G HUB lighting, headset and keyboard settings. Mice and wheels are done (`ghub.rs`).
- Requested by users: key remapping on the Razer Tartarus V2 (issue 54) and support for the Razer
  BlackWidow V4 X (issue 57).
- Signed installers. Windows and macOS still warn people when they install.

## How work ships

- Branch from `main` and open a pull request to `main`. Don't stack pull requests: one merged into
  another's branch after that branch has merged never reaches `main`.
- The owner (Darthness2) approves merges and publishes releases. Agents usually can't start the Release
  workflow or push `v*` tags.
- The website is separate. `main` deploys to a preview, and the `release` branch is anygear.app. Move
  `release` forward only when the owner asks.
- Show the owner screenshots before merging a homepage design change.

### Every release

1. Bump the version in `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock` and
   `src-tauri/tauri.conf.json`. If the version is already published, the Release run overwrites that
   release instead of making a new one.
2. Write `deploy/release-notes/<version>.txt`.
3. Update this file: the current release and date at the top, "What changed in", and all of "Open work".
   Remove what's finished and add what was learned.
4. Merge, then the owner runs Actions > Release on `main` with Publish ticked. If `hooks.nsh` changed, run
   it once with Publish unticked first: CI doesn't build the installer. Don't merge the next
   version bump before that run.
5. Check the release has both Mac installers. GitHub sometimes cancels the Mac builds when it has no free
   Mac runner.

`tests/handoff.test.ts` checks steps 1 to 3, and the Release workflow won't publish a version this file
doesn't name.
