import { useCallback, useEffect, useRef, useState } from "react";
import { deviceControls, errorText, listDevices, serviceStatus } from "./backend.ts";
import { DevicePage, kindLabel } from "./DevicePage.tsx";
import { deviceKind, kindRank } from "./deviceKind.ts";
import { Updater } from "./Updater.tsx";
import { deviceKey, deviceName, type Device, type DeviceControls } from "./types.ts";

/** The service has no change notifications yet, so the list is refreshed on a timer. */
const REFRESH_MS = 2000;

type Load =
  | { state: "loading" }
  | { state: "ready"; devices: Device[] }
  | { state: "error"; message: string };

/** What AnyGear knows about each device's settings: missing = not asked yet, null = none. */
type Known = Record<string, DeviceControls | null>;

function shownName(d: Device, known: Known): string {
  return known[deviceKey(d)]?.name ?? deviceName(d);
}

function byKindThenName(known: Known) {
  return (a: Device, b: Device) =>
    kindRank(deviceKind(a)) - kindRank(deviceKind(b)) ||
    shownName(a, known).localeCompare(shownName(b, known));
}

export function App() {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [version, setVersion] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [known, setKnown] = useState<Known>({});
  const asking = useRef(new Set<string>());

  const refresh = useCallback(async () => {
    try {
      const devices = await listDevices();
      setLoad({ state: "ready", devices });
      if (version === null) setVersion((await serviceStatus()).version);
    } catch (error) {
      setLoad({ state: "error", message: errorText(error) });
      setVersion(null);
    }
  }, [version]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const devices = load.state === "ready" ? load.devices : [];

  // Ask once about each newly seen device, so the sidebar can show real names (a receiver
  // shows the mouse paired to it) and put configurable devices first.
  useEffect(() => {
    for (const d of devices) {
      const key = deviceKey(d);
      if (key in known || asking.current.has(key)) continue;
      asking.current.add(key);
      deviceControls(d)
        .then((c) => setKnown((k) => ({ ...k, [key]: c })))
        .catch(() => setKnown((k) => ({ ...k, [key]: null })))
        .finally(() => asking.current.delete(key));
    }
  }, [devices, known]);

  const learn = useCallback((key: string, c: DeviceControls | null) => {
    setKnown((k) => ({ ...k, [key]: c }));
  }, []);

  const sort = byKindThenName(known);
  const configurable = devices.filter((d) => known[deviceKey(d)]).sort(sort);
  const others = devices.filter((d) => !known[deviceKey(d)]).sort(sort);
  const ordered = [...configurable, ...others];
  // If the selected device was unplugged, fall back to the first one.
  const current = ordered.find((d) => deviceKey(d) === selected) ?? ordered[0] ?? null;
  const currentKey = current ? deviceKey(current) : null;
  const onControls = useCallback(
    (c: DeviceControls | null) => {
      if (currentKey) learn(currentKey, c);
    },
    [currentKey, learn],
  );

  const item = (d: Device) => {
    const key = deviceKey(d);
    const active = key === currentKey;
    const controls = known[key];
    const sleeping = controls?.asleep || controls?.state.status === "not_responding";
    return (
      <button
        key={key}
        type="button"
        className="device-item"
        aria-current={active ? "true" : undefined}
        onClick={() => setSelected(key)}
      >
        <span className="status-dot" data-state={sleeping ? undefined : "ok"} title={sleeping ? "Sleeping" : undefined} />
        <span className="device-item-text">
          <span className="device-item-name">{shownName(d, known)}</span>
          <span className="device-item-kind">{kindLabel(d, controls)}</span>
        </span>
      </button>
    );
  };

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">AnyGear</div>

        <nav className="device-list" aria-label="Connected devices">
          {configurable.length > 0 && (
            <>
              <div className="sidebar-heading">
                <span>Configurable</span>
                <span className="mono count">{configurable.length}</span>
              </div>
              {configurable.map(item)}
            </>
          )}
          {others.length > 0 && (
            <>
              <div className="sidebar-heading">
                <span>{configurable.length > 0 ? "Other devices" : "Devices"}</span>
                <span className="mono count">{others.length}</span>
              </div>
              {others.map(item)}
            </>
          )}
        </nav>

        <div className="sidebar-foot">
          <div className="service-line">
            {load.state === "error" ? (
              <>
                <span className="status-dot" data-state="fail" /> Service not running
              </>
            ) : version ? (
              <>
                <span className="status-dot" data-state="ok" /> Service running
              </>
            ) : (
              <>
                <span className="status-dot" /> Connecting…
              </>
            )}
          </div>
          <Updater version={version} />
        </div>
      </aside>

      <main className="content">
        {load.state === "loading" && <p className="quiet">Looking for devices…</p>}

        {load.state === "error" && (
          <div className="notice panel">
            <h2>AnyGear can’t reach its service</h2>
            <p>{load.message}</p>
            <button type="button" className="btn btn-primary" onClick={() => void refresh()}>
              Try again
            </button>
          </div>
        )}

        {load.state === "ready" && current === null && (
          <div className="notice panel">
            <h2>No devices found</h2>
            <p>Plug in a keyboard, mouse, wheel or controller and it will appear here.</p>
          </div>
        )}

        {current !== null && (
          <DevicePage key={deviceKey(current)} device={current} onControls={onControls} />
        )}
      </main>
    </div>
  );
}
