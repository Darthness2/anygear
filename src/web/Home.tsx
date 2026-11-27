import type { CSSProperties } from "react";
import { FOUND_ON_ONE_DESK, formatId, makerCount } from "./devices.ts";

const REPO = "https://github.com/Darthness2/anygear";
const DESIGN = `${REPO}/blob/main/docs/superpowers/specs/2026-11-27-anygear-design.md`;

const PRINCIPLES = [
  {
    title: "Protocols, not brands",
    text: "Whole families of devices share a protocol. AnyGear learns the protocol once, so supporting a new model is usually a small data file.",
  },
  {
    title: "Add your own device",
    text: "If yours isn’t supported, the app runs a safe, read-only check and sends what it finds, so the next person with it gets it working.",
  },
  {
    title: "Safe by default",
    text: "It never writes to a device it doesn’t recognise, never touches firmware, and never sends anything you type.",
  },
];

const MILESTONES = [
  { done: true, text: "Find every device that’s plugged in" },
  { done: false, text: "Logitech mice: battery, DPI and polling rate" },
  { done: false, text: "The desktop app" },
  { done: false, text: "Logitech wheels: rotation, centring and rev lights" },
  { done: false, text: "Add an unsupported device from inside the app" },
  { done: false, text: "First release for Windows, macOS and Linux" },
];

export function Home() {
  const makers = makerCount(FOUND_ON_ONE_DESK);

  return (
    <>
      <header className="site-header">
        <div className="wrap site-header-inner">
          <a className="wordmark" href="/">
            AnyGear
          </a>
          <a className="btn btn-secondary" href={REPO}>
            GitHub
          </a>
        </div>
      </header>

      <main>
        <section className="hero">
          <div className="wrap">
            <span className="badge">
              <span className="status-dot" data-state="ok" />
              In development
            </span>
            <h1>
              One app for every accessory you plug in.
            </h1>
            <p className="lede">
              Keyboards, mice and racing wheels each ship with their own app.
              AnyGear is one free, open-source app that talks to all of them, on
              Windows, macOS and Linux.
            </p>
            <div className="actions">
              <a className="btn btn-primary" href={REPO}>
                Follow on GitHub
              </a>
              <a className="btn btn-secondary" href={DESIGN}>
                Read the design
              </a>
            </div>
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
            Real output from the developer’s desk. Finding devices works today;
            changing their settings is next.
          </p>
        </section>

        <section className="wrap principles" aria-label="How AnyGear works">
          {PRINCIPLES.map((p) => (
            <div key={p.title} className="principle">
              <h3>{p.title}</h3>
              <p>{p.text}</p>
            </div>
          ))}
        </section>

        <section className="wrap road" aria-labelledby="road-title">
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
            There’s nothing to download yet. <a href={REPO}>Follow the project on GitHub</a>{" "}
            to see it come together.
          </p>
        </section>
      </main>

      <footer className="site-footer">
        <div className="wrap site-footer-inner">
          <span>AnyGear is free software under the GPL 3.0 licence.</span>
          <a href={REPO}>Source on GitHub</a>
        </div>
      </footer>
    </>
  );
}
