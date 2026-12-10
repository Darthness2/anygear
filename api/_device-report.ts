// POST /api/device-report: a guided device report sent from the app or /app, with no GitHub
// account and no AnyGear account (design 7.1). Kept apart from the route so it can be tested
// without Vercel: `receive` takes the request and a place to store the report, and returns the
// answer. Files in api/ starting with "_" are helpers, not routes.
//
// What it keeps: the report exactly as sent, as a private file. What it never keeps: the
// sender's IP address (used only, in memory, to slow down floods) or any other header.

import schema from "../evidence/schema/device-report.v1.schema.json" with { type: "json" };
import { MAX_BYTES, lint, validateSchema } from "../scripts/evidence.mjs";

/** Where a report goes: a private file named `path` holding `body`. */
export type Store = (path: string, body: string) => Promise<void>;

/** Sends per address in a window before the endpoint says "slow down". */
export const LIMIT = { count: 5, windowMs: 10 * 60 * 1000 };

/**
 * The desktop app's own page addresses: Tauri serves the app from these, so its sends are
 * cross-origin. The website's /app sends from the same origin and needs no header.
 */
const APP_ORIGINS = new Set(["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"]);

/** Recent sends per address, in memory only: forgotten when the function instance stops. */
export class Limiter {
  private seen = new Map<string, number[]>();
  private limit: typeof LIMIT;
  constructor(limit = LIMIT) {
    this.limit = limit;
  }

  allow(key: string, now: number): boolean {
    const recent = (this.seen.get(key) ?? []).filter((t) => now - t < this.limit.windowMs);
    if (recent.length >= this.limit.count) {
      this.seen.set(key, recent);
      return false;
    }
    recent.push(now);
    this.seen.set(key, recent);
    if (this.seen.size > 10_000) this.seen.delete(this.seen.keys().next().value as string);
    return true;
  }
}

function cors(request: Request): Record<string, string> {
  const origin = request.headers.get("origin");
  if (!origin || !APP_ORIGINS.has(origin)) return {};
  return {
    "Access-Control-Allow-Origin": origin,
    "Access-Control-Allow-Methods": "POST, OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type",
    "Access-Control-Max-Age": "86400",
    Vary: "Origin",
  };
}

const answer = (request: Request, status: number, body: object, extra: Record<string, string> = {}) =>
  Response.json(body, { status, headers: { "Cache-Control": "no-store", ...cors(request), ...extra } });

/** Every reason this report can't be kept, written for the person who sent it. */
export function problems(report: unknown): string[] {
  if (typeof report !== "object" || report === null || Array.isArray(report)) return ["The report isn't a JSON object."];
  const r = report as Record<string, unknown>;
  const errors = [...validateSchema(schema, r), ...lint(r)];
  // A no-account report has no GitHub login, and only maintainers write maintainer reports.
  if ("reporter" in r) errors.push("report: leave out \"reporter\"; it is added when the report is filed");
  if (r.source !== "user") errors.push("report.source: must be \"user\"");
  return errors;
}

/** Where a report is kept: device-reports/<production|preview>/<day>/<report id>-<random>.json */
export function reportPath(report: { report_id: string }, env: string | undefined, now: Date, random: string): string {
  const where = env === "production" ? "production" : "preview";
  const day = now.toISOString().slice(0, 10);
  return `device-reports/${where}/${day}/${report.report_id}-${random}.json`;
}

export interface Deps {
  store: Store | null;
  limiter: Limiter;
  env?: string;
  now?: () => Date;
  random?: () => string;
}

const randomPart = () => crypto.randomUUID().slice(0, 8);

export async function receive(request: Request, deps: Deps): Promise<Response> {
  if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: cors(request) });
  if (request.method !== "POST") return answer(request, 405, { error: "Send the report with POST." }, { Allow: "POST, OPTIONS" });

  const type = request.headers.get("content-type") ?? "";
  if (!type.toLowerCase().startsWith("application/json")) {
    return answer(request, 415, { error: "Send the report as application/json." });
  }
  const declared = Number(request.headers.get("content-length") ?? 0);
  if (declared > MAX_BYTES) return answer(request, 413, { error: "The report is too big to be a device report." });

  // Vercel puts the caller's address first in x-forwarded-for; it is used here and never stored.
  const address = (request.headers.get("x-forwarded-for") ?? "").split(",")[0].trim() || "unknown";
  const now = deps.now?.() ?? new Date();
  if (!deps.limiter.allow(address, now.getTime())) {
    return answer(request, 429, { error: "Too many reports in a short time. Wait a few minutes and try again." }, { "Retry-After": "600" });
  }

  const text = await request.text();
  if (new TextEncoder().encode(text).length > MAX_BYTES) {
    return answer(request, 413, { error: "The report is too big to be a device report." });
  }
  let report: unknown;
  try {
    report = JSON.parse(text);
  } catch {
    return answer(request, 400, { error: "The report isn't valid JSON." });
  }
  const errors = problems(report);
  if (errors.length > 0) return answer(request, 400, { error: "The report wasn't accepted.", problems: errors.slice(0, 20) });

  if (!deps.store) return answer(request, 503, { error: "Sending reports isn't switched on yet. Use Send on GitHub instead." });
  const r = report as { report_id: string };
  try {
    await deps.store(reportPath(r, deps.env, now, (deps.random ?? randomPart)()), `${JSON.stringify(report, null, 2)}\n`);
  } catch {
    return answer(request, 502, { error: "The report couldn't be saved just now. Try again in a minute." });
  }
  return answer(request, 201, { ok: true, report_id: r.report_id });
}
