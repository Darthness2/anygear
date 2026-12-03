import { useEffect, useState } from "react";
import { startMotion } from "./motion.ts";
import { REPO, SiteFooter, SiteHeader } from "./Chrome.tsx";
import {
  PLATFORM_NAMES,
  RELEASES_API,
  RELEASES_PAGE,
  detectPlatform,
  downloadsFor,
  formatSize,
  pickRelease,
  versionOf,
  type Download,
  type Platform,
  type Release,
} from "./releases.ts";

type Load =
  | { state: "loading" }
  | { state: "ready"; release: Release | null }
  | { state: "error" };

const ORDER: Platform[] = ["windows", "macos", "linux"];

const UNSIGNED_HELP: Record<Platform, string> = {
  windows: "If Windows shows “Windows protected your PC”, choose More info, then Run anyway.",
  macos: "If macOS says it can’t check the app, open System Settings, Privacy & Security, and choose Open anyway.",
  linux: "Make the AppImage executable (chmod +x) before running it.",
};

function visitorPlatform(): Platform | null {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  return detectPlatform(navigator.userAgent, nav.userAgentData?.platform);
}

export function DownloadPage() {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [platform] = useState<Platform | null>(visitorPlatform);

  useEffect(startMotion, []);

  useEffect(() => {
    fetch(RELEASES_API, { headers: { Accept: "application/vnd.github+json" } })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((releases: Release[]) => setLoad({ state: "ready", release: pickRelease(releases) }))
      .catch(() => setLoad({ state: "error" }));
  }, []);

  const release = load.state === "ready" ? load.release : null;
  const files = release ? downloadsFor(release) : [];
  const best = platform ? files.find((f) => f.platform === platform && f.recommended) : undefined;

  return (
    <>
      <SiteHeader page="download" />
      <main>
        <section className="hero hero-compact">
          <div className="wrap">
            {release && (
              <span className="badge">
                <span className="status-dot" data-state="warn" />
                Preview {versionOf(release)}
              </span>
            )}
            <h1>Download AnyGear</h1>
            <p className="lede">
              Free for Windows, macOS and Linux. Change settings on the Logitech G Pro X
              Superlight and G29 today, with more devices being added.
            </p>

            {load.state === "loading" && <p className="quiet-line">Checking for the latest build…</p>}

            {load.state === "error" && (
              <p className="quiet-line">
                The download list couldn’t load. <a href={RELEASES_PAGE}>Get the files on GitHub</a>.
              </p>
            )}

            {load.state === "ready" && release === null && (
              <p className="quiet-line">
                There’s no build to download yet. <a href={REPO}>Follow the project on GitHub</a> to
                hear when there is.
              </p>
            )}

            {best && (
              <div className="actions">
                <a className="btn btn-primary btn-large" href={best.url}>
                  Download for {PLATFORM_NAMES[best.platform]}
                </a>
                <span className="mono best-meta">
                  {best.fileName}, {formatSize(best.size)}
                </span>
              </div>
            )}

            <p className="quiet-line">
              Rather not install anything? <a href="/app">Use AnyGear in your browser</a> (Chrome or Edge on a
              computer).
            </p>
          </div>
        </section>

        {files.length > 0 && release && (
          <>
            <section className="wrap platforms" aria-label="All downloads">
              {ORDER.map((p) => (
                <PlatformColumn
                  key={p}
                  platform={p}
                  files={files.filter((f) => f.platform === p)}
                  current={p === platform}
                />
              ))}
            </section>

            <section className="wrap unsigned" aria-labelledby="unsigned-title">
              <div className="panel unsigned-panel">
                <h2 id="unsigned-title">Preview builds aren’t code-signed yet</h2>
                <p>
                  Your computer may warn you before opening AnyGear. That’s expected for
                  now. The files come straight from{" "}
                  <a href={release.html_url}>this release on GitHub</a>, built from the
                  public source code.
                </p>
                <ul>
                  {ORDER.map((p) => (
                    <li key={p}>
                      <strong>{PLATFORM_NAMES[p]}:</strong> {UNSIGNED_HELP[p]}
                    </li>
                  ))}
                </ul>
              </div>
            </section>
          </>
        )}
      </main>
      <SiteFooter />
    </>
  );
}

function PlatformColumn({
  platform,
  files,
  current,
}: {
  platform: Platform;
  files: Download[];
  current: boolean;
}) {
  return (
    <div className="platform" data-current={current || undefined}>
      <h2>
        {PLATFORM_NAMES[platform]}
        {current && <span className="badge">Your computer</span>}
      </h2>
      {files.length === 0 ? (
        <p className="quiet-line">Not in this build.</p>
      ) : (
        <ul className="files">
          {files.map((f) => (
            <li key={f.fileName}>
              <a href={f.url}>{f.label}</a>
              <span className="mono file-meta">{formatSize(f.size)}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
