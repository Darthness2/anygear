// A browser smoke test of the built website: serves dist/ the way Vercel does (clean URLs, the
// /app rewrite and every header in vercel.json, the Content-Security-Policy included), opens each
// page in Chromium and fails if a page doesn't load, throws, logs an error or breaks the CSP.
//
//   npm run build && node scripts/smoke.mjs
//
// Needs Playwright's Chromium (`npx playwright install chromium`). The device-report API isn't
// served here; tests/device-report-api.test.ts covers it.

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { chromium } from "playwright";

const ROOT = new URL("../dist/", import.meta.url).pathname;
const vercel = JSON.parse(await readFile(new URL("../vercel.json", import.meta.url), "utf8"));
const HEADERS = Object.fromEntries(vercel.headers[0].headers.map((h) => [h.key, h.value]));
const REWRITES = Object.fromEntries(vercel.rewrites.map((r) => [r.source, r.destination]));

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".wasm": "application/wasm",
  ".woff2": "font/woff2",
  ".xml": "application/xml",
  ".txt": "text/plain",
};

/** The file Vercel would answer with: the path itself, or with .html added (cleanUrls). */
async function resolve(pathname) {
  const path = REWRITES[pathname] ?? pathname;
  const base = normalize(join(ROOT, decodeURIComponent(path)));
  if (!base.startsWith(ROOT)) return null;
  for (const candidate of [base, `${base}.html`, join(base, "index.html")]) {
    try {
      if ((await stat(candidate)).isFile()) return candidate;
    } catch {
      // try the next
    }
  }
  return null;
}

const server = createServer(async (req, res) => {
  const { pathname } = new URL(req.url, "http://localhost");
  // Vercel Analytics and Speed Insights scripts exist only on Vercel; answer them with nothing.
  if (pathname.startsWith("/_vercel/")) {
    res.writeHead(200, { ...HEADERS, "Content-Type": TYPES[".js"] }).end("");
    return;
  }
  const file = await resolve(pathname);
  if (!file) {
    res.writeHead(404, { ...HEADERS, "Content-Type": TYPES[".html"] }).end(await readFile(join(ROOT, "404.html")));
    return;
  }
  res.writeHead(200, { ...HEADERS, "Content-Type": TYPES[extname(file)] ?? "application/octet-stream" });
  res.end(await readFile(file));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const origin = `http://127.0.0.1:${server.address().port}`;

// Each page and text it must show once it has drawn.
const PAGES = [
  ["/", "AnyGear"],
  ["/download", "Download"],
  ["/devices", "Good to know"],
  ["/privacy", "Removing your data"],
  ["/legal", "Licence"],
  ["/app", "Running in this browser"],
  ["/no-such-page", "AnyGear"],
];

const browser = await chromium.launch();
const failures = [];
for (const [path, text] of PAGES) {
  const page = await browser.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`threw: ${e.message}`));
  page.on("console", (m) => {
    if (m.type() !== "error") return;
    const t = m.text();
    // The download page asks GitHub for releases; offline or rate-limited, it shows a fallback.
    if (/api\.github\.com|Failed to load resource.*(404|403)/.test(t) && !/Content Security Policy/.test(t)) return;
    problems.push(`console: ${t}`);
  });
  const response = await page.goto(origin + path, { waitUntil: "networkidle" });
  if (path !== "/no-such-page" && response?.status() !== 200) problems.push(`status ${response?.status()}`);
  try {
    await page.getByText(text).first().waitFor({ timeout: 10_000 });
  } catch {
    problems.push(`never showed “${text}”`);
  }
  console.log(`${problems.length ? "FAIL" : "ok  "} ${path}`);
  for (const p of problems) console.log(`     ${p}`);
  if (problems.length) failures.push(path);
  await page.close();
}
await browser.close();
server.close();
if (failures.length) {
  console.error(`\n${failures.length} page(s) failed: ${failures.join(", ")}`);
  process.exit(1);
}
