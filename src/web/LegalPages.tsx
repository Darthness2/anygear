/** The website's privacy page, terms and licences, and the page for addresses that don't exist. */

import { SiteFooter, SiteHeader } from "./Chrome.tsx";
import { REPO } from "./links.ts";

const UPDATED = "2 January 2027";

function Prose({ page, title, children }: { page: "privacy" | "legal"; title: string; children: React.ReactNode }) {
  return (
    <>
      <SiteHeader page={page} />
      <main>
        <article className="wrap prose">
          <h1>{title}</h1>
          <p className="prose-updated">Last changed {UPDATED}</p>
          {children}
        </article>
      </main>
      <SiteFooter />
    </>
  );
}

export function PrivacyPage() {
  return (
    <Prose page="privacy" title="Privacy">
      <p className="prose-lede">
        AnyGear has no accounts and no tracking in the app. Your device settings stay on your computer, and nothing
        you type is ever sent anywhere. This page lists everything that does go over the internet, and to whom.
      </p>

      <h2>The desktop app</h2>
      <ul>
        <li>
          It talks to your devices on your computer only. Settings, profiles and the last known settings of sleeping
          wireless devices are kept in AnyGear’s folder: <span className="mono">%APPDATA%\AnyGear</span> on Windows,{" "}
          <span className="mono">~/Library/Application Support/AnyGear</span> on macOS and{" "}
          <span className="mono">~/.config/anygear</span> on Linux. The background service also keeps a small log
          there (<span className="mono">anygeard.log</span>, under a megabyte) of its own error messages, so you can add
          it to a bug report if you want; it holds no serial numbers or anything you type, and it never leaves your
          computer on its own.
        </li>
        <li>
          It has no analytics, no telemetry and no automatic crash reports. The only thing it sends to anygear.app is a
          device report, and only when you press Send report (see below).
        </li>
        <li>
          When it opens and every few hours, it asks GitHub whether there’s a newer version, and downloads it from
          GitHub if you choose to install it. GitHub sees your IP address, as it does for any download, under{" "}
          <a href="https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement">
            GitHub’s privacy statement
          </a>
          .
        </li>
        <li>
          On Windows, if you press Set up EQ, it downloads Equalizer APO from SourceForge, where that program is published.
          SourceForge sees your IP address. Nothing about you or your devices is sent.
        </li>
        <li>
          Serial numbers and anything you type never leave the app. When you use “Press a key” to remap a key, the app
          turns that key into a code on your computer, and only the code goes to the keyboard.
        </li>
      </ul>

      <h2>AnyGear in your browser</h2>
      <ul>
        <li>
          At <a href="/app">anygear.app/app</a> the same device code runs inside the page. It can only reach the devices
          you pick in your browser’s own prompt, and your browser remembers that choice until you take it back in the
          site’s settings.
        </li>
        <li>
          Settings and profiles are saved in your browser’s storage for this site. Nothing about your devices is sent
          to AnyGear’s server or anyone else unless you send a device report yourself (see below), and the page loads
          no analytics.
        </li>
      </ul>

      <h2>This website</h2>
      <ul>
        <li>
          The site is hosted by Vercel. Like any web host, Vercel handles your IP address to deliver the pages; see{" "}
          <a href="https://vercel.com/legal/privacy-policy">Vercel’s privacy policy</a>.
        </li>
        <li>
          The pages other than <a href="/app">/app</a> use Vercel Web Analytics to count visits. It sets no cookies and
          stores no IP addresses: it records the page, the site you came from, your browser and system, the kind of device
          and a rough location (country and city), and tells visits apart with a code that’s thrown away after a day. Vercel Speed Insights measures how fast
          pages load in the same way.
        </li>
        <li>The homepage and the download page ask GitHub, from your browser, which files the latest release has.</li>
        <li>Fonts and images come from this site itself. There are no ads and no third-party trackers.</li>
      </ul>

      <h2>Cookies</h2>
      <p>
        Neither the website nor the app sets cookies. The browser version keeps your settings in your browser’s
        storage, which only this site can read; clearing the site’s data removes them.
      </p>

      <h2>Bug reports and device requests</h2>
      <p>
        The Report a bug buttons open a form on GitHub. Sending it needs a GitHub account, and what you send is public.
        The app fills in its version, where it runs (the desktop app or a browser, and your operating system) and, from
        a device’s page, that device’s name and USB ID. You can see and change all of it before sending, and nothing is
        sent until you do. Please don’t include serial numbers or personal details.
      </p>
      <p>
        Testing a device from its Untested or Experimental badge runs a few checks on your computer and shows you the
        report they make: the device’s model and USB IDs, AnyGear’s version, your operating system (and browser, on the
        website), how each check went and any note you add. It never holds a serial number. The report stays on your
        computer until you choose what to do with it. <strong>Send report</strong> sends exactly that report, with no
        account, to AnyGear’s server at anygear.app (a Vercel function), which keeps it as a private file that only the
        maintainer can read. Your IP address is used for a few minutes, in memory, to stop one address sending a flood
        of reports, and is never stored with the report or anywhere else. <strong>Send on GitHub</strong> opens the
        same kind of public form as above with the report filled in. You can also copy or save it yourself.
      </p>

      <h2>What AnyGear never does</h2>
      <ul>
        <li>It never sells, rents or shares personal information, and never uses it for advertising.</li>
        <li>It has no accounts, no sign-in and no email list, so it holds no names, emails or passwords.</li>
        <li>It never reads what you type, your files or your screen, and never sends your device serial numbers.</li>
        <li>It never changes or updates a device’s firmware.</li>
      </ul>

      <h2>Who is responsible</h2>
      <p>
        AnyGear is an independent open-source project, run by its maintainer (<a href="https://github.com/Darthness2">
        Darthness2</a> on GitHub). The only personal information the project itself handles is the visit counts above
        anything you choose to post on GitHub, and the device reports you choose to send. Vercel and GitHub process what they receive under their own privacy
        policies, linked above, and may do so outside your country, including in the United States.
      </p>

      <h2>How long things are kept</h2>
      <ul>
        <li>Settings and profiles on your computer or in your browser: until you delete them.</li>
        <li>
          Visit counts: Vercel keeps them only as totals, for as long as its analytics plan allows; they can’t be
          traced back to you.
        </li>
        <li>Bug and device reports on GitHub: until you or the maintainer edit or delete them.</li>
        <li>
          Device reports sent with Send report: until the maintainer has added them to the public evidence library or
          decided not to, and then deleted. What is added there is the report itself, which holds nothing about you.
        </li>
      </ul>

      <h2>Your rights</h2>
      <p>
        Depending on where you live (for example under the GDPR in the EU and UK, or the CCPA in California), you can ask
        to see, correct or delete personal information about you, object to how it’s used, or complain to your data
        protection authority. Because AnyGear keeps nothing that identifies you, there is usually nothing to hand over,
        but you can still ask through the contacts below. AnyGear doesn’t sell or share personal information, so there is
        nothing to opt out of; the site does no cross-site tracking, with or without Do Not Track or Global Privacy
        Control.
      </p>
      <p>
        Where the GDPR applies, the visit counts rely on a legitimate interest in knowing which pages are useful, kept
        small by collecting no cookies and no IP addresses. Anything sent on GitHub is sent because you chose to.
      </p>

      <h2>Children</h2>
      <p>
        AnyGear is a general tool, not made for children, and it doesn’t knowingly collect personal information from
        anyone, including children under 13. If you think a child has posted personal details in a report, ask for it to
        be removed and it will be.
      </p>

      <h2>Security</h2>
      <p>
        Updates are checked against AnyGear’s own signing key before they install, so a changed file is refused. The
        website is served only over HTTPS. Security problems can be reported privately through the{" "}
        <a href={`${REPO}/security`}>security report form</a>.
      </p>

      <h2>Removing your data</h2>
      <p>
        Uninstall the app and delete the folder above, or clear this site’s data in your browser. The only copy AnyGear
        keeps elsewhere is a device report you chose to send with Send report, held privately until it has been
        reviewed and then deleted. To have one deleted sooner, ask through the contacts below with the report ID the
        app showed when you sent it. To remove something you posted on GitHub, edit or delete it there.
      </p>

      <h2>Changes and questions</h2>
      <p>
        If anything here changes, this page changes with it, and its history is public in{" "}
        <a href={REPO}>AnyGear’s source code</a>. Questions are welcome as a{" "}
        <a href={`${REPO}/issues`}>GitHub issue</a>; for something private, use the{" "}
        <a href={`${REPO}/security`}>private security report form</a>.
      </p>
    </Prose>
  );
}

const SOURCES: { what: string; from: string; url?: string; licence: string }[] = [
  { what: "Keyboards that run VIA, their layouts and lighting menus", from: "the-via/keyboards", url: "https://github.com/the-via/keyboards", licence: "GPL-3.0" },
  { what: "VIA’s built-in lighting effect lists", from: "the-via/reader", url: "https://github.com/the-via/reader", licence: "GPL-3.0" },
  { what: "Keyboards that run Vial", from: "vial-kb/vial-qmk", url: "https://github.com/vial-kb/vial-qmk", licence: "GPL-2.0-or-later" },
  { what: "Razer mice and keyboards and their commands", from: "OpenRazer", url: "https://github.com/openrazer/openrazer", licence: "GPL-2.0-or-later" },
  { what: "Razer BlackShark V2 Pro commands", from: "blackshark-control, blackshark-v2-pro-linux and OpenRazer", url: "https://github.com/Snaakn/blackshark-control", licence: "GPL-2.0-or-later" },
  { what: "SteelSeries mice and their commands", from: "rivalcfg", url: "https://github.com/flozz/rivalcfg", licence: "WTFPL" },
  { what: "SteelSeries, HyperX and Audeze headset commands", from: "HeadsetControl", url: "https://github.com/Sapd/HeadsetControl", licence: "GPL-3.0" },
  { what: "Corsair Ironclaw and Vanguard commands", from: "ckb-next, OpenLinkHub, perihub and OpenMouse’s mouse-protocol", url: "https://github.com/ckb-next/ckb-next", licence: "GPL-2.0, GPL-3.0, MIT, AGPL-3.0" },
  { what: "Logitech mouse IDs and onboard memory layout", from: "libratbag", url: "https://github.com/libratbag/libratbag", licence: "MIT" },
  { what: "Logitech HID++ command layouts and battery levels", from: "Solaar", url: "https://github.com/pwr-Solaar/Solaar", licence: "GPL-2.0-or-later" },
  { what: "Logitech wheel IDs and commands", from: "The Linux kernel’s hid-lg4ff driver", url: "https://github.com/torvalds/linux/blob/master/drivers/hid/hid-lg4ff.c", licence: "GPL-2.0" },
  { what: "ATK keyboard commands", from: "The atk68 and keyboard-protocol projects", licence: "MIT, AGPL" },
];

export function LegalPage() {
  return (
    <Prose page="legal" title="Terms and licences">
      <p className="prose-lede">
        AnyGear is free, open-source software made by volunteers. There’s nothing to sign up for and nothing to pay.
        These are the few things worth knowing before you use it.
      </p>

      <h2>Licence</h2>
      <p>
        AnyGear is free software: you can redistribute it and/or modify it under the terms of the GNU General Public
        License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any
        later version. The full text is in <a href={`${REPO}/blob/main/LICENSE`}>LICENSE</a>, and the source code of
        every release is on <a href={REPO}>GitHub</a>.
      </p>

      <h2>No warranty</h2>
      <p>
        AnyGear is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied
        warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License for more
        details. To the extent the law allows, nobody who works on AnyGear is liable for any damage or loss from using
        it.
      </p>

      <h2>Using it with your devices</h2>
      <ul>
        <li>
          AnyGear changes settings your devices keep, such as DPI, keymaps and lighting. It only changes a device it has
          a definition for, never updates or changes firmware, and checks every change against the device’s limits.
        </li>
        <li>
          Before its first change to a device, it saves how the device was as the “Original” profile, so you can put
          everything back. SteelSeries mice and SteelSeries, HyperX and Audeze headsets can’t say how they were set, so for those there’s nothing to save.
        </li>
        <li>
          Devices marked Untested were added from public information and nobody has tried them with AnyGear yet. You
          use AnyGear at your own risk, and only with devices that are yours or that you may change.
        </li>
      </ul>

      <h2>Trademarks</h2>
      <p>
        Logitech, Logitech G, Lightspeed, Unifying, Bolt, Razer, SteelSeries, HyperX, Audeze, Corsair, iCUE, ATK, Keychron, VIA, Vial, QMK, Windows, macOS and other
        product and company names are trademarks of their owners. AnyGear isn’t made, endorsed or sponsored by any of
        them; their names are used only to say which devices AnyGear works with.
      </p>

      <h2>Where the device facts come from</h2>
      <p>
        AnyGear learns how devices work from open-source projects and their public documentation. It uses facts from
        them, such as IDs and command layouts, and copies none of their code.
      </p>
      <table className="prose-table">
        <thead>
          <tr>
            <th scope="col">What</th>
            <th scope="col">From</th>
            <th scope="col">Licence</th>
          </tr>
        </thead>
        <tbody>
          {SOURCES.map((s) => (
            <tr key={s.from}>
              <td>{s.what}</td>
              <td>{s.url ? <a href={s.url}>{s.from}</a> : s.from}</td>
              <td className="mono">{s.licence}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <h2>Software AnyGear is built with</h2>
      <p>
        AnyGear is built with Rust, Tauri, React and many open-source libraries, uses the Geist typefaces (SIL Open Font
        License 1.1) and Lucide icons (ISC). Every library and its licence is listed in{" "}
        <a href={`${REPO}/blob/main/THIRD_PARTY_NOTICES.md`}>THIRD_PARTY_NOTICES.md</a>.
      </p>

      <h2>Privacy</h2>
      <p>
        What AnyGear and this website send, and to whom, is on the <a href="/privacy">privacy page</a>.
      </p>
    </Prose>
  );
}

export function NotFoundPage() {
  return (
    <>
      <SiteHeader page="missing" />
      <main>
        <section className="hero hero-compact">
          <div className="wrap">
            <span className="badge mono">404</span>
            <h1>Nothing here</h1>
            <p className="lede">This page doesn’t exist, or it moved. These might be what you were after:</p>
            <div className="actions">
              <a className="btn btn-primary" href="/">
                Home
              </a>
              <a className="btn btn-secondary" href="/devices">
                Supported devices
              </a>
              <a className="btn btn-secondary" href="/download">
                Download
              </a>
            </div>
          </div>
        </section>
      </main>
      <SiteFooter />
    </>
  );
}
