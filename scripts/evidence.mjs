#!/usr/bin/env node
// The evidence library: checks every device report in evidence/ and works out each device's
// status from them.
//
//   node scripts/evidence.mjs            check the reports and print what they add up to
//   node scripts/evidence.mjs --check    also fail if definitions/evidence-status.tsv or a
//                                        definition's status doesn't match the reports (CI)
//   node scripts/evidence.mjs --write    rewrite evidence-status.tsv and every TOML status
//   node scripts/evidence.mjs <file>...  check single reports (for example one sent in an issue)
//
// No dependencies: the schema is checked by the small validator below, which knows the parts of
// JSON Schema that evidence/schema/device-report.v1.schema.json uses. Reports are data only;
// nothing in them is ever run or sent to a device.

import { readdirSync, readFileSync, statSync, writeFileSync, existsSync } from "node:fs";
import { join, relative, basename, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
export const MAX_BYTES = 64 * 1024;
const STATUS_FILE = "definitions/evidence-status.tsv";
const SCHEMA_FILE = "evidence/schema/device-report.v1.schema.json";

// ---------------------------------------------------------------- schema

const typeOf = (v) =>
  v === null ? "null" : Array.isArray(v) ? "array" : Number.isInteger(v) ? "integer" : typeof v;

/** Every way `value` breaks `schema`, as "where: what" lines. */
export function validateSchema(schema, value, root = schema, path = "report") {
  if (schema.$ref) {
    const target = schema.$ref.replace(/^#\//, "").split("/").reduce((o, k) => o?.[k], root);
    if (!target) return [`${path}: the schema has no ${schema.$ref}`];
    return validateSchema(target, value, root, path);
  }
  const errors = [];
  const t = typeOf(value);
  if ("const" in schema && value !== schema.const) return [`${path}: must be ${JSON.stringify(schema.const)}`];
  if (schema.enum && !schema.enum.includes(value)) {
    return [`${path}: must be one of ${schema.enum.map((e) => JSON.stringify(e)).join(", ")}`];
  }
  if (schema.type) {
    const allowed = [schema.type].flat();
    const ok = allowed.includes(t) || (t === "integer" && allowed.includes("number"));
    if (!ok) return [`${path}: must be ${allowed.join(" or ")}, not ${t}`];
  }
  if (t === "string") {
    if (schema.maxLength !== undefined && value.length > schema.maxLength) {
      errors.push(`${path}: longer than ${schema.maxLength} characters`);
    }
    if (schema.pattern && !new RegExp(schema.pattern, "u").test(value)) {
      errors.push(`${path}: ${JSON.stringify(value.slice(0, 60))} isn't in the expected form`);
    }
  }
  if (t === "integer" || t === "number") {
    if (schema.minimum !== undefined && value < schema.minimum) errors.push(`${path}: below ${schema.minimum}`);
    if (schema.maximum !== undefined && value > schema.maximum) errors.push(`${path}: above ${schema.maximum}`);
  }
  if (t === "array") {
    if (schema.minItems !== undefined && value.length < schema.minItems) errors.push(`${path}: needs at least ${schema.minItems}`);
    if (schema.maxItems !== undefined && value.length > schema.maxItems) errors.push(`${path}: more than ${schema.maxItems}`);
    if (schema.items) value.forEach((item, i) => errors.push(...validateSchema(schema.items, item, root, `${path}[${i}]`)));
  }
  if (t === "object") {
    for (const key of schema.required ?? []) if (!(key in value)) errors.push(`${path}: "${key}" is missing`);
    for (const [key, v] of Object.entries(value)) {
      const sub = schema.properties?.[key];
      if (sub) errors.push(...validateSchema(sub, v, root, `${path}.${key}`));
      else if (schema.additionalProperties === false) errors.push(`${path}: unknown field "${key}"`);
    }
  }
  if (schema.oneOf) {
    const results = schema.oneOf.map((s) => validateSchema(s, value, root, path));
    const passing = results.filter((r) => r.length === 0).length;
    if (passing === 0) errors.push(...results.reduce((a, b) => (b.length < a.length ? b : a)));
    else if (passing > 1) errors.push(`${path}: matches more than one form`);
  }
  return errors;
}

// ---------------------------------------------------------------- personal data

/** Things that must never be in a report, checked in every free-text field. */
const FORBIDDEN = [
  [/[^\s@]+@[^\s@]+\.[a-z]{2,}/i, "an email address"],
  [/\b(?:\d{1,3}\.){3}\d{1,3}\b/, "an IP address"],
  [/\b[0-9a-f]{2}([:-])[0-9a-f]{2}(?:\1[0-9a-f]{2}){4}\b/i, "a hardware (MAC) address"],
  [/\{?\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b\}?/i, "an ID like an audio container ID"],
  [/\\\\[?.]\\|hid#|usb#vid_|\/dev\/|IOService/i, "a device path"],
  [/[a-z]:\\users\\|\/home\/|\/Users\//i, "a path with a user name"],
  [/serial(?:\s*(?:number|no\.?|#))?\s*[:=#]?\s*[A-Z0-9]{4,}/i, "a serial number"],
  [/\b(?=[A-Z0-9]*[A-Z])(?=[A-Z0-9]*\d)[A-Z0-9]{10,}\b/, "a code shaped like a serial number"],
  [/\b[0-9a-f]{16,}\b/i, "a long hex string (only report_descriptor_hex may hold one)"],
];

/** Where personal data could hide: every string a person or the app writes freely. */
function freeText(report) {
  const out = [];
  const add = (path, v) => typeof v === "string" && out.push([path, v]);
  add("notes", report.notes);
  add("device.name_string", report.device?.name_string);
  add("device.firmware", report.device?.firmware);
  add("anygear.browser", report.anygear?.browser);
  (Array.isArray(report.checks) ? report.checks : []).forEach((c, i) => {
    for (const k of ["requested", "original", "value"]) add(`checks[${i}].${k}`, c?.[k]);
  });
  return out;
}

export function lint(report) {
  const errors = [];
  for (const [path, text] of freeText(report)) {
    const hit = FORBIDDEN.find(([re]) => re.test(text));
    if (hit) errors.push(`report.${path}: looks like it contains ${hit[1]}; leave it out`);
  }
  return errors;
}

// ---------------------------------------------------------------- definitions

const hex4 = (n) => n.toString(16).padStart(4, "0");

/** The capability names the Rust gate knows, read from its source so the two can't drift. */
export function capabilityNames(root = ROOT) {
  const rust = readFileSync(join(root, "crates/anygear-core/src/definitions.rs"), "utf8");
  const list = /pub const CAPABILITIES: &\[&str\] = &\[([\s\S]*?)\];/.exec(rust)?.[1] ?? "";
  return new Set([...list.matchAll(/"(\w+)"/g)].map((m) => m[1]));
}

/** One TOML definition: its id, status, capabilities and [[match]] entries. */
export function parseToml(text, file) {
  const field = (k) => new RegExp(`^${k} = "([^"]*)"`, "m").exec(text)?.[1];
  const capsList = /^capabilities = \[([^\]]*)\]/m.exec(text)?.[1] ?? "";
  const matches = [];
  for (const block of text.split(/^\[\[match\]\]/m).slice(1)) {
    const own = block.split(/^\[(?!\[)/m)[0].split(/^\[\[/m)[0];
    const num = (k) => {
      const m = new RegExp(`^${k} = (0x[0-9a-fA-F]+|\\d+)`, "m").exec(own);
      return m ? hex4(Number(m[1])) : undefined;
    };
    matches.push({ vendor_id: num("vendor_id"), product_id: num("product_id"), wireless_id: num("wireless_id") });
  }
  return {
    id: field("id"),
    status: field("status") ?? "untested",
    capabilities: new Set([...capsList.matchAll(/"(\w+)"/g)].map((m) => m[1])),
    matches,
    file,
  };
}

const rows = (tsv) => tsv.split("\n").filter((l) => l.trim() && !l.startsWith("#"));

/** The SteelSeries protocols that ask for the battery (steelseries_mouse.rs). */
const STEELSERIES_BATTERY = /wireless|wired|^rival-650/;

/** Every definition AnyGear bundles, by id: the TOML files, VIA's keyboards, Razer's and SteelSeries' mice. */
export function loadDefinitions(root = ROOT) {
  const defs = new Map();
  const dir = join(root, "definitions");
  for (const name of readdirSync(dir).filter((n) => n.endsWith(".toml"))) {
    const def = parseToml(readFileSync(join(dir, name), "utf8"), `definitions/${name}`);
    if (def.id) defs.set(def.id, def);
  }
  for (const line of rows(readFileSync(join(dir, "via/keyboards.tsv"), "utf8"))) {
    const [id, , , , zones, options] = line.split("\t");
    const [vendor, product] = id.split("-");
    const caps = new Set(["key_map"]);
    if (zones?.trim()) caps.add("lighting");
    if (options?.trim()) caps.add("layout_options");
    defs.set(`via-${id}`, { id: `via-${id}`, status: "untested", capabilities: caps, matches: [{ vendor_id: vendor, product_id: product }] });
  }
  for (const line of rows(readFileSync(join(dir, "razer/mice.tsv"), "utf8"))) {
    const [pid, , dpi, poll, , battery] = line.split("\t");
    const caps = new Set();
    if (dpi?.trim()) caps.add("dpi");
    if (poll?.trim()) caps.add("polling_rate");
    if (battery?.trim()) caps.add("battery");
    defs.set(`razer-${pid}`, { id: `razer-${pid}`, status: "untested", capabilities: caps, matches: [{ vendor_id: "1532", product_id: pid }] });
  }
  for (const line of rows(readFileSync(join(dir, "steelseries/mice.tsv"), "utf8"))) {
    const [pid, , protocol] = line.split("\t");
    const caps = new Set(["dpi_stages", "polling_rate"]);
    if (STEELSERIES_BATTERY.test(protocol)) caps.add("battery");
    defs.set(`steelseries-${pid}`, { id: `steelseries-${pid}`, status: "untested", capabilities: caps, matches: [{ vendor_id: "1038", product_id: pid }] });
  }
  return defs;
}

// ---------------------------------------------------------------- one report

/** The [[match]] a report's IDs stand for, as "usb:c094" or "wireless:4093", or null. */
export function matchKey(report, def) {
  const d = report.device ?? {};
  if (d.connection === "receiver") {
    const hit = def.matches.some((m) => m.vendor_id === d.vendor_id && m.wireless_id && m.wireless_id === d.wireless_id);
    return hit ? `wireless:${d.wireless_id}` : null;
  }
  const hit = def.matches.some((m) => m.vendor_id === d.vendor_id && m.product_id && m.product_id === d.product_id);
  return hit ? `usb:${d.product_id}` : null;
}

/**
 * Everything wrong with one report. `file` (relative to the repository) is given for reports in
 * evidence/, which must also name who sent them and sit where their IDs say.
 */
export function checkReport(report, { schema, defs, capabilities, file, bytes }) {
  if (bytes !== undefined && bytes > MAX_BYTES) return [`larger than ${MAX_BYTES / 1024} KB`];
  if (typeOf(report) !== "object") return ["a report is one JSON object"];
  const errors = [...validateSchema(schema, report), ...lint(report)];
  const id = report.device?.definition_id;
  const def = typeof id === "string" ? defs.get(id) : undefined;
  if (typeof id === "string" && !def) errors.push(`report.device.definition_id: no definition is called "${id}"`);
  if (def) {
    if (!matchKey(report, def)) {
      const d = report.device;
      const ids = d.connection === "receiver" ? `${d.vendor_id}, wireless ${d.wireless_id}` : `${d.vendor_id}:${d.product_id}`;
      errors.push(`report.device: ${ids} (${d.connection}) matches none of ${id}'s [[match]] entries`);
    }
    (Array.isArray(report.checks) ? report.checks : []).forEach((c, i) => {
      if (typeof c?.capability !== "string") return;
      if (!capabilities.has(c.capability)) errors.push(`report.checks[${i}]: AnyGear has no capability "${c.capability}"`);
      else if (!def.capabilities.has(c.capability)) errors.push(`report.checks[${i}]: ${id} doesn't list "${c.capability}"`);
    });
  }
  if (file) {
    if (!report.reporter) errors.push(`report: "reporter" is missing (the GitHub login of whoever sent it)`);
    const want = `evidence/${id}/${report.report_id}.json`;
    if (file.replaceAll("\\", "/") !== want) errors.push(`should be at ${want}`);
  }
  return errors;
}

/** Whether a check verifies its capability: seen working, or a plausible read. */
const verifies = (c) => (c.kind === "write" ? c.readback_matched && c.observed === "yes" : c.plausible === true);
/** Whether the driver at least read a change back and put things back as they were. */
const readBack = (c) => c.kind === "write" && c.readback_matched && c.restored;

/** A report counts when one write was read back and restored, or one read made sense. */
export const accepted = (report) => report.checks.some((c) => readBack(c) || (c.kind === "read" && c.plausible));

// ---------------------------------------------------------------- status

/**
 * What the reports add up to, per definition: status, verified capabilities, capabilities only
 * read back, connections tried, number of reporters, the latest date and known issues.
 * `reports` must already have passed checkReport.
 */
export function derive(reports, defs) {
  const by = new Map();
  for (const r of reports) {
    const id = r.device.definition_id;
    if (!by.has(id)) by.set(id, []);
    by.get(id).push(r);
  }
  const out = new Map();
  for (const [id, list] of [...by].sort(([a], [b]) => a.localeCompare(b))) {
    const def = defs.get(id);
    const good = list.filter(accepted);
    const verified = new Set();
    const readOnly = new Set();
    const matches = new Set();
    for (const r of good) {
      const v = r.checks.filter(verifies);
      v.forEach((c) => verified.add(c.capability));
      r.checks.filter(readBack).forEach((c) => readOnly.add(c.capability));
      if (v.length) matches.add(matchKey(r, def));
    }
    // Seen not working, unless a report from the same day or later saw it work.
    const issues = new Set();
    for (const r of list) {
      for (const c of r.checks.filter((c) => c.kind === "write" && c.observed === "no")) {
        const fixed = good.some((g) => g.created >= r.created && g !== r && g.checks.some((k) => k.capability === c.capability && verifies(k)));
        if (!fixed) issues.add(c.capability);
      }
    }
    const reporters = new Set(good.map((r) => r.reporter ?? "anonymous"));
    let status = verified.size ? "experimental" : "untested";
    const proving = good.filter((r) => r.checks.some(verifies));
    const people = new Set(proving.map((r) => r.reporter ?? "anonymous"));
    const systems = Math.max(new Set(proving.map((r) => r.anygear.os)).size, new Set(proving.map((r) => r.anygear.platform)).size);
    const shared = [...verified].some(
      (cap) => new Set(proving.filter((r) => r.checks.some((c) => c.capability === cap && verifies(c))).map((r) => r.reporter ?? "anonymous")).size >= 3,
    );
    if (people.size >= 3 && systems >= 2 && shared && issues.size === 0) status = "confirmed";
    const order = (set) => [...set].sort();
    out.set(id, {
      id,
      status,
      verified: order(verified),
      readBack: order([...readOnly].filter((c) => !verified.has(c))),
      matches: order(matches),
      reporters: reporters.size,
      last: list.map((r) => r.created).sort().at(-1),
      issues: order(issues),
    });
  }
  return out;
}

const HEADER = [
  "# Generated by scripts/evidence.mjs from the reports in evidence/; don't edit by hand.",
  "# definition_id, status, verified capabilities, capabilities only read back, connections that",
  "# verified something (usb:<product> or wireless:<id>), reporters, latest report, known issues.",
];

export function renderTsv(derived) {
  const lines = [...derived.values()].map((d) =>
    [d.id, d.status, d.verified.join(","), d.readBack.join(","), d.matches.join(","), d.reporters, d.last, d.issues.join(",")].join("\t"),
  );
  return [...HEADER, ...lines].join("\n") + "\n";
}

export const statusOf = (derived, id) => derived.get(id)?.status ?? "untested";

// ---------------------------------------------------------------- the folder

/** Every report file under evidence/, read and checked. */
export function readEvidence(root = ROOT) {
  const schema = JSON.parse(readFileSync(join(root, SCHEMA_FILE), "utf8"));
  const defs = loadDefinitions(root);
  const capabilities = capabilityNames(root);
  const dir = join(root, "evidence");
  const reports = [];
  const errors = [];
  const seen = new Set();
  for (const folder of readdirSync(dir)) {
    const path = join(dir, folder);
    if (folder === "schema" || !statSync(path).isDirectory()) continue;
    for (const name of readdirSync(path)) {
      const file = relative(root, join(path, name)).replaceAll("\\", "/");
      if (!name.endsWith(".json")) {
        errors.push(`${file}: only report files (.json) belong here`);
        continue;
      }
      const text = readFileSync(join(path, name), "utf8");
      let report;
      try {
        report = JSON.parse(text);
      } catch (e) {
        errors.push(`${file}: not valid JSON (${e.message})`);
        continue;
      }
      const problems = checkReport(report, { schema, defs, capabilities, file, bytes: Buffer.byteLength(text) });
      if (seen.has(report.report_id)) problems.push(`report_id ${report.report_id} is used twice`);
      seen.add(report.report_id);
      if (problems.length) errors.push(...problems.map((p) => `${file}: ${p}`));
      else reports.push(report);
    }
  }
  return { schema, defs, capabilities, reports, errors };
}

function main(args) {
  const write = args.includes("--write");
  const check = args.includes("--check");
  const files = args.filter((a) => !a.startsWith("--"));
  const { schema, defs, capabilities, reports, errors } = readEvidence();

  if (files.length) {
    let bad = 0;
    for (const f of files) {
      const text = readFileSync(f, "utf8");
      let problems;
      try {
        problems = checkReport(JSON.parse(text), { schema, defs, capabilities, bytes: Buffer.byteLength(text) });
      } catch (e) {
        problems = [`not valid JSON (${e.message})`];
      }
      if (problems.length) bad++;
      console.log(problems.length ? `${f}: not accepted\n  ${problems.join("\n  ")}` : `${f}: valid`);
    }
    process.exit(bad ? 1 : 0);
  }

  const derived = derive(reports, defs);
  const tsv = renderTsv(derived);
  const tomls = [...defs.values()].filter((d) => d.file);
  const wrongStatus = tomls.filter((d) => d.status !== statusOf(derived, d.id));

  if (write && errors.length === 0) {
    writeFileSync(join(ROOT, STATUS_FILE), tsv);
    for (const d of wrongStatus) {
      const path = join(ROOT, d.file);
      const text = readFileSync(path, "utf8");
      writeFileSync(path, text.replace(/^status = "[^"]*"/m, `status = "${statusOf(derived, d.id)}"`));
      console.log(`${d.file}: status ${d.status} -> ${statusOf(derived, d.id)}`);
    }
  }
  if (check) {
    const current = existsSync(join(ROOT, STATUS_FILE)) ? readFileSync(join(ROOT, STATUS_FILE), "utf8").replaceAll("\r\n", "\n") : "";
    if (current !== tsv) errors.push(`${STATUS_FILE} is out of date: run node scripts/evidence.mjs --write`);
    for (const d of wrongStatus) {
      errors.push(`${d.file}: status is "${d.status}" but the reports in evidence/ say "${statusOf(derived, d.id)}" (run --write)`);
    }
  }

  for (const d of derived.values()) {
    const what = d.verified.length ? `verified ${d.verified.join(", ")}` : "nothing verified";
    console.log(`${d.id}: ${d.status}, ${what} (${d.reporters} reporter${d.reporters === 1 ? "" : "s"})`);
  }
  console.log(`${reports.length} report${reports.length === 1 ? "" : "s"} checked.`);
  if (errors.length) {
    console.error(`\n${errors.length} problem${errors.length === 1 ? "" : "s"}:\n  ${errors.join("\n  ")}`);
    process.exit(1);
  }
  if (wrongStatus.length === 0 || write) console.log("Every definition's status matches its reports.");
}

if (process.argv[1] && basename(process.argv[1]) === "evidence.mjs") main(process.argv.slice(2));
