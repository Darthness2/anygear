# AnyGear

One app to control and customise every accessory you plug in — keyboards, mice, racing wheels and more — whatever the brand. AnyGear runs on Windows, Linux and macOS, and is built around community-contributed device definitions so that support grows one device at a time.

**Status:** early development (milestone 0). AnyGear can list connected devices. It cannot change any device settings yet.

## How it is built

- `anygeard` is a background service that runs as you, not as an administrator. It is the only part that touches devices.
- `anygear` is a command-line tool that talks to the service. A desktop app (Tauri) will do the same.
- Everything is written in Rust. See [the design](docs/superpowers/specs/2026-11-27-anygear-design.md) for the full picture.

## Try it

You need [Rust](https://rustup.rs). On Linux you also need the `libudev` development package (`libudev-dev` on Debian and Ubuntu).

```sh
cargo build --workspace
target/debug/anygear list
target/debug/anygear status
```

`anygear list` starts the service by itself if it is not running. Add `--json` for machine-readable output.

## Tested on

| OS | State |
| --- | --- |
| Windows 11 | Run on real hardware |
| macOS | Builds and passes tests in CI; not yet run on real hardware |
| Linux | Builds and passes tests in CI; not yet run on real hardware |

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).
