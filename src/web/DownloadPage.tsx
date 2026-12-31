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
import { KIND_NAMES, NEED_TESTERS, RAZER_KEYBOARDS, RAZER_MICE, STEELSERIES_MICE, SUPPORTED, VERIFIED_DEVICES, VIA_KEYBOARDS, about, type SupportedDevice } from "./supported.ts";
import { WEB_CAVEAT } from "./webCaveat.ts";

type Load =
  | { state: "loading" }
  | { state: "ready"; release: Release | null }
  | { state: "error" };

const ORDER: Platform[] = ["windows", "macos", "linux"];

const UNSIGNED_HELP: Record<Platform, string> = {
  windows: "If Windows shows “Windows protected your PC”, choose More info, then Run anyway.",
  macos: "If macOS says it can’t check the app, open System Settings, Privacy & Security, and choose Open anyway.",
  linux: "Make the AppImage executable (chmod +x) before running it, and add the device permission below.",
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
  // A browser can't tell an Intel Mac from one with Apple silicon, so a Mac gets both.
  const intelMac = platform === "macos" ? files.find((f) => f.platform === "macos" && !f.recommended) : undefined;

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
              Free for Windows, macOS and Linux. {VERIFIED_DEVICES} devices are verified on real hardware so far. AnyGear
              also knows {about(NEED_TESTERS)} more Logitech and Razer mice, Logitech wheels and keyboards with VIA or
              Vial from public facts; those need testers.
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
                  Download for {intelMac ? "Mac with Apple silicon" : PLATFORM_NAMES[best.platform]}
                </a>
                {intelMac && (
                  <a className="btn btn-secondary btn-large" href={intelMac.url}>
                    Mac with Intel
                  </a>
                )}
                <span className="mono best-meta">
                  {best.fileName}, {formatSize(best.size)}
                </span>
              </div>
            )}

            <p className="quiet-line">
              Rather not install anything? <a href="/app">Use AnyGear in your browser</a> (Chrome or Edge on a
              computer). {WEB_CAVEAT}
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

        <LinuxAccess />

        <CodeSigningPolicy />

        <SupportedList />
      </main>
      <SiteFooter />
    </>
  );
}

/** The rule file the .deb and .rpm install; AppImage users and the browser on Linux add it by hand. */
export const LINUX_RULES = "https://raw.githubusercontent.com/Darthness2/anygear/main/src-tauri/linux/70-anygear.rules";

/** Linux lets only root open devices unless a rule says otherwise. */
function LinuxAccess() {
  return (
    <section className="wrap unsigned" id="linux" aria-labelledby="linux-title">
      <div className="panel unsigned-panel">
        <h2 id="linux-title">Linux: let AnyGear open your devices</h2>
        <p>
          Linux lets only the administrator open devices unless a rule allows it. The .deb and .rpm packages add
          AnyGear’s rule for you. With the AppImage, or AnyGear in Chrome or Edge on Linux, add it once:
        </p>
        <pre className="mono linux-rules">
          <code>{`curl -fsSL ${LINUX_RULES} | sudo tee /etc/udev/rules.d/70-anygear.rules >/dev/null\nsudo udevadm control --reload-rules && sudo udevadm trigger`}</code>
        </pre>
        <p>
          It lets the person signed in to the computer open the devices AnyGear supports, nothing else.{" "}
          <a href={LINUX_RULES}>Read the rule file</a> first if you like.
        </p>
      </div>
    </section>
  );
}

/**
 * How AnyGear's installers are signed, and who may sign them. SignPath Foundation requires the download page to
 * say it signs the Windows builds; keep this true as the signing setup changes.
 */
function CodeSigningPolicy() {
  return (
    <section className="wrap unsigned" id="code-signing" aria-labelledby="code-signing-title">
      <div className="panel unsigned-panel">
        <h2 id="code-signing-title">Code signing policy</h2>
        <p>
          Windows: free code signing provided by <a href="https://about.signpath.io/">SignPath.io</a>, certificate by{" "}
          <a href="https://signpath.org/">SignPath Foundation</a>. AnyGear has applied, and Windows installers will be
          signed this way once the application is approved. Until then they are unsigned.
        </p>
        <p>macOS: builds are not signed or notarized by Apple yet.</p>
        <ul>
          <li>
            Every signed file is built by GitHub Actions from the public source code in{" "}
            <a href={REPO}>the AnyGear repository</a>. Nothing built on a personal computer is signed.
          </li>
          <li>
            Committers and reviewers: <a href="https://github.com/Darthness2">Darthness2</a>. Approvers (who approve
            each signing request): <a href="https://github.com/Darthness2">Darthness2</a>. Changes from other
            contributors are reviewed before they are merged.
          </li>
          <li>
            Privacy: AnyGear sends no information to other computers unless the person using it asks it to, apart from
            its update check, which asks GitHub whether a newer version exists. The{" "}
            <a href="/privacy">privacy page</a> lists everything.
          </li>
        </ul>
      </div>
    </section>
  );
}

/** What AnyGear can set up, by kind, with the way to the full list (/devices). */
function SupportedList() {
  const kinds: SupportedDevice["kind"][] = ["mouse", "keyboard", "wheel", "headset"];
  const ours = (k: SupportedDevice["kind"]) => SUPPORTED.filter((d) => d.kind === k);
  const by = (k: SupportedDevice["kind"], maker: string) => ours(k).filter((d) => d.name.startsWith(maker)).length;
  const lines: Record<SupportedDevice["kind"], string[]> = {
    mouse: [
      `${by("mouse", "Logitech")} Logitech mice: DPI, buttons, onboard memory, battery`,
      `${RAZER_MICE} Razer mice: DPI, DPI steps, polling rate, battery, lighting`,
      `${STEELSERIES_MICE} SteelSeries mice: DPI steps, polling rate, battery`,
      "Corsair Ironclaw RGB Wireless: DPI, polling rate, battery, brightness",
    ],
    keyboard: [
      "ATK RS7 Air: key travel, rapid trigger, snap tap, keymap, lighting",
      `${VIA_KEYBOARDS.toLocaleString("en")} keyboards with VIA or Vial: keymap on every layer, lighting`,
      `${RAZER_KEYBOARDS} Razer keyboards and keypads: lighting`,
      `${by("keyboard", "Logitech")} Logitech G keyboards: lighting, battery`,
      "Corsair Vanguard 96: polling rate, brightness",
    ],
    wheel: [`${ours("wheel").length} Logitech wheels: rotation range, centring or force feedback strength, pedal and button test`],
    headset: [
      `${by("headset", "Logitech")} Logitech headsets: battery, equaliser, sidetone, auto-off, lighting`,
      "Razer BlackShark V2 Pro (2023): battery, equaliser, sidetone, auto-off",
      "SteelSeries Arctis, HyperX Cloud and Audeze Maxwell: battery, sidetone and more, depending on the headset",
    ],
  };
  return (
    <section className="wrap supported" aria-labelledby="supported-title">
      <h2 id="supported-title">
        {VERIFIED_DEVICES} verified, {NEED_TESTERS.toLocaleString("en")} need testers
      </h2>
      <p className="quiet-line">
        {VERIFIED_DEVICES} devices have been verified on real hardware. The other {NEED_TESTERS.toLocaleString("en")} were
        added from public facts and nobody has tried them yet: AnyGear checks every change against
        the device’s limits. If you have one, Test this device in the app sends a report, no account needed.
      </p>
      <div className="platforms supported-grid">
        {kinds.map((k) => (
          <div className="platform" key={k}>
            <h2>{KIND_NAMES[k]}</h2>
            <ul className="files">
              {lines[k].map((line) => (
                <li key={line}>
                  <span>{line}</span>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <div className="actions">
        <a className="btn btn-secondary" href="/devices">
          Find your device
        </a>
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
