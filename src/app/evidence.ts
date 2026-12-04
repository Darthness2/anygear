/** The status badge's words for what the evidence library says about a device. */

import { capabilityNames } from "../web/deviceList.ts";
import type { Evidence } from "./types.ts";

const connections = (e: Evidence) =>
  [...new Set(e.verified_matches.map((m) => (m.startsWith("wireless:") ? "wireless" : "cable")))].join(" and ");

/** "DPI, polling rate verified (wireless)", or null when nothing is verified. */
export function verifiedLine(e: Evidence | undefined): string | null {
  if (!e || e.verified.length === 0) return null;
  const names = capabilityNames(e.verified).map((n, i) => (i === 0 ? n : n.replace(/^(?![A-Z]{2})\w/, (c) => c.toLowerCase())));
  const over = connections(e);
  return `${names.join(", ")} verified${over ? ` (${over})` : ""}`;
}

/** The badge's longer explanation, for its tooltip. */
export function evidenceDetail(e: Evidence | undefined): string {
  const parts = ["Support for this device is new: it works, but few people have confirmed it yet."];
  const verified = verifiedLine(e);
  if (e && verified) {
    parts.push(`${verified}.`);
    if (e.read_back.length) parts.push(`Changed and read back, not yet watched: ${capabilityNames(e.read_back).join(", ")}.`);
    if (e.known_issues.length) parts.push(`Known issue: ${capabilityNames(e.known_issues).join(", ")}.`);
    parts.push(`Tested by ${e.reporters} ${e.reporters === 1 ? "person" : "people"}.`);
  }
  return parts.join(" ");
}
