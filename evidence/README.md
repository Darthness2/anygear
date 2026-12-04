# The evidence library

Every device AnyGear supports has a status: **untested** (added from public facts, nobody has
tried it), **experimental** (it worked on someone's real device) or **confirmed** (several people
on different systems saw the same things work). This folder is where those statuses come from.
Each file is one report of what happened when someone tried AnyGear with a device.

```
evidence/
  schema/device-report.v1.schema.json   what a report may contain
  <definition-id>/<report-id>.json      one report, e.g. logitech-g29/r-20261201-e3f27c0c.json
```

`node scripts/evidence.mjs` checks every report and writes what they add up to into
`definitions/evidence-status.tsv`, which the app and the website read. CI runs it with `--check`,
so a status can't be changed by hand: it has to follow from the reports here.

## What a report says

```json
{
  "schema_version": 1,
  "report_id": "r-20261204-3fa9c1d2",
  "created": "2026-12-04",
  "source": "user",
  "reporter": "octocat",
  "anygear": { "version": "0.9.0", "platform": "desktop", "os": "Windows" },
  "device": {
    "definition_id": "logitech-g502-hero",
    "vendor_id": "046d",
    "product_id": "c08b",
    "connection": "usb"
  },
  "result": "some_worked",
  "checks": [
    { "capability": "dpi", "kind": "write", "requested": 800, "original": 1600,
      "readback_matched": true, "observed": "yes", "restored": true },
    { "capability": "battery", "kind": "read", "plausible": true }
  ],
  "notes": "Plain text, at most 1000 characters."
}
```

- `source` is `user` for a guided check (`anygear report`) and `maintainer` for reports written
  from the maintainers' own tests.
- `reporter` is the GitHub login of whoever sent the report. AnyGear never fills it in; it is
  added when the report is put in this folder.
- The device's IDs must equal one `[[match]]` of its definition: `product_id` for a device
  plugged in by cable (`connection: "usb"`), `wireless_id` for one paired to a Logitech receiver
  (`connection: "receiver"`).
- Each check names a capability the definition lists. A **write** check says what was asked
  for, whether AnyGear read the same value back, whether the person saw the device behave that
  way (`yes`, `no` or `not_checked`) and whether everything was put back. A **read** check says
  whether what AnyGear read made sense.
- Never in a report: serial numbers, device paths, audio container IDs, hardware or IP
  addresses, user names, email addresses or anything typed. The script refuses reports that
  look like they contain any of these, and any field the schema doesn't name. Reports are data
  only: nothing in them is ever sent to a device.

## How a status follows

A report **counts** when it is valid and at least one write was read back and restored, or one
read made sense. Reports that count for nothing (`nothing_worked`) are kept all the same.

A capability is **verified** by a write the person saw working, or by a read that made sense. A
write only read back is shown as "read back" but isn't verified. A write the person saw not
working is a **known issue** until a report from the same day or later sees it work.

| Status | Needs |
| --- | --- |
| untested | no report that counts |
| experimental | a report that verifies at least one capability |
| confirmed | reports from 3 different people, on 2 different systems or platforms (desktop and website), at least one capability all three verified, and no known issue |

Statuses are tracked per connection too: the Superlight was only tried through its receiver, so
its cable connection shows as not tried.

## Adding a report

1. Run `anygear report <vvvv:pppp> --out report.json` with the device plugged in. It goes
   through a few safe checks, putting every setting back as it was, and asks what you saw.
2. Put the file at `evidence/<definition-id>/<report-id>.json`, add `"reporter"` with your GitHub
   login, and run `node scripts/evidence.mjs --write`. It updates
   `definitions/evidence-status.tsv` and, for devices with a TOML definition, their `status`.
3. Open a pull request with those files. A maintainer reviews and merges it.

## Licence

Reports are contributed under the repository's licence (GPL-3.0-or-later), like everything else
here. They are facts about devices and contain no vendor code. Offering this folder under CC0
as well, so other device projects can reuse the facts freely, is a decision for the project's
owner and has not been made.
