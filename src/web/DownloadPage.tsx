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
import { KIND_NAMES, SUPPORTED, type SupportedDevice } from "./supported.ts";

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
              Free for Windows, macOS and Linux. Change settings on {SUPPORTED.length} Logitech mice
              and wheels and ATK keyboards today, with more being added.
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

        <SupportedList />
      </main>
      <SiteFooter />
    </>
  );
}

/** Every device with a definition, by kind, saying which have been tried on a real one. */
function SupportedList() {
  const kinds: SupportedDevice["kind"][] = ["mouse", "keyboard", "wheel"];
  return (
    <section className="wrap supported" aria-labelledby="supported-title">
      <h2 id="supported-title">Devices AnyGear can set up</h2>
      <p className="quiet-line">
        Tested ones have worked on a real device. Untested ones were added from public facts: AnyGear
        reads their limits from the device and checks every change, but nobody has tried them yet.{" "}
        <a href={`${REPO}/issues`}>Tell us how yours goes</a>.
      </p>
      <div className="platforms supported-grid">
        {kinds.map((k) => (
          <div className="platform" key={k}>
            <h2>{KIND_NAMES[k]}</h2>
            <ul className="files">
              {SUPPORTED.filter((d) => d.kind === k).map((d) => (
                <li key={d.id}>
                  <span>{d.name}</span>
                  <span className="mono file-meta">{d.tested ? "Tested" : "Untested"}</span>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </section>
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
