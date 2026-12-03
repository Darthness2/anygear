# Evidence library (0.9.0): design

Trimmed from the external spec `anygear-protocol-library-spec.md` (written by Grok, reviewed on
2026-12-03). The owner asked for milestones M0, M1 and M2, with guided checks for every family,
not only mice.

## Why

A device's `status` today is a word in its TOML file, typed by hand. The evidence library makes
it a result: each status follows from reports in `evidence/` that anyone can read, and the app
and website can say what exactly was verified, on which connection, by how many people.

## Decisions

- Reports live in `evidence/<definition-id>/<report-id>.json`, one file each, checked against
  `evidence/schema/device-report.v1.schema.json` and a lint for personal data by
  `scripts/evidence.mjs` (Node, no dependencies). The script writes
  `definitions/evidence-status.tsv`; CI runs `--check`, and `--write` updates the TSV and every
  TOML `status`. TOML `status` must equal the derived one: one source of truth.
- `reporter` is not filled in by the app. It is the GitHub login of whoever sends the report,
  added when the file is put in `evidence/`; files there must have it.
- Accepted report: valid, lint-clean, IDs equal one `[[match]]` of its definition, every check's
  capability listed by the definition, and at least one write read back and restored or one
  plausible read. The spec's "version at least the one that added the definition" is dropped: it
  can't be checked from the file.
- Verified capability: a write read back with `observed: "yes"`, or a plausible read. A write
  only read back is "driver-confirmed". `observed: "no"` is a known issue unless a later report
  from anyone verifies that capability.
- Status: `untested` without an accepted report; `experimental` with one verifying a
  capability; `confirmed` with 3 distinct reporters on 2 distinct systems or platforms, no known
  issue, and at least one capability every one of them verified.
- Matches are tracked per connection (`wireless:4093`, `usb:c094`); others show as "not tried".
- The browser records `Windows`, `macOS` or `Linux`, never a version.
- Licence of `evidence/`: the repository's (GPL-3.0-or-later) for now. CC0 is suggested in
  `evidence/README.md` as the owner's decision.

## M0

Schema, script, README, CI step, test fixtures that must fail (serial-looking value, unknown
field, capability not in the definition, ID that matches no `[[match]]`), and maintainer
backfill reports for the Superlight, G29 and RS7 Air written only from what AGENTS.md and the
TOML comments record.

## M1

`anygear-core` embeds the TSV; `Definition.evidence` (serde skip) carries verified capabilities,
verified matches, reporter count and known issues; generated VIA and Razer definitions take their
status from it. `device.controls` returns `verified`, `verified_matches` and `known_issues`. The
app's status badge reads "Experimental: DPI, polling rate verified (wireless)"; `/devices` shows
status, verified capabilities, "Tested by N" and known issues. A test keeps the TSV and the
evidence folder in step.

## M2

- `anygear_core::report` (pure, builds for wasm32): the plan of safe checks for a device's
  current state, how to compare a read-back, plausibility of reads, and assembling the JSON.
- Service methods `device.report_plan` (the checks), `device.report_check` (runs one check:
  change, read back, restore, read back again; a failed restore stops and says to apply
  "Original") and `device.report` (assembles and returns the report). All changes go through the
  existing `device.set` path, so the definition gate applies.
- Checks: DPI (another allowed value), polling rate (mice only: the ATK keyboard restarts),
  battery (read), onboard memory (toggle), DPI steps (one step changed), buttons (a side button
  turned off, never a left click), rotation range, centring, live input (read), actuation and
  rapid trigger on one rarely used key, lighting brightness, keymap of a rarely used key on the
  first layer, VIA layout and Razer DPI through the same kinds. Rev lights, dead zones, pairs,
  tap-hold, DKS, key colours and keyboard options are left out of v1.
- CLI `anygear report <vvvv:pppp> [--json] [--out file]`: runs the checks one by one, asks
  "did it…?" (y/n/s), prints or writes the JSON.

## Not in this round

M3 (issue bots), M4 (app wizard), M5 (fingerprints, upload API).
