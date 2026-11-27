import { useCallback, useEffect, useState } from "react";
import { Settings } from "./Settings.tsx";
import { errorText, listDevices, serviceStatus } from "./backend.ts";
import { deviceKind, kindRank } from "./deviceKind.ts";
import { deviceKey, deviceName, formatId, hex4, type Device } from "./types.ts";

/** The service has no change notifications yet, so the list is refreshed on a timer. */
const REFRESH_MS = 2000;

type Load =
  | { state: "loading" }
  | { state: "ready"; devices: Device[] }
  | { state: "error"; message: string };

function byKindThenName(a: Device, b: Device) {
  return (
    kindRank(deviceKind(a)) - kindRank(deviceKind(b)) ||
    deviceName(a).localeCompare(deviceName(b))
  );
}

export function App() {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [version, setVersion] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const devices = (await listDevices()).sort(byKindThenName);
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
  // If the selected device was unplugged, fall back to the first one.
  const current = devices.find((d) => deviceKey(d) === selected) ?? devices[0] ?? null;

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">AnyGear</div>

        <div className="sidebar-heading">
          <span>Devices</span>
          {load.state === "ready" && <span className="mono count">{devices.length}</span>}
        </div>

        <nav className="device-list" aria-label="Connected devices">
          {devices.map((d) => {
            const key = deviceKey(d);
            const active = current !== null && deviceKey(current) === key;
            return (
              <button
                key={key}
                type="button"
                className="device-item"
                aria-current={active ? "true" : undefined}
                onClick={() => setSelected(key)}
              >
                <span className="status-dot" data-state="ok" />
                <span className="device-item-text">
                  <span className="device-item-name">{deviceName(d)}</span>
                  <span className="device-item-kind">{deviceKind(d)}</span>
                </span>
              </button>
            );
          })}
        </nav>

        <div className="service-line">
          {load.state === "error" ? (
            <>
              <span className="status-dot" data-state="fail" /> Service not running
            </>
          ) : version ? (
            <>
              <span className="status-dot" data-state="ok" /> Service running
              <span className="mono service-version">{version}</span>
            </>
          ) : (
            <>
              <span className="status-dot" /> Connecting…
            </>
          )}
        </div>
      </aside>

      <main className="content">
        {load.state === "loading" && <p className="quiet">Looking for devices…</p>}

        {load.state === "error" && (
          <div className="notice panel">
            <h1>AnyGear can’t reach its service</h1>
            <p>{load.message}</p>
            <button type="button" className="btn btn-primary" onClick={() => void refresh()}>
              Try again
            </button>
          </div>
        )}

        {load.state === "ready" && current === null && (
          <div className="notice panel">
            <h1>No devices found</h1>
            <p>Plug in a keyboard, mouse, wheel or controller and it will appear here.</p>
          </div>
        )}

        {current !== null && <DeviceDetail key={deviceKey(current)} device={current} />}
      </main>
    </div>
  );
}

function DeviceDetail({ device }: { device: Device }) {
  // A receiver's own name is "USB Receiver"; once its paired device is known, show that instead.
  const [controlsName, setControlsName] = useState<string | null>(null);
  const shownName = controlsName ?? deviceName(device);
  return (
    <div className="detail">
      <header className="panel panel-marked device-header">
        <div className="device-header-top">
          <span className="badge">
            <span className="status-dot" data-state="ok" />
            Connected
          </span>
          <span className="mono device-id">{formatId(device)}</span>
        </div>
        <h1>{shownName}</h1>
        <p className="device-meta">
          {device.manufacturer?.trim() || "Unknown maker"}
          <span className="meta-sep" aria-hidden="true" />
          {controlsName && controlsName !== deviceName(device)
            ? `Through ${deviceName(device)}`
            : deviceKind(device)}
        </p>
      </header>

      <Settings device={device} onName={setControlsName} />

      <section className="panel section" aria-labelledby="interfaces-title">
        <h2 id="interfaces-title">Interfaces</h2>
        <p className="quiet section-note">
          The connections this device reports to your computer. Useful when adding
          support for it.
        </p>
        <table className="interfaces">
          <thead>
            <tr>
              <th scope="col">Interface</th>
              <th scope="col">Usage page</th>
              <th scope="col">Usage</th>
            </tr>
          </thead>
          <tbody>
            {/* Devices can report identical interfaces (the RS7 Air does), so the index is part of the key. */}
            {device.interfaces.map((i, index) => (
              <tr key={`${index}-${i.path}`}>
                <td className="mono">{i.interface_number}</td>
                <td className="mono">{hex4(i.usage_page)}</td>
                <td className="mono">{hex4(i.usage)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}
