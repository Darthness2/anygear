import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";

const IMAGE = "https://anygear.app/og-image.png";
const ALT = "AnyGear — one app for everything you plug in. Free, open source, on Windows, macOS and Linux.";

/** The content of one meta tag, matched the way the HTML files write it. */
function meta(html: string, attr: "property" | "name", key: string): string {
  const found = html.match(new RegExp(`<meta ${attr}="${key}" content="([^"]*)" \\/>`));
  assert.ok(found, `missing <meta ${attr}="${key}">`);
  return found[1];
}

test("the homepage head has a large Open Graph and X card for the approved image", () => {
  const html = readFileSync("index.html", "utf8");
  assert.equal(meta(html, "property", "og:title"), "AnyGear");
  assert.equal(
    meta(html, "property", "og:description"),
    "One open-source app to configure every keyboard, mouse and wheel you plug in, whatever the brand. Windows, macOS and Linux.",
  );
  assert.equal(meta(html, "property", "og:type"), "website");
  assert.equal(meta(html, "property", "og:url"), "https://anygear.app/");
  assert.equal(meta(html, "property", "og:image"), IMAGE);
  assert.equal(meta(html, "property", "og:image:width"), "1200");
  assert.equal(meta(html, "property", "og:image:height"), "630");
  assert.equal(meta(html, "property", "og:image:alt"), ALT);
  assert.equal(meta(html, "name", "twitter:card"), "summary_large_image");
  assert.equal(meta(html, "name", "twitter:title"), "AnyGear");
  assert.equal(
    meta(html, "name", "twitter:description"),
    "One open-source app to configure every keyboard, mouse and wheel you plug in, whatever the brand. Windows, macOS and Linux.",
  );
  assert.equal(meta(html, "name", "twitter:image"), IMAGE);
  assert.equal(meta(html, "name", "twitter:image:alt"), ALT);
  assert.match(html, /<meta name="theme-color" content="#000000" \/>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/anygear\.app\/" \/>/);

  assert.equal(existsSync("public/og-image.png"), true, "public/og-image.png is served at the site root");
  const png = readFileSync("public/og-image.png");
  assert.equal(png.subarray(12, 16).toString("ascii"), "IHDR");
  assert.equal(png.readUInt32BE(16), 1200);
  assert.equal(png.readUInt32BE(20), 630);
});

test("each public page points its own absolute URL at the same preview image", () => {
  const pages: [string, string][] = [
    ["download.html", "https://anygear.app/download"],
    ["devices.html", "https://anygear.app/devices"],
    ["web-app.html", "https://anygear.app/app"],
    ["privacy.html", "https://anygear.app/privacy"],
    ["legal.html", "https://anygear.app/legal"],
  ];
  for (const [file, url] of pages) {
    const html = readFileSync(file, "utf8");
    assert.equal(meta(html, "property", "og:url"), url, file);
    assert.equal(meta(html, "property", "og:image"), IMAGE, file);
    assert.equal(meta(html, "property", "og:image:width"), "1200", file);
    assert.equal(meta(html, "property", "og:image:height"), "630", file);
    assert.equal(meta(html, "property", "og:image:alt"), ALT, file);
    assert.equal(meta(html, "name", "twitter:card"), "summary_large_image", file);
    assert.equal(meta(html, "name", "twitter:image"), IMAGE, file);
    assert.equal(meta(html, "name", "twitter:image:alt"), ALT, file);
    assert.equal(meta(html, "name", "twitter:title"), meta(html, "property", "og:title"), file);
    assert.equal(meta(html, "name", "twitter:description"), meta(html, "property", "og:description"), file);
  }
});
