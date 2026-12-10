import assert from "node:assert/strict";
import { test } from "node:test";
import { reportEndpoint, sendReport } from "../src/app/sendReport.ts";

const answering = (status: number, body: unknown) =>
  (async () => new Response(typeof body === "string" ? body : JSON.stringify(body), { status })) as unknown as typeof fetch;

test("the website posts to itself, the desktop app to anygear.app", () => {
  assert.equal(reportEndpoint(true), "/api/device-report");
  assert.equal(reportEndpoint(false), "https://anygear.app/api/device-report");
});

test("the JSON on screen is sent unchanged, as a JSON POST", async () => {
  let seen: RequestInit | undefined;
  const spy = (async (_url: string, init: RequestInit) => {
    seen = init;
    return Response.json({ ok: true, report_id: "r-1" }, { status: 201 });
  }) as unknown as typeof fetch;
  const json = '{\n  "a": 1\n}';
  assert.deepEqual(await sendReport(json, "/api/device-report", spy), { ok: true, id: "r-1" });
  assert.equal(seen?.method, "POST");
  assert.equal(seen?.body, json);
  assert.deepEqual(seen?.headers, { "Content-Type": "application/json" });
});

test("failures come back as words the person can act on", async () => {
  const refused = await sendReport("{}", "/x", answering(400, { error: "The report wasn't accepted.", problems: ["report.notes: too long"] }));
  assert.deepEqual(refused, { ok: false, message: "The report wasn't accepted. report.notes: too long" });
  const html = await sendReport("{}", "/x", answering(502, "<html>"));
  assert.deepEqual(html, { ok: false, message: "anygear.app answered 502." });
  const offline = await sendReport("{}", "/x", (async () => Promise.reject(new TypeError("offline"))) as unknown as typeof fetch);
  assert.equal(offline.ok, false);
});
