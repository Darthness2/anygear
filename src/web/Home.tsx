import { FOUND_ON_ONE_DESK, formatId, makerCount } from "./devices.ts";

const REPO = "https://github.com/Darthness2/anygear";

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
    <div className="page">
      <header className="top">
        <a className="wordmark" href="/">
          AnyGear
        </a>
        <a className="top-link" href={REPO}>
          GitHub
        </a>
      </header>

      <main>
        <section className="intro">
          <h1>One app for every accessory you plug in.</h1>
          <p className="lede">
            Keyboards, mice and racing wheels each come with their own app, and
            every brand wants to run in the background. AnyGear is one free,
            open-source app that talks to all of them, on Windows, macOS and
            Linux.
          </p>
        </section>

        <section className="desk" aria-labelledby="desk-title">
          <h2 id="desk-title" className="desk-title">
            <span className="signal" aria-hidden="true" />
            {FOUND_ON_ONE_DESK.length} devices from {makers} makers, found by
            one program
          </h2>
          <table className="devices">
            <thead>
              <tr>
                <th scope="col">ID</th>
                <th scope="col">Device</th>
                <th scope="col">Made by</th>
              </tr>
            </thead>
            <tbody>
              {FOUND_ON_ONE_DESK.map((d, i) => (
                <tr key={formatId(d.vendorId, d.productId)} style={{ "--row": i } as React.CSSProperties}>
                  <td className="id">{formatId(d.vendorId, d.productId)}</td>
                  <td className="name">{d.name}</td>
                  <td className="maker">{d.maker}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="caption">
            This is what AnyGear sees on its developer’s desk today. Finding
            devices works. Changing their settings is what comes next.
          </p>
        </section>

        <section className="how" aria-labelledby="how-title">
          <h2 id="how-title">How support grows</h2>
          <p>
            No app can know every device in advance. AnyGear understands a
            handful of protocols that whole families of devices share, and the
            community adds devices one at a time. If yours isn’t supported, the
            app will run a safe, read-only check and send what it finds, so the
            next person with that device gets it working.
          </p>
          <p>
            AnyGear never writes to a device it doesn’t recognise, never touches
            firmware, and never sends anything you type.
          </p>
        </section>

        <section className="road" aria-labelledby="road-title">
          <h2 id="road-title">Where it’s up to</h2>
          <ol className="milestones">
            {MILESTONES.map((m) => (
              <li key={m.text} className={m.done ? "done" : undefined}>
                <span className="state">{m.done ? "Done" : "Next"}</span>
                {m.text}
              </li>
            ))}
          </ol>
          <p>
            There’s nothing to download yet.{" "}
            <a href={REPO}>Follow the project on GitHub</a> to see it come
            together.
          </p>
        </section>
      </main>

      <footer className="foot">
        <p>
          AnyGear is free software under the GPL 3.0 licence.{" "}
          <a href={REPO}>Source on GitHub</a>
        </p>
      </footer>
    </div>
  );
}
