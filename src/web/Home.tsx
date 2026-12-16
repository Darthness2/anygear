import type { CSSProperties } from "react";
import { useEffect, useState } from "react";
import { Download as DownloadIcon } from "lucide-react";
import { REPO, SiteFooter, SiteHeader } from "./Chrome.tsx";
import { startMotion } from "./motion.ts";
import { FOUND_ON_ONE_DESK, formatId, makerCount } from "./devices.ts";
import {
  PLATFORM_NAMES,
  RELEASES_API,
  detectPlatform,
  downloadsFor,
  pickRelease,
  versionOf,
  type Platform,
  type Release,
} from "./releases.ts";
import { CLAIM, TOTAL_DEVICES, VIA_KEYBOARDS, about } from "./supported.ts";
import { WEB_CAVEAT } from "./webCaveat.ts";

/** Makers whose gear AnyGear has definitions for, as plain words (no logos). */
const MAKERS = ["Logitech", "Razer", "Wooting", "ATK", "Aula", "Keychron", "VIA and Vial keyboards"];

/** What Windows and macOS say about an installer that isn't signed yet, and how to get past it. */
const UNSIGNED_HINT: Record<Platform, string> = {
  windows: "If Windows warns you, choose More info, then Run anyway. Signed installers are coming.",
  macos: "If macOS can’t check the app, open System Settings, Privacy & Security, then Open anyway.",
  linux: "Make the AppImage executable, then add the device permission from the download page.",
};

interface Feature {
  id: string;
  title: string;
  text: string;
  points: string[];
  image: string;
  /** Width and height of the picture, so the page doesn't jump while it loads. */
  size: [number, number];
  alt: string;
}

const FEATURES: Feature[] = [
  {
    id: "keyboards",
    title: "Keyboards",
    text: "Set where each magnetic switch fires, turn on rapid trigger and snap tap, remap any key on any layer, and light it the way you like.",
    points: ["Actuation", "Rapid trigger", "Keymaps", "Lighting"],
    image: "/home/keyboard.webp",
    size: [1200, 561],
    alt: "AnyGear’s lighting tab, showing an ATK RS7 Air keyboard lit in blue",
  },
  {
    id: "mice",
    title: "Mice",
    text: "DPI steps, polling rate up to 8000 Hz, every button and the profile your mouse keeps in its own memory, so it works on any computer.",
    points: ["DPI steps", "Polling rate", "Buttons", "Onboard memory"],
    image: "/home/mouse.webp",
    size: [1112, 570],
    alt: "AnyGear’s DPI steps for a Logitech G Pro X Superlight: 400, 800, 1600, 3200 and 6400",
  },
  {
    id: "wheels",
    title: "Racing wheels",
    text: "Rotation range, centring and a live pedal test. AnyGear can also measure your wheel and write a force feedback LUT for Assetto Corsa and BeamNG.drive.",
    points: ["Rotation range", "Pedal test", "Force feedback LUT"],
    image: "/home/wheel.webp",
    size: [1200, 584],
    alt: "A force feedback LUT for a Logitech G29 in AnyGear: a curve that rises fast at light forces, ready to use in Assetto Corsa",
  },
];

const DESKTOP_EXTRAS = [
  {
    title: "Profiles that follow your game",
    text: "Link a profile to a game and AnyGear switches to it when the game comes to the front.",
  },
  {
    title: "Macros from any button",
    text: "Record keys, clicks and waits once, then play them from a mouse button or a key.",
  },
  {
    title: "Closes G HUB and Synapse for you",
    text: "They fight over the same devices. AnyGear notices when one is running and offers to close it.",
  },
];

const TRUST = [
  { title: "Open source", text: "Every line that talks to your gear is on GitHub, under the GPL." },
  { title: "No account", text: "Nothing to sign up for. Your settings stay on your computer." },
  { title: "Safe by default", text: "It never writes to a device it doesn’t recognise and never touches firmware." },
];

type Best = { platform: Platform; url: string; version: string } | null;

function visitorPlatform(): Platform | null {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  return detectPlatform(navigator.userAgent, nav.userAgentData?.platform);
}

/** The installer most people on this computer should get, straight from the latest release. */
function useBestDownload(platform: Platform | null): Best {
  const [best, setBest] = useState<Best>(null);
  useEffect(() => {
    if (!platform) return;
    let live = true;
    fetch(RELEASES_API, { headers: { Accept: "application/vnd.github+json" } })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((releases: Release[]) => {
        const release = pickRelease(releases);
        const file = release && downloadsFor(release).find((f) => f.platform === platform && f.recommended);
        if (live && release && file) setBest({ platform, url: file.url, version: versionOf(release) });
      })
      // Without the list, the button still goes to the download page.
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [platform]);
  return best;
}

function DownloadButton({ platform, best, large }: { platform: Platform | null; best: Best; large?: boolean }) {
  const label = platform ? `Download for ${PLATFORM_NAMES[platform]}` : "Download AnyGear";
  return (
    <a className={`btn btn-primary${large ? " btn-large" : ""}`} href={best?.url ?? "/download"}>
      <DownloadIcon size={large ? 18 : 16} strokeWidth={1.8} aria-hidden="true" />
      {label}
    </a>
  );
}

export function Home() {
  const [platform] = useState<Platform | null>(visitorPlatform);
  const best = useBestDownload(platform);
  const makers = makerCount(FOUND_ON_ONE_DESK);
  useEffect(startMotion, []);

  return (
    <>
      <SiteHeader page="home" />

      <main className="home">
        <section className="hero home-hero">
          <div className="wrap">
            <a className="badge home-badge" href="/download">
              <span className="status-dot" data-state="ok" />
              {best ? `Preview ${best.version} is out` : "Free preview"}
            </a>
            <h1>One app for every mouse, keyboard and wheel.</h1>
            <p className="lede">
              Stop running a different app for every brand. AnyGear is one free, open-source app
              for Logitech, Razer, Wooting, VIA keyboards and more, on Windows, macOS and Linux.
            </p>
            <div className="actions">
              <DownloadButton platform={platform} best={best} large />
              <a className="btn btn-secondary btn-large" href="/download">
                Other systems
              </a>
            </div>
            <p className="home-meta">
              {best ? (
                <>
                  <span className="mono">{best.version}</span> · {UNSIGNED_HINT[best.platform]}
                  {best.platform === "macos" && (
                    <>
                      {" "}
                      <a href="/download">Intel Mac?</a>
                    </>
                  )}
                </>
              ) : (
                "Free, with no account. Windows, macOS and Linux."
              )}
            </p>
          </div>

          <div className="wrap home-shot-wrap">
            <figure className="home-shot">
              <img
                src="/home/app.webp"
                width={2000}
                height={1250}
                alt="The AnyGear desktop app: a sidebar of devices and cards for two keyboards and three mice, each with its lighting, DPI or battery"
                fetchPriority="high"
              />
            </figure>
          </div>
        </section>

        <section className="wrap home-makers reveal" aria-labelledby="makers-title">
          <h2 id="makers-title" className="home-makers-title">
            Knows {about(TOTAL_DEVICES)} devices from
          </h2>
          <ul className="home-makers-list">
            {MAKERS.map((m) => (
              <li key={m}>{m}</li>
            ))}
          </ul>
          <p className="home-makers-note">
            {CLAIM}. <a href="/devices">Is yours one of them?</a>
          </p>
        </section>

        <section className="wrap home-features" aria-label="What AnyGear sets up">
          {FEATURES.map((f, i) => (
            <article key={f.id} className="home-feature reveal" data-flip={i % 2 === 1 || undefined}>
              <div className="home-feature-text">
                <h2>{f.title}</h2>
                <p>{f.text}</p>
                <ul className="home-points">
                  {f.points.map((p) => (
                    <li key={p}>{p}</li>
                  ))}
                </ul>
              </div>
              <figure className="home-feature-shot">
                <img src={f.image} alt={f.alt} width={f.size[0]} height={f.size[1]} loading="lazy" />
              </figure>
            </article>
          ))}
        </section>

        <section className="wrap home-ruled home-desktop reveal" aria-labelledby="desktop-title">
          <div className="home-desktop-head">
            <span className="badge badge-quiet">Desktop app</span>
            <h2 id="desktop-title">The desktop app does more</h2>
            <p>
              The download runs in the background, so it can react to what you’re doing. The browser
              version can’t.
            </p>
          </div>
          <div className="home-desktop-grid">
            {DESKTOP_EXTRAS.map((x) => (
              <div key={x.title} className="home-desktop-item">
                <h3>{x.title}</h3>
                <p>{x.text}</p>
              </div>
            ))}
          </div>
          <figure className="home-desktop-shot">
            <img
              src="/home/rivals.webp"
              width={1200}
              height={297}
              loading="lazy"
              alt="AnyGear’s notice: Logitech G HUB is running, with buttons to close it or keep it running"
            />
          </figure>
        </section>

        <section className="wrap home-ruled home-trust reveal" aria-labelledby="trust-title">
          <div className="home-trust-text">
            <h2 id="trust-title">Nothing hidden in the background</h2>
            <p>
              G HUB and Synapse are closed source, so whatever they do on your computer, you have to
              trust them. AnyGear is open source: every line that talks to your mouse or keyboard is
              public, so you can read it yourself.
            </p>
            <dl className="home-trust-list">
              {TRUST.map((t) => (
                <div key={t.title}>
                  <dt>{t.title}</dt>
                  <dd>{t.text}</dd>
                </div>
              ))}
            </dl>
            <a className="btn btn-secondary" href={REPO}>
              Read the code on GitHub
            </a>
          </div>

          <div className="panel panel-marked scan" aria-labelledby="scan-title">
            <div className="scan-bar">
              <h3 id="scan-title" className="scan-title">
                <span className="status-dot" data-state="ok" />
                {FOUND_ON_ONE_DESK.length} devices from {makers} makers
              </h3>
              <span className="mono scan-command">anygear list</span>
            </div>
            <table className="devices">
              <thead>
                <tr>
                  <th scope="col">Device</th>
                  <th scope="col">Made by</th>
                  <th scope="col" className="col-id">ID</th>
                </tr>
              </thead>
              <tbody>
                {FOUND_ON_ONE_DESK.map((d, i) => (
                  <tr key={formatId(d.vendorId, d.productId)} style={{ "--row": i } as CSSProperties}>
                    <td className="name">{d.name}</td>
                    <td className="maker">{d.maker}</td>
                    <td className="mono id col-id">{formatId(d.vendorId, d.productId)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <span className="scan-clip" aria-hidden="true">
              <span className="scan-line" />
            </span>
          </div>
        </section>

        <section className="wrap home-ruled home-testers reveal" aria-labelledby="testers-title">
          <h2 id="testers-title">Help your device go from Untested to verified</h2>
          <p>
            AnyGear knows {VIA_KEYBOARDS.toLocaleString("en")} VIA keyboards and hundreds of mice from
            public facts, but only a few have been tried on real hardware. Open yours in the app, press
            Test this device, and send the two-minute report. No account needed.
          </p>
          <a href="/devices">See every supported device</a>
        </section>

        <section className="home-final reveal" aria-labelledby="final-title">
          <div className="wrap home-final-inner">
            <h2 id="final-title">Set up all your gear in one place.</h2>
            <div className="actions">
              <DownloadButton platform={platform} best={best} large />
            </div>
            <p className="home-meta">
              Can’t install anything? <a href="/app">Use it in your browser</a>, in Chrome or Edge.{" "}
              {WEB_CAVEAT}
            </p>
          </div>
        </section>
      </main>

      <SiteFooter />
    </>
  );
}
