import type { CSSProperties } from "react";
import { useEffect } from "react";
import { REPO, SiteFooter, SiteHeader } from "./Chrome.tsx";
import { startMotion } from "./motion.ts";
import { FOUND_ON_ONE_DESK, formatId, makerCount } from "./devices.ts";
import { CLAIM } from "./supported.ts";
import { WEB_CAVEAT } from "./webCaveat.ts";


const PRINCIPLES = [
  {
    title: "Protocols, not brands",
    text: "Whole families of devices share a protocol. AnyGear learns the protocol once, so supporting a new model is usually a small data file.",
  },
  {
    title: "Ask for your device",
    text: "If yours isn’t on the list, ask for it with its USB ID. A device from a family AnyGear already speaks usually needs only a small data file.",
  },
  {
    title: "Safe by default",
    text: "It never writes to a device it doesn’t recognise, never touches firmware, and never sends anything you type.",
  },
];

const MILESTONES = [
  { done: true, text: "Find every device that’s plugged in" },
  { done: true, text: "Logitech mice: DPI, buttons and onboard memory" },
  { done: true, text: "The desktop app, with profiles" },
  { done: true, text: "Logitech wheels: rotation range, centring and a pedal test" },
  { done: true, text: "Hall effect keyboards: rapid trigger, snap tap and keymaps" },
  { done: true, text: "Razer mice, and keyboards with VIA or Vial" },
  { done: true, text: "AnyGear in the browser, with nothing to install" },
  { done: true, text: "Force feedback LUTs for Assetto Corsa and BeamNG.drive (G29)" },
  { done: false, text: "Add an unsupported device from inside the app" },
  { done: false, text: "Signed installers and the first full release" },
];

export function Home() {
  const makers = makerCount(FOUND_ON_ONE_DESK);
  useEffect(startMotion, []);

  return (
    <>
      <SiteHeader page="home" />

      <main>
        <section className="hero">
          <div className="wrap">
            <span className="badge">
              <span className="status-dot" data-state="ok" />
              Free preview
            </span>
            <h1>
              One app for every accessory you plug in.
            </h1>
            <p className="lede">
              Keyboards, mice and racing wheels each ship with their own app.
              AnyGear is one free, open-source app that talks to all of them, on
              Windows, macOS and Linux.
            </p>
            <p className="quiet-line">
              {CLAIM}. <a href="/devices">Is yours one of them?</a>
            </p>
            <div className="actions">
              <a className="btn btn-primary" href="/download">
                Download the preview
              </a>
              <a className="btn btn-secondary" href="/app">
                Use it in your browser
              </a>
            </div>
            <p className="quiet-line">{WEB_CAVEAT} Download it for the full AnyGear.</p>
          </div>
        </section>

        <section className="wrap scan-section" aria-labelledby="scan-title">
          <div className="panel panel-marked scan">
            <div className="scan-bar">
              <h2 id="scan-title" className="scan-title">
                <span className="status-dot" data-state="ok" />
                {FOUND_ON_ONE_DESK.length} devices from {makers} makers
              </h2>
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
                  <tr
                    key={formatId(d.vendorId, d.productId)}
                    style={{ "--row": i } as CSSProperties}
                  >
                    <td className="name">{d.name}</td>
                    <td className="maker">{d.maker}</td>
                    <td className="mono id col-id">
                      {formatId(d.vendorId, d.productId)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <span className="scan-clip" aria-hidden="true">
              <span className="scan-line" />
            </span>
          </div>
          <p className="caption">
            Real output from the developer’s desk. AnyGear finds all of them, and sets up the
            Superlight, the G29 and the RS7 Air. <a href="/devices">See every supported device</a>.
          </p>
        </section>

        <section className="wrap lut reveal" aria-labelledby="lut-title">
          <div className="lut-text">
            <span className="badge badge-quiet">New in the preview</span>
            <h2 id="lut-title">Force feedback made for your wheel</h2>
            <p>
              Every wheel answers weak forces differently, so small details in a game get lost.
              AnyGear measures your wheel and writes a LUT, the correction curve that Assetto
              Corsa and BeamNG.drive read, so the force you feel matches the force the game asks
              for.
            </p>
            <ol className="lut-steps">
              <li>
                <span className="mono step">01</span>Open the wheel’s Force feedback tab and take
                your hands off.
              </li>
              <li>
                <span className="mono step">02</span>The wheel turns itself for about 45 seconds
                (2 minutes in Precise) while AnyGear measures every push.
              </li>
              <li>
                <span className="mono step">03</span>The desktop app puts the LUT in your games,
                with a backup and an undo. In the browser you download it.
              </li>
            </ol>
            <p className="lut-note">
              Works with the Logitech G29 for now, the wheel it was tested on. Other wheels need
              testers.
            </p>
            <div className="actions">
              <a className="btn btn-primary" href="/download">
                Download the preview
              </a>
              <a className="btn btn-secondary" href="/app">
                Try it in your browser
              </a>
            </div>
            <p className="lut-note">{WEB_CAVEAT}</p>
          </div>
          <figure className="panel lut-figure">
            <svg viewBox="0 0 200 200" role="img" aria-labelledby="lut-fig-title">
              <title id="lut-fig-title">
                A correction curve rising quickly at weak forces, above the straight line
              </title>
              <path className="lut-grid" d="M20 20H180M20 60H180M20 100H180M20 140H180M20 60V180M60 20V180M100 20V180M140 20V180" />
              <path className="lut-axis" d="M20 20V180H180" />
              <path className="lut-straight" d="M20 180L180 20" />
              <path className="lut-curve" d="M20 180L24 150C40 118 70 92 100 72C130 54 158 36 180 20" />
            </svg>
            <figcaption>
              <span>
                <span className="lut-key lut-key-curve" /> Sent to the wheel
              </span>
              <span>
                <span className="lut-key lut-key-straight" /> Asked by the game
              </span>
              <span className="lut-figure-note">Illustration, not a measurement</span>
            </figcaption>
          </figure>
        </section>

        <section className="wrap principles reveal" aria-label="How AnyGear works">
          {PRINCIPLES.map((p) => (
            <div key={p.title} className="principle">
              <h3>{p.title}</h3>
              <p>{p.text}</p>
            </div>
          ))}
        </section>

        <section className="wrap road reveal" aria-labelledby="road-title">
          <h2 id="road-title">Where it’s up to</h2>
          <ol className="milestones">
            {MILESTONES.map((m, i) => (
              <li key={m.text} data-done={m.done || undefined}>
                <span className="mono step">{String(i).padStart(2, "0")}</span>
                <span className="milestone-text">{m.text}</span>
                <span className="milestone-state">
                  {m.done ? (
                    <>
                      <span className="status-dot" data-state="ok" /> Done
                    </>
                  ) : (
                    "Planned"
                  )}
                </span>
              </li>
            ))}
          </ol>
          <p className="road-note">
            The preview is <a href="/download">ready to download</a>, or{" "}
            <a href="/app">use it in your browser</a>. {WEB_CAVEAT}{" "}
            <a href={REPO}>Follow the project on GitHub</a> to see the rest come together.
          </p>
        </section>
      </main>

      <SiteFooter />
    </>
  );
}
