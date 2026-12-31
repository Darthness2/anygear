# Contributing to AnyGear

Thanks for helping. There are three ways in, from easiest to most involved.

## Tell us how a device went

3 devices are verified on real hardware; about 2,300 need testers. Those were added from public
facts and nobody has tried them with AnyGear yet. If you own one, try it: in the app, clicking a
device's Untested or Experimental badge runs a few safe checks, puts every setting back and shows
you the report. **Send report** sends it to the maintainer privately, with no GitHub account or
any other account; **Send on GitHub** opens
[the device report form](https://github.com/Darthness2/anygear/issues/new?template=device_report.yml)
with it filled in instead.

To make it count towards the device's status, run `anygear report <vvvv:pppp> --out report.json`
with the desktop app installed. It tries a few settings one at a time, puts each back, asks what
you saw, and writes a report you can read before sending it. Attach it to the form, or add it to
[the evidence library](evidence/README.md) in a pull request: a device's status (untested,
experimental, confirmed) follows only from the reports there, and CI checks that it does.

## Report a bug or ask for a device

Use Report a bug in the app (the sidebar, or a device's error message) or on the website's footer.
It opens a [GitHub issue form](https://github.com/Darthness2/anygear/issues/new/choose) with the
app version, your system and the device filled in. To ask for a device AnyGear doesn't support yet,
first search [the device list](https://anygear.app/devices), then use
[Ask for a device](https://github.com/Darthness2/anygear/issues/new?template=device_request.yml)
with its USB ID.

Issues are public: leave out serial numbers and personal details. Report security problems
privately, as [SECURITY.md](SECURITY.md) explains.

## Change the code or add a device

[HANDOFF.md](HANDOFF.md) says where the project stands and how to run it, and
[AGENTS.md](AGENTS.md) describes how the code fits together; read its hard rules first. In short:

- Only the service (`anygeard`) touches devices, and the website's app page runs the same code in
  the browser. Clients go through the service.
- Never write to a device without a matching definition. Probing an unknown device is read-only.
- Definitions are data. They can't carry raw bytes to send.
- Serial numbers and typed input never cross IPC or leave the machine.
- No firmware updates, and no administrator rights in normal use.

**Adding a device** that speaks a protocol AnyGear knows is usually one TOML file in
`definitions/`. Copy a similar one, list it in `BUNDLED` in
`crates/anygear-core/src/definitions.rs` and in `src/web/supported.ts`, and set its `status` to
`untested` unless you've tried it on a real one. Device facts must come from your own device or
from public sources you name in the file; never copy another project's code.

**A new device family** (a new protocol) needs a driver in `crates/anygear-core`, tested against
the scripted mock transport. Real-device checks are manual: say in the pull request what you tried
on which device.

Before opening a pull request, run the checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm test
npm run build
```

If you change dependencies, run `node scripts/third-party.mjs` to update
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Licence

AnyGear is GPL-3.0-or-later. By contributing, you agree that your contribution is licensed under
the same terms.
