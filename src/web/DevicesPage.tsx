import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { Search } from "lucide-react";
import viaKeyboards from "../../definitions/via/keyboards.tsv?raw";
import razerMice from "../../definitions/razer/mice.tsv?raw";
import razerKeyboards from "../../definitions/razer/keyboards.tsv?raw";
import steelseries from "../../definitions/steelseries/mice.tsv?raw";
import evidenceStatus from "../../definitions/evidence-status.tsv?raw";
import { SiteFooter, SiteHeader } from "./Chrome.tsx";
import {
  KIND_NAMES,
  KIND_ONE,
  allDevices,
  hiddenUnlessSearched,
  matches,
  type Filter,
  type Kind,
  type ListedDevice,
} from "./deviceList.ts";
import { deviceReportUrl, deviceRequestUrl } from "./links.ts";
import { startMotion } from "./motion.ts";
import { WEB_CAVEAT } from "./webCaveat.ts";

const ownFiles = import.meta.glob<string>("/definitions/*.toml", { query: "?raw", import: "default", eager: true });

const DEVICES = allDevices({ toml: Object.values(ownFiles), via: viaKeyboards, razer: razerMice, razerKeyboards, steelseries, evidence: evidenceStatus });
const TESTED = DEVICES.filter((d) => d.tested).length;
const NICHE = DEVICES.filter((d) => !d.common).length;
const KINDS: Kind[] = ["mouse", "keyboard", "wheel"];
/** Rows drawn at first and per "Show more"; the rest wait, so typing stays quick. */
const PAGE = 100;

const count = (n: number) => n.toLocaleString("en");

/** Reads the search from the address (?q=) so a link can point at a device. */
function initialQuery(): string {
  return new URLSearchParams(location.search).get("q") ?? "";
}

export function DevicesPage() {
  const [filter, setFilter] = useState<Filter>(() => ({ query: initialQuery(), kind: "all", testedOnly: false }));
  const [shown, setShown] = useState(PAGE);
  const deferred = useDeferredValue(filter);
  useEffect(startMotion, []);

  const found = useMemo(() => DEVICES.filter((d) => matches(d, deferred)), [deferred]);
  const perKind = useMemo(
    () => Object.fromEntries(KINDS.map((k) => [k, DEVICES.filter((d) => matches(d, { ...deferred, kind: k })).length])),
    [deferred],
  );
  const allKinds = KINDS.reduce((n, k) => n + perKind[k], 0);
  // Small makers' and DIY keyboards the filter would show if someone searched or asked.
  const waiting = useMemo(
    () => DEVICES.filter((d) => hiddenUnlessSearched(d, deferred) && matches(d, { ...deferred, everything: true })).length,
    [deferred],
  );

  const change = (f: Partial<Filter>) => {
    setFilter((prev) => ({ ...prev, ...f }));
    setShown(PAGE);
  };

  // Keep the search in the address, so it can be shared or survive a reload.
  useEffect(() => {
    const url = new URL(location.href);
    if (filter.query) url.searchParams.set("q", filter.query);
    else url.searchParams.delete("q");
    history.replaceState(null, "", url);
  }, [filter.query]);

  return (
    <>
      <SiteHeader page="devices" />
      <main>
        <section className="hero hero-compact">
          <div className="wrap">
            <h1>Supported devices</h1>
            <p className="lede">
              {count(DEVICES.length)} mice, keyboards, wheels and headsets, {count(NICHE)} of them keyboards from small makers and
              DIY kits that show up when you search. {TESTED} are verified on real hardware; the other{" "}
              {count(DEVICES.length - TESTED)} need testers. They were added from public facts, and AnyGear checks every
              change against the device’s limits before sending it.
            </p>
          </div>
        </section>

        <section className="wrap device-finder" aria-label="Find your device">
          <div className="finder-bar">
            <label className="finder-search">
              <Search size={16} strokeWidth={1.8} aria-hidden="true" />
              <span className="visually-hidden">Search devices</span>
              <input
                type="search"
                value={filter.query}
                placeholder="Name or USB ID, like G502 or 046d:c08b"
                autoComplete="off"
                spellCheck={false}
                onChange={(e) => change({ query: e.target.value })}
              />
            </label>
            <div className="finder-kinds" role="group" aria-label="Kind of device">
              <button type="button" aria-pressed={filter.kind === "all"} onClick={() => change({ kind: "all" })}>
                All <span className="mono">{count(allKinds)}</span>
              </button>
              {KINDS.map((k) => (
                <button key={k} type="button" aria-pressed={filter.kind === k} onClick={() => change({ kind: k })}>
                  {KIND_NAMES[k]} <span className="mono">{count(perKind[k])}</span>
                </button>
              ))}
            </div>
            <label className="finder-tested">
              <input type="checkbox" checked={filter.testedOnly} onChange={(e) => change({ testedOnly: e.target.checked })} />
              Tested only
            </label>
          </div>

          <p className="finder-count" aria-live="polite">
            {found.length === DEVICES.length
              ? `All ${count(found.length)} devices`
              : waiting > 0
                ? `${count(found.length)} well-known devices`
                : `${count(found.length)} of ${count(DEVICES.length)} devices`}
          </p>

          {found.length === 0 ? (
            <div className="panel finder-empty">
              <h2>No supported device matches “{filter.query.trim() || "this filter"}”</h2>
              <p>
                It may still work if it uses a protocol AnyGear knows. Ask for it on GitHub with its USB ID (Device
                Manager, System Information or <span className="mono">lsusb</span> shows it), and it can usually be added
                with a small data file.
              </p>
              <a className="btn btn-secondary" href={deviceRequestUrl({ name: filter.query.trim() || undefined })}>
                Ask for this device
              </a>
            </div>
          ) : (
            <ul className="device-rows">
              {found.slice(0, shown).map((d, i) => (
                <DeviceRow key={`${d.source}:${d.ids[0] ?? d.name}:${i}`} device={d} />
              ))}
            </ul>
          )}

          {found.length > shown && (
            <div className="finder-more">
              <button type="button" className="btn btn-secondary" onClick={() => setShown((n) => n + PAGE * 5)}>
                Show more
              </button>
              <span className="quiet-line">{count(found.length - shown)} more. Searching is quicker.</span>
            </div>
          )}

          {found.length <= shown && waiting > 0 && (
            <div className="finder-more">
              <button type="button" className="btn btn-secondary" onClick={() => change({ everything: true })}>
                Show all {count(found.length + waiting)}
              </button>
              <span className="quiet-line">
                Plus {count(waiting)} keyboards from small makers and DIY kits running VIA or Vial. Search for yours by
                name or USB ID.
              </span>
            </div>
          )}
        </section>

        <section className="wrap finder-notes reveal" aria-labelledby="notes-title">
          <h2 id="notes-title">Good to know</h2>
          <ul>
            <li>
              <strong>Desktop app and browser.</strong> Every device here works in the desktop app. In Chrome or Edge on a
              computer, most work at <a href="/app">anygear.app/app</a> too; Razer mice may only work in the app, because
              browsers keep some of a mouse’s controls away from web pages. {WEB_CAVEAT}
            </li>
            <li>
              <strong>Wireless.</strong> Logitech mice work by cable or through their USB receiver (Lightspeed, Unifying or
              Bolt), and stay editable while they sleep. Bluetooth connections aren’t supported yet.
            </li>
            <li>
              <strong>Keyboards with VIA or Vial.</strong> These run the open QMK firmware. AnyGear changes the keymap on
              every layer, and lighting where the keyboard offers it. Older firmware (before QMK 0.19) gets plain keys only.
            </li>
            <li>
              <strong>Sound devices.</strong> Any speaker, headset or microphone works in the desktop app on Windows and
              Linux: default device, volume and format. They don’t need to be on this list.
            </li>
            <li>
              <strong>Untested doesn’t mean unsafe.</strong> AnyGear never touches firmware, and saves how a device was before
              its first change (the “Original” profile) and reads every change back wherever the device can report its
              settings. If something looks wrong, please{" "}
              <a href={deviceReportUrl()}>tell us how it went</a>.
            </li>
          </ul>
        </section>
      </main>
      <SiteFooter />
    </>
  );
}

const people = (n: number) => `${n} ${n === 1 ? "person" : "people"}`;

/** What the evidence library says about a tested device, in one or two short lines. */
function Evidence({ device: d }: { device: ListedDevice }) {
  if (!d.tested) return null;
  const ways = [...(d.receiver ? ["receiver"] : []), ...(d.ids.length ? ["cable"] : [])];
  const notTried = ways.filter((w) => !d.triedOver.includes(w));
  const parts = [
    d.verified.length > 0 &&
      (d.verified.length === d.can.length ? "Everything above seen working" : `Seen working: ${d.verified.join(", ")}`),
    d.readBack.length > 0 && `Read back: ${d.readBack.join(", ")}`,
    `Tested by ${people(d.testedBy)}${d.triedOver.length ? ` over ${d.triedOver.join(" and ")}` : ""}`,
    notTried.length > 0 && `${notTried.join(" and ")} not tried`,
  ].filter(Boolean);
  return (
    <>
      <span className="device-row-evidence">{parts.join(" · ")}</span>
      {d.issues.length > 0 && <span className="device-row-issues">Known issue: {d.issues.join(", ")}</span>}
    </>
  );
}

const STATUS_NAMES = { confirmed: "Confirmed", experimental: "Experimental", untested: "Untested" } as const;

function DeviceRow({ device: d }: { device: ListedDevice }) {
  const how = d.receiver ? (d.ids.length ? "Cable or receiver" : "Through its receiver") : null;
  return (
    <li className="device-row">
      <div className="device-row-main">
        <span className="device-row-name">{d.name}</span>
        <span className="device-row-can">{d.can.join(" · ")}</span>
        <Evidence device={d} />
      </div>
      <span className="device-row-kind">{KIND_ONE[d.kind]}</span>
      <span className="device-row-state">
        {d.tested ? (
          <span className="badge">
            <span className="status-dot" data-state="ok" /> {STATUS_NAMES[d.status]}
          </span>
        ) : (
          <span className="badge badge-quiet">Untested</span>
        )}
      </span>
      <span className="mono device-row-id">
        {d.ids.length > 0 ? d.ids.join(" ") : how}
        {d.ids.length > 0 && how && <span className="device-row-how">{how}</span>}
      </span>
    </li>
  );
}
