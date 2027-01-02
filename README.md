# AnyGear

One free, open-source app to set up the keyboards, mice and racing wheels you plug in, whatever
the brand. AnyGear runs on Windows, macOS and Linux, and in Chrome or Edge with nothing to install.
It can also measure a racing wheel and make a [force feedback LUT](#force-feedback-luts-for-assetto-corsa-and-beamngdrive)
for Assetto Corsa and BeamNG.drive.

- **Download:** [anygear.app/download](https://anygear.app/download)
- **Use it in your browser:** [anygear.app/app](https://anygear.app/app)
- **Is my device supported?** [anygear.app/devices](https://anygear.app/devices)
- **Found a bug?** [Report it](https://github.com/Darthness2/anygear/issues/new/choose), or use
  Report a bug in the app.

## What it can do

| Devices | Settings |
| --- | --- |
| Logitech mice (HID++ 2.0), by cable or receiver | DPI and DPI steps, polling rate, button actions, onboard memory, battery, lighting |
| Razer mice | DPI and DPI steps, polling rate, battery, lighting (49 models) |
| Razer keyboards and keypads (48) | Backlight: off, static, breathing, spectrum, brightness |
| ATK RS7 Air (Hall effect keyboard) | Actuation point, rapid trigger, dead zones, snap tap, mod-tap, DKS, keymap, lighting |
| 2,144 keyboards running QMK with VIA or Vial | Keymap on every layer, lighting, layout choices |
| SteelSeries mice (76) | DPI steps, polling rate, battery |
| Glorious Model O and O- (wired) | DPI and DPI steps, polling rate, lighting |
| GamaKay LK67 | Lighting |
| Corsair Ironclaw RGB Wireless | DPI of its steps, polling rate (by cable), battery, brightness |
| Corsair Vanguard 96, 96 Pro and 96 Wireless (by cable) | Polling rate, brightness, battery |
| SteelSeries Apex 5, 7 and Pro | Pictures on the OLED screen |
| Logitech wireless headsets | Battery, sidetone, equaliser, auto-off, lighting |
| Razer BlackShark V2 Pro (2023) | Battery, sidetone, equaliser, auto-off |
| SteelSeries Arctis, HyperX Cloud and Audeze Maxwell headsets | Battery, sidetone, equaliser, auto-off (which ones depends on the headset) |
| MOZA R3, R5, R9, R12, R16 and R21 (desktop app) | Rotation range, soft limit, centring, force feedback strength, curve and effects, pedal range, RPM lights, live wheel, pedal and button test |
| Logitech racing wheels | Rotation range, centring, live pedal and button test, rev lights, force feedback LUTs (G29) |
| Any sound device (desktop app, Windows and Linux) | Default device, volume, format, equaliser for outputs (through [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) on Windows, which AnyGear sets up for you; needs WirePlumber 0.5 on Linux) |

**3 devices are verified on real hardware; about 2,500 need testers.** The verified ones are the
G Pro X Superlight, the G29 and the RS7 Air. The rest were added from public facts and are marked
Untested, as nobody has tried them yet. AnyGear reads settings back from the device to check every
change where the device allows it; SteelSeries mice and the Arctis, HyperX and Audeze headsets
can't report their settings, so there it shows what it last set. If you have one, click its Untested badge in the app and run Test this device:
Send report sends the result to the maintainer with no account needed, or you can
[post it on GitHub](https://github.com/Darthness2/anygear/issues/new?template=device_report.yml).

## Force feedback LUTs for Assetto Corsa and BeamNG.drive

Wheels answer weak forces unevenly, so small details in a game get lost. AnyGear measures your
wheel and writes a LUT, the correction curve both games read, so the force you feel matches the
force the game asks for.

1. Open the wheel's Force feedback tab and keep your hands off the wheel.
2. The wheel turns itself while AnyGear measures every push: about 45 seconds (Quick) or 2 minutes
   (Precise).
3. The desktop app puts the LUT in Assetto Corsa and BeamNG.drive for you, keeping a backup with
   an undo. In the browser you download the file and the page says where it goes.

Every LUT you make is kept, so you can compare curves and switch between them. **For now this is
the Logitech G29 only**, the wheel it was tested on; other wheels need testers.

## Profiles

Profiles save a whole setup per device, and can be exported and imported. Before its first change
to a device, AnyGear saves how it was as the "Original" profile.

In the desktop app a profile can switch on by itself when a game or app comes to the front, even
with the AnyGear window closed, and other apps can switch back to a profile of your choice. This
works on Windows, macOS and Linux with X11 (Wayland doesn't let apps see which window is in front).

## Macros

Record keys and clicks once on the Macros page of the desktop app, then play them from a mouse
button or a key: give the button the macro's key (F13 to F24, keys no keyboard has) on its
Buttons or Keymap tab. Macros play with the AnyGear window closed, and what you record stays on
your computer. They work on Windows and on Linux with X11 for now; macOS comes later.

## Safe by design

- It only changes a device it has a definition for. Unknown devices are only read.
- Definitions are data and can't carry raw bytes to send.
- It never updates or changes firmware.
- Serial numbers and anything you type never leave your computer.
- It runs as you and doesn't need administrator rights. Setting up the equaliser on Windows is the one exception: Windows asks you first.

See [the privacy page](https://anygear.app/privacy) for everything that goes over the internet.

## How it's built

- `anygeard`, a background service that runs as you, is the only part that touches devices.
- The desktop app ([Tauri](https://tauri.app)) and `anygear`, a command-line tool, talk to it.
- The website's app page runs the same device code in the browser as WebAssembly, through WebHID.
- Everything that touches devices is Rust; the interface is React and TypeScript.

The full design is in [docs/superpowers/specs](docs/superpowers/specs/2026-11-27-anygear-design.md),
and [AGENTS.md](AGENTS.md) describes the code in detail.

## Build it yourself

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 24 or later. On Linux you
also need the `libudev` development package (`libudev-dev` on Debian and Ubuntu) and
[Tauri's prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev      # the desktop app
npm run dev            # the website, with the app page at http://localhost:1420/app
cargo run -p anygear-cli -- list   # the command-line tool
```

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm test
npm run build
```

## Contributing

Bug reports, device reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md),
and [SECURITY.md](SECURITY.md) for security problems.

## Licence

AnyGear is free software under the GNU General Public License, version 3 or later. See
[LICENSE](LICENSE), and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the projects it's
built with and learns from.

AnyGear isn't made, endorsed or sponsored by any device maker. Logitech, Razer, SteelSeries,
HyperX, Audeze, ATK, Keychron, VIA, Vial, QMK and other names are trademarks of their owners, used only to say which devices
work.
