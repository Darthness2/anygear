# Milestone 1: Logitech HID++ 2.0 (Superlight) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Read and change the G Pro X Superlight's battery level, DPI, polling rate and onboard-memory mode from the service, the CLI and the desktop app.

**Architecture:** `anygear-core` gains a `Transport` trait (real: `hidapi` handles for a device's HID++ collections; mock: scripted exchanges), a HID++ module (2.0 feature requests and the 1.0 receiver register reads needed to find paired devices), a capability vocabulary, and a definitions loader. The service gains `device.controls` and `device.set`. Writes happen only for a device with a matching definition and only with values its definition and the device both allow.

**Tech Stack:** Rust, `hidapi`, `toml`, `serde`; React for the Settings panel.

**Spec:** `docs/superpowers/specs/2026-11-27-anygear-design.md` sections 5.4 to 5.6 and 6.

## Global Constraints

- Command numbers follow Solaar's implementation (checked 2026-11-27): DPI `0x2201` fn1 list (params `00 00 page`), fn2 get (`[sensor, cur_hi, cur_lo, def_hi, def_lo]`, 0 means use default), fn3 set (`00 hi lo`); report rate `0x8060` fn0 bitmask (bit *i* = *i*+1 ms), fn1 get, fn2 set (ms); onboard profiles `0x8100` fn2 get mode, fn1 set mode (1 onboard, 2 host); battery voltage `0x1001` fn0 (`mV_hi mV_lo flags`, bit 7 charging); unified battery `0x1004` fn1; battery status `0x1000` fn0.
- On Windows the short (usage `0xFF00/0x0001`) and long (`0xFF00/0x0002`) report collections are separate handles; errors and short replies arrive on the short one. Read from all, write long requests to the long one.
- A sleeping wireless device answers through the receiver with HID++ 1.0 error `0x08`. Report it as "not responding, it may be asleep or switched off", never as a failure of AnyGear.
- Serial numbers are never read.

## Review Focus

1. The mouse is asleep: controls show a clear "not responding" state and no write is attempted (core error mapping, daemon test).
2. A DPI value the device doesn't list (for example 123): rejected before anything is sent (core test).
3. Onboard memory on: DPI and polling-rate changes are refused with an explanation instead of silently not sticking (core test, app state).
4. A Logitech receiver with no definition-matched device paired: no controls, nothing written (driver test).
5. Unrelated traffic (mouse movement notifications) arriving between request and reply: ignored, the right reply still matched (transport test).

## Tasks

1. **Transport and HID++ core:** `transport.rs` (`Transport`, `HidTransport::open(&PhysicalDevice)`, `MockTransport`), `hidpp.rs` (`Hidpp::request`, feature-index cache, error mapping, `receiver_paired_wpids`). Tests with scripted exchanges, including interleaved notifications and both error kinds.
2. **Features and capabilities:** `capability.rs` (`CapabilityState`, `CapabilityValue`, `DeviceControls`), `logitech.rs` (battery from any of the three battery features, DPI list decoding with step entries, report rates, onboard mode, validated setters). Tests per feature.
3. **Definitions:** `definitions/logitech-g-pro-x-superlight.toml`, `definitions.rs` (bundled with `include_str!`, parsed with `toml`), a test that every file in `definitions/` is bundled and parses.
4. **Service and CLI:** `Controls` trait (real: open, match, query; mock for tests), IPC `device.controls` and `device.set`, CLI `anygear controls <vid:pid>` and `anygear set <vid:pid> <dpi|polling-rate|onboard-memory> <value>`. Daemon integration tests with the mock.
5. **App:** Settings panel with battery, DPI (slider over the device's list plus Apply), polling rate (segmented), onboard memory (switch with explanation); asleep and unsupported states.
6. **Verify on the real mouse** once it is awake: read all four, change DPI and polling rate and change them back, and record the exchanges as test fixtures.
