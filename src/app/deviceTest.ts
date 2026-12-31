/**
 * "Test this device": the guided report's logic, apart from the screen so it can be tested.
 *
 * The service plans a few safe checks (`device.report_plan`); the app walks through them one at
 * a time: a read is noted as it came, a write is made, asked about and put back before the next.
 * The service builds the report at the end. Nothing leaves the computer until the person chooses
 * to send, copy or save it.
 */

import type { CapabilityValue } from "./types.ts";

/** One check of the plan, as the service sends it. */
export interface Check {
  capability: string;
  kind: "read" | "write";
  /** For a write, what to ask once the change is made; for a read, what was read. */
  question: string;
  change?: CapabilityValue;
  restore?: CapabilityValue;
  requested?: number | string | boolean;
  original?: number | string | boolean;
  plausible?: boolean;
}

export interface Plan {
  name: string;
  definition: string;
  checks: Check[];
}

export type Observed = "yes" | "no" | "not_checked";

/** How one check went, as the service takes it for the report. */
export interface CheckResult {
  capability: string;
  kind: "read" | "write";
  requested?: number | string | boolean;
  original?: number | string | boolean;
  readback_matched?: boolean;
  observed?: Observed;
  restored?: boolean;
  plausible?: boolean;
}

/** The finished report: only the parts the app reads. */
export interface Report {
  report_id: string;
  result: "all_worked" | "some_worked" | "nothing_worked";
  [key: string]: unknown;
}

export const readResult = (check: Check): CheckResult => ({
  capability: check.capability,
  kind: "read",
  plausible: check.plausible === true,
});

/** A change that was read back (or not), seen (or not) and put back. */
export const writeResult = (check: Check, matched: boolean, observed: Observed): CheckResult => ({
  capability: check.capability,
  kind: "write",
  requested: check.requested,
  original: check.original,
  readback_matched: matched,
  observed,
  restored: true,
});

/** Whether a check went well: a sensible read, or a change read back that nobody saw fail. */
export const worked = (r: CheckResult): boolean =>
  r.kind === "read" ? r.plausible === true : r.readback_matched === true && r.observed !== "no";

/** One line per check for the screen: "DPI 800: seen working". */
export function resultLine(check: Check, r: CheckResult): string {
  if (r.kind === "read") return `${check.question}: ${r.plausible ? "read" : "read, but it doesn’t look right"}`;
  const what = typeof check.requested === "number" ? `${title(check.capability)} ${check.requested}` : String(check.requested ?? title(check.capability));
  if (!r.readback_matched) return `${what}: the device didn’t keep it`;
  return `${what}: ${r.observed === "yes" ? "seen working" : r.observed === "no" ? "kept, but didn’t behave that way" : "kept, not watched"}`;
}

const TITLES: Record<string, string> = {
  dpi: "DPI",
  polling_rate: "Polling rate",
  dpi_stages: "DPI steps",
  mouse_buttons: "Buttons",
  click_feel: "Click feel",
  wheel_range: "Rotation range",
  wheel_centering: "Centring",
  ffb_strength: "Force feedback strength",
  wheel_tuning: "Wheelbase settings",
  ffb_curve: "Force curve",
  pedal_ranges: "Pedal range",
  rim_lights: "RPM lights",
  actuation: "Actuation point",
  rapid_trigger: "Rapid trigger",
  lighting: "Lighting",
  key_map: "Keymap",
  battery: "Battery",
  live_input: "Input test",
  onboard_memory: "Onboard memory",
};

export const title = (capability: string): string => TITLES[capability] ?? capability.replaceAll("_", " ");

/** The "What you tried" text for the GitHub form, from the results. */
export function summary(checks: Check[], results: CheckResult[]): string {
  const lines = results.map((r, i) => `- ${resultLine(checks[i], r)}`);
  return `From AnyGear’s guided check (every change was put back):\n${lines.join("\n")}`;
}

/** A file name for a saved report: its device and id. */
export const reportName = (plan: Plan, report: Report): string => `${plan.name} ${report.report_id}`;
