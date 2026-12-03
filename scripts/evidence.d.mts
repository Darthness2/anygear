// Types for scripts/evidence.mjs, so the website's tests can use it.

export interface Definition {
  id: string;
  status: string;
  capabilities: Set<string>;
  matches: { vendor_id?: string; product_id?: string; wireless_id?: string }[];
  file?: string;
}

export interface Derived {
  id: string;
  status: "untested" | "experimental" | "confirmed";
  verified: string[];
  readBack: string[];
  matches: string[];
  reporters: number;
  last: string;
  issues: string[];
}

// Reports are untyped JSON until they pass checkReport.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Report = any;

export const MAX_BYTES: number;
export function validateSchema(schema: object, value: unknown): string[];
export function lint(report: Report): string[];
export function capabilityNames(root?: string): Set<string>;
export function parseToml(text: string, file: string): Definition;
export function loadDefinitions(root?: string): Map<string, Definition>;
export function matchKey(report: Report, def: Definition): string | null;
export function checkReport(
  report: unknown,
  options: { schema: object; defs: Map<string, Definition>; capabilities: Set<string>; file?: string; bytes?: number },
): string[];
export function accepted(report: Report): boolean;
export function derive(reports: Report[], defs: Map<string, Definition>): Map<string, Derived>;
export function renderTsv(derived: Map<string, Derived>): string;
export function statusOf(derived: Map<string, Derived>, id: string): Derived["status"];
export function readEvidence(root?: string): {
  schema: object;
  defs: Map<string, Definition>;
  capabilities: Set<string>;
  reports: Report[];
  errors: string[];
};
