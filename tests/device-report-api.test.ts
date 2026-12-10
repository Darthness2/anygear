import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { Limiter, problems, receive, reportPath, type Deps } from "../api/_device-report.ts";

const report = JSON.parse(readFileSync("tests/fixtures/evidence/from-core.json", "utf8"));
const URL_ = "https://anygear.app/api/device-report";

function post(body: unknown, headers: Record<string, string> = {}) {
  return new Request(URL_, {
    method: "POST",
    headers: { "content-type": "application/json", "x-forwarded-for": "203.0.113.7", ...headers },
    body: typeof body === "string" ? body : JSON.stringify(body),
  });
}

function deps(extra: Partial<Deps> = {}) {
  const saved: { path: string; body: string }[] = [];
  const d: Deps = {
    store: async (path, body) => void saved.push({ path, body }),
    limiter: new Limiter(),
    env: "production",
    now: () => new Date("2026-12-10T03:00:00Z"),
    random: () => "abcd1234",
    ...extra,
  };
  return { d, saved };
}

test("the report the app makes is accepted and kept exactly, privately named by day", async () => {
  const { d, saved } = deps();
  const res = await receive(post(report), d);
  assert.equal(res.status, 201);
  assert.deepEqual(await res.json(), { ok: true, report_id: report.report_id });
  assert.equal(saved.length, 1);
  assert.equal(saved[0].path, `device-reports/production/2026-12-10/${report.report_id}-abcd1234.json`);
  assert.deepEqual(JSON.parse(saved[0].body), report);
  // Nothing about the sender is stored: not the address, not a header.
  assert.ok(!saved[0].body.includes("203.0.113.7"));
});

test("preview deployments keep reports apart from production", () => {
  assert.match(reportPath(report, "preview", new Date("2026-12-10T00:00:00Z"), "x"), /^device-reports\/preview\/2026-12-10\//);
  assert.match(reportPath(report, undefined, new Date("2026-12-10T00:00:00Z"), "x"), /^device-reports\/preview\//);
});

test("reports that break the schema or carry personal data are refused, and not stored", async () => {
  const bad = [
    { ...report, extra: 1 },
    { ...report, notes: "serial number: 2032ABCD9912" },
    { ...report, notes: "write to me at someone@example.com" },
    { ...report, reporter: "someone" },
    { ...report, source: "maintainer" },
    [report],
    "not json",
  ];
  for (const body of bad) {
    const { d, saved } = deps();
    const res = await receive(post(body), d);
    assert.equal(res.status, 400, JSON.stringify(body).slice(0, 80));
    assert.equal(saved.length, 0);
  }
  assert.deepEqual(problems(report), []);
});

test("only JSON POSTs of a sensible size are taken", async () => {
  const { d } = deps();
  assert.equal((await receive(new Request(URL_), d)).status, 405);
  assert.equal((await receive(post(report, { "content-type": "text/plain" }), d)).status, 415);
  const huge = JSON.stringify({ ...report, notes: "a".repeat(70 * 1024) });
  assert.equal((await receive(post(huge), d)).status, 413);
});

test("one address can't flood the store", async () => {
  const { d, saved } = deps({ limiter: new Limiter({ count: 2, windowMs: 60_000 }) });
  assert.equal((await receive(post(report), d)).status, 201);
  assert.equal((await receive(post(report), d)).status, 201);
  const third = await receive(post(report), d);
  assert.equal(third.status, 429);
  assert.equal(third.headers.get("retry-after"), "600");
  // Another address is still fine, and the window passing lets the first one in again.
  assert.equal((await receive(post(report, { "x-forwarded-for": "198.51.100.1" }), d)).status, 201);
  const later = { ...d, now: () => new Date("2026-12-10T03:05:00Z") };
  assert.equal((await receive(post(report), later)).status, 201);
  assert.equal(saved.length, 4);
});

test("with no store connected it says so, so the app offers GitHub instead", async () => {
  const { d } = deps({ store: null });
  const res = await receive(post(report), d);
  assert.equal(res.status, 503);
});

test("a store failure is a retryable error, not a crash", async () => {
  const { d } = deps({ store: async () => Promise.reject(new Error("down")) });
  assert.equal((await receive(post(report), d)).status, 502);
});

test("the desktop app may send from its own origin; other sites get no CORS header", async () => {
  const { d } = deps();
  for (const origin of ["tauri://localhost", "http://tauri.localhost"]) {
    const pre = await receive(new Request(URL_, { method: "OPTIONS", headers: { origin } }), d);
    assert.equal(pre.status, 204);
    assert.equal(pre.headers.get("access-control-allow-origin"), origin);
  }
  const res = await receive(post(report, { origin: "https://evil.example" }), d);
  assert.equal(res.headers.get("access-control-allow-origin"), null);
});
