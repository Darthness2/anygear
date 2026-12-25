import { useCallback, useEffect, useRef, useState } from "react";
import { RivalsNotice } from "./Rivals.tsx";
import { WebNotice } from "./WebNotice.tsx";
import { AudioPage, audioKindLabel } from "./AudioPage.tsx";
import { MacrosPage } from "./MacrosPage.tsx";
import { withHeld } from "./held.ts";
import { audioList, audioSet, deviceControls, errorText, inTauri, listDevices, perAppProfiles, serviceStatus } from "./backend.ts";
import { DevicePage, kindLabel } from "./DevicePage.tsx";
import { Welcome } from "./Welcome.tsx";
import { deviceKind } from "./deviceKind.ts";
import { Download, Eye, EyeOff, Plus } from "lucide-react";
import { artFor } from "./DeviceArt.tsx";
import { deviceFacts } from "./facts.ts";
import { installSegmentedThumbs } from "./motion.ts";
import { GROUPS, RECENT_MS, audioGroup, audioIcon, audioUnits, type AudioUnit, hidGroup, hidIcon, mainEndpoint, matches, visibility, withoutReceiverTwins, type GroupId, type Visibility } from "./groups.ts";
import { Overview } from "./Overview.tsx";
import { onWeb, webBackend } from "./platform.ts";
import { applyTheme, loadPrefs, savePrefs, type Prefs } from "./prefs.ts";
import { reportBug, reportDevice } from "./report.ts";
import { SettingsPage } from "./SettingsPage.tsx";
import { Sidebar, type SidebarGroup, type SidebarItem } from "./Sidebar.tsx";
import { TitleBar } from "./TitleBar.tsx";
import { type ShowControls } from "./ShowButtons.tsx";
import { Updater } from "./Updater.tsx";
import {
  deviceKey,
  deviceName,
  splitAudioName,
  type AudioDevice,
  type CapabilityState,
  type Device,
  type DeviceControls,
} from "./types.ts";

/** The service has no change notifications yet, so lists are refreshed on a timer. */
const REFRESH_MS = 2000;
/** Devices found this soon after the first list are what was already plugged in, not new. */
const SETTLE_MS = 3000;
/** How long a newly plugged-in device stays highlighted. */
const FRESH_MS = 2500;

type Load = { state: "loading" } | { state: "ready"; devices: Device[] } | { state: "error"; message: string };

/** What AnyGear knows about each device's settings: missing = not asked yet, null = none. */
type Known = Record<string, DeviceControls | null>;

const audioKey = (d: AudioDevice) => `audio:${d.id}`;

function capability<K extends CapabilityState["kind"]>(c: DeviceControls | null | undefined, kind: K) {
  if (c?.state.status !== "ready") return undefined;
  return c.state.capabilities.find((x): x is Extract<CapabilityState, { kind: K }> => x.kind === kind);
}

/** The one number worth showing next to a device: battery or rotation. */
function hidMeta(c: DeviceControls | null | undefined): string | undefined {
  const battery = capability(c, "battery");
  if (battery?.percent != null) return `${battery.percent}%`;
  const range = capability(c, "wheel_range");
  if (range?.degrees != null) return `${range.degrees}°`;
  return undefined;
}

async function syncTray(outputs: AudioDevice[]) {
  if (!inTauri) return;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("update_tray_outputs", {
    outputs: outputs.map((o) => ({ id: o.id, label: splitAudioName(o.name).label, is_default: o.is_default })),
  }).catch(() => {});
}

export function App() {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [version, setVersion] = useState<string | null>(null);
  const [selected, setSelected] = useState("overview");
  const [known, setKnown] = useState<Known>({});
  const [audio, setAudio] = useState<AudioDevice[]>([]);
  const [query, setQuery] = useState("");
  const [prefs, setPrefs] = useState<Prefs>(loadPrefs);
  const asking = useRef(new Set<string>());
  /** When each audio device last had sound passing through it. */
  const lastActive = useRef(new Map<string, number>());
  const searchRef = useRef<HTMLInputElement>(null);
  const contentRef = useRef<HTMLElement>(null);
  /** When each device was first seen, and when the first list arrived. */
  const firstSeen = useRef(new Map<string, number>());
  const readyAt = useRef<number | null>(null);

  const updatePrefs = useCallback((p: Prefs) => {
    setPrefs(p);
    savePrefs(p);
  }, []);

  useEffect(() => applyTheme(prefs.theme), [prefs.theme]);
  useEffect(() => installSegmentedThumbs(document.body), []);
  // Each page starts at its top.
  useEffect(() => {
    // Braces matter: newer browsers return a promise from scrollTo, and React rejects that.
    contentRef.current?.scrollTo({ top: 0 });
  }, [selected]);
  useEffect(() => {
    if (!inTauri) return;
    void import("@tauri-apps/api/core").then(({ invoke }) =>
      invoke("set_close_to_tray", { enabled: prefs.closeToTray }).catch(() => {}),
    );
  }, [prefs.closeToTray]);

  // Ctrl+K or Ctrl+F jumps to search, as in most apps.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && (e.key === "k" || e.key === "f")) {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  /** On the website: why this browser can't reach devices, if it can't. */
  const unsupported = onWeb ? webBackend().unsupported() : null;

  const refresh = useCallback(async () => {
    if (unsupported) return;
    try {
      const devices = withHeld(await listDevices());
      setLoad({ state: "ready", devices });
      // Audio is optional: a system without audio support still shows its other devices.
      audioList().then(setAudio).catch(() => setAudio([]));
      if (version === null) setVersion((await serviceStatus()).version);
    } catch (error) {
      setLoad({ state: "error", message: errorText(error) });
      setVersion(null);
    }
  }, [version, unsupported]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    // In the browser, plugging a device in or out is announced: no need to wait for the timer.
    const stop = onWeb ? webBackend().onChange(() => void refresh()) : undefined;
    return () => {
      window.clearInterval(timer);
      stop?.();
    };
  }, [refresh]);

  /** On the website: the browser asks which device AnyGear may use, then it is listed. */
  const [addError, setAddError] = useState<string | null>(null);
  const addDevice = useCallback(async () => {
    setAddError(null);
    try {
      if (await webBackend().addDevice()) await refresh();
    } catch (error) {
      // Said on screen: a button that does nothing looks broken.
      console.error(error);
      setAddError(errorText(error));
    }
  }, [refresh]);

  // Keep the tray's Sound output menu in step with the outputs and the default.
  const outputs = audio.filter((a) => a.direction === "output");
  const traySignature = outputs.map((a) => `${a.id}:${a.is_default}:${a.name}`).join("|");
  useEffect(() => {
    void syncTray(audio.filter((a) => a.direction === "output"));
    // Only when the outputs or the default change, not on every volume refresh.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [traySignature]);

  const allDevices = load.state === "ready" ? load.devices : [];

  // Ask once about each newly seen device, so the sidebar can show real names and live values.
  useEffect(() => {
    for (const d of allDevices) {
      const key = deviceKey(d);
      if (key in known || asking.current.has(key)) continue;
      asking.current.add(key);
      deviceControls(d)
        .then((c) => setKnown((k) => ({ ...k, [key]: c })))
        .catch(() => setKnown((k) => ({ ...k, [key]: null })))
        .finally(() => asking.current.delete(key));
    }
  }, [allDevices, known]);

  // A wireless mouse charging by cable is listed once, not once by cable and once by receiver.
  const { devices, twins } = withoutReceiverTwins(allDevices, known);
  /** Each listed device's twin, so the open page follows the mouse when the cable comes out. */
  const lastTwins = useRef(new Map<string, string>());
  const twinOfSelected = twins.get(selected);
  const listedKeys = devices.map(deviceKey).join("|");
  useEffect(() => {
    if (twinOfSelected) {
      setSelected(twinOfSelected);
    } else if (load.state === "ready" && !listedKeys.split("|").includes(selected)) {
      // The listed one went away (cable out): open its twin if that is still here.
      for (const [hidden, shown] of lastTwins.current) {
        if (shown === selected && listedKeys.split("|").includes(hidden)) setSelected(hidden);
      }
    }
    lastTwins.current = twins;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [twinOfSelected, listedKeys, selected]);

  const now = Date.now();
  for (const a of audio) if (a.active) lastActive.current.set(audioKey(a), now);
  const units = audioUnits(audio);
  if (load.state === "ready" && readyAt.current === null) readyAt.current = now;
  for (const k of [...allDevices.map(deviceKey), ...units.map((u) => u.key)]) {
    if (!firstSeen.current.has(k)) firstSeen.current.set(k, now);
  }
  const fresh = (key: string) => {
    const seen = firstSeen.current.get(key) ?? 0;
    return readyAt.current !== null && seen - readyAt.current > SETTLE_MS && now - seen < FRESH_MS;
  };
  /** Any endpoint is the default, or is (or recently was) playing or recording. */
  const unitInUse = (u: AudioUnit) =>
    u.endpoints.some((e) => e.is_default || e.active || now - (lastActive.current.get(audioKey(e)) ?? 0) < RECENT_MS);
  const searching = query.trim() !== "";
  let hiddenCount = 0;

  /** Decides whether an item is listed, and marks unused or hidden ones when they are. */
  const place = (item: SidebarItem, inUse: boolean): SidebarItem | null => {
    const state = visibility(item.key, inUse, prefs);
    if (state === "shown") return item;
    // Searching finds everything; the open device never vanishes from under you.
    if (!prefs.showHidden && !searching && item.key !== selected) {
      hiddenCount++;
      return null;
    }
    return { ...item, quiet: true, tags: [...(item.tags ?? []), state === "hidden" ? "Hidden" : "Not in use"] };
  };

  // Recomputed every render (the lists are small), so the hidden count is always current.
  const groups: SidebarGroup[] = (() => {
    // A USB DAC also shows up as a media-key device; its audio entry covers it.
    const coveredByAudio = (d: Device) =>
      deviceKind(d) === "Media controls" &&
      !!d.product &&
      audio.some((a) => a.name.toLowerCase().includes(d.product!.trim().toLowerCase()));
    const items: Record<GroupId, SidebarItem[]> = { input: [], racing: [], output: [], mic: [], other: [] };
    for (const d of devices) {
      if (coveredByAudio(d)) continue;
      const c = known[deviceKey(d)];
      const name = c?.name ?? deviceName(d);
      const sleeping = !!c && (c.asleep || c.state.status === "not_responding");
      const kind = kindLabel(d, c);
      const item: SidebarItem = {
        key: deviceKey(d),
        name,
        sub: c === null ? `${kind}, not supported yet` : sleeping ? `${kind}, sleeping` : kind,
        icon: hidIcon(d, c),
        meta: hidMeta(c),
        quiet: c === null,
        sleeping,
        fresh: fresh(deviceKey(d)),
        art: artFor(c, hidIcon(d, c)),
      };
      const placed = place(item, !!c);
      if (placed && matches(query, name, item.sub, d.manufacturer)) items[hidGroup(d, c)].push(placed);
    }
    for (const u of units) {
      const a = mainEndpoint(u.endpoints);
      const both = u.endpoints.length > 1;
      const { label, hardware } = splitAudioName(a.name);
      const item: SidebarItem = {
        key: u.key,
        name: label,
        sub: both ? `${hardware ?? audioKindLabel(a)}, with microphone` : hardware ?? audioKindLabel(a),
        icon: both ? "headphones" : audioIcon(a),
        meta: a.muted ? "Muted" : `${a.volume}%`,
        tags: u.endpoints.some((e) => e.is_default) ? ["Default"] : undefined,
        live: u.endpoints.some((e) => e.active && !e.muted),
        fresh: fresh(u.key),
      };
      const placed = place(item, unitInUse(u));
      if (placed && matches(query, label, hardware, audioKindLabel(a), both ? "microphone" : null)) items[audioGroup(a)].push(placed);
    }
    for (const list of Object.values(items)) {
      // Configurable first, then the default audio device, then by name.
      list.sort(
        (x, y) =>
          Number(!!x.quiet) - Number(!!y.quiet) || Number(!!y.tags) - Number(!!x.tags) || x.name.localeCompare(y.name),
      );
    }
    return GROUPS.map((g) => ({ ...g, items: items[g.id] }));
  })();

  const currentAudio = selected.startsWith("audio:") ? units.find((u) => u.key === selected) ?? null : null;
  const currentDevice = devices.find((d) => deviceKey(d) === selected) ?? null;
  // A device that was unplugged while open falls back to the overview.
  const page = selected === "settings" ? "settings" : selected === "macros" && perAppProfiles ? "macros" : currentAudio ? "audio" : currentDevice ? "device" : "overview";
  const currentKey = currentDevice ? deviceKey(currentDevice) : null;
  const onControls = useCallback(
    (c: DeviceControls | null) => {
      if (currentKey) setKnown((k) => ({ ...k, [currentKey]: c }));
    },
    [currentKey],
  );

  const stateOf = (key: string): Visibility => {
    if (prefs.hidden.includes(key)) return "hidden";
    if (prefs.pinned.includes(key)) return "shown";
    const u = units.find((x) => x.key === key);
    const inUse = u ? unitInUse(u) : !!known[key];
    return inUse ? "shown" : "unused";
  };
  const without = (list: string[], key: string) => list.filter((k) => k !== key);
  const showControls = (key: string): ShowControls => ({
    state: stateOf(key),
    pinned: prefs.pinned.includes(key),
    onPin: () =>
      updatePrefs({
        ...prefs,
        hidden: without(prefs.hidden, key),
        pinned: prefs.pinned.includes(key) ? without(prefs.pinned, key) : [...prefs.pinned, key],
      }),
    onHide: () =>
      updatePrefs({
        ...prefs,
        pinned: without(prefs.pinned, key),
        hidden: prefs.hidden.includes(key) ? without(prefs.hidden, key) : [...prefs.hidden, key],
      }),
  });

  const open = (key: string) => {
    setSelected(key);
    setQuery("");
  };

  const toggleGroup = (id: GroupId) =>
    updatePrefs({
      ...prefs,
      collapsed: prefs.collapsed.includes(id) ? prefs.collapsed.filter((g) => g !== id) : [...prefs.collapsed, id],
    });

  const muteFromTile = (key: string) => {
    const u = units.find((x) => x.key === key);
    const a = u && mainEndpoint(u.endpoints);
    if (a) void audioSet(a.id, { kind: "muted", value: !a.muted }).then(setAudio).catch(() => {});
  };

  const footer = onWeb ? (
    <>
      <div className="service-line">
        <span className="status-dot" data-state={load.state === "error" ? "fail" : version ? "ok" : undefined} />
        {load.state === "error" ? "Can’t run here" : version ? "Running in this browser" : "Starting…"}
      </div>
      {load.state !== "error" && (
        <button type="button" className="btn btn-secondary sidebar-add" onClick={() => void addDevice()}>
          <Plus size={16} strokeWidth={1.8} aria-hidden="true" /> Add a device
        </button>
      )}
    </>
  ) : (
    <>
      <div className="service-line">
        {load.state === "error" ? (
          <>
            <span className="status-dot" data-state="fail" /> Service not running
          </>
        ) : version ? (
          <>
            <span className="status-dot" data-state="ok" /> Running
          </>
        ) : (
          <>
            <span className="status-dot" /> Connecting…
          </>
        )}
      </div>
      <Updater version={version} />
    </>
  );

  const hiddenToggle =
    hiddenCount > 0 || prefs.showHidden ? (
      <button type="button" className="nav-item" onClick={() => updatePrefs({ ...prefs, showHidden: !prefs.showHidden })}>
        {prefs.showHidden ? <EyeOff size={16} strokeWidth={1.6} aria-hidden="true" /> : <Eye size={16} strokeWidth={1.6} aria-hidden="true" />}
        <span>
          {prefs.showHidden ? "Hide unused devices" : `Show ${hiddenCount} hidden ${hiddenCount === 1 ? "device" : "devices"}`}
        </span>
      </button>
    ) : null;

  // Phones and browsers without WebHID get the way out, not an app that can't do anything.
  if (unsupported) {
    return (
      <div className="web-unsupported">
        <div className="notice panel">
          <h2>This browser can’t reach your devices</h2>
          <p>{unsupported}</p>
          <div className="web-unsupported-actions">
            <a className="btn btn-primary" href="/download">
              <Download size={16} strokeWidth={1.8} aria-hidden="true" /> Download the app
            </a>
            <a className="btn btn-secondary" href="/">
              Back to the website
            </a>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="window">
      <TitleBar query={query} onQuery={setQuery} searchRef={searchRef} />
      <div className="shell">
        <Sidebar
          groups={groups}
          selected={page === "overview" ? "overview" : selected}
          onSelect={open}
          collapsed={prefs.collapsed}
          onToggle={toggleGroup}
          searching={searching}
          footer={footer}
          extra={hiddenToggle}
          macros={perAppProfiles}
          onReport={() => reportBug({ version, device: currentDevice ? reportDevice(currentDevice, known[deviceKey(currentDevice)]) : null })}
        />

        <main className="content" ref={contentRef}>
          {!onWeb && <RivalsNotice />}
          {onWeb && <WebNotice />}
          {addError && (
            <div className="notice panel" role="alert">
              <h2>The device couldn’t be added</h2>
              <p>{addError}</p>
              <div className="notice-actions">
                <button type="button" className="btn btn-primary" onClick={() => void addDevice()}>
                  Try again
                </button>
                <button type="button" className="btn btn-ghost" onClick={() => setAddError(null)}>
                  Close
                </button>
              </div>
            </div>
          )}

          {load.state === "loading" && <p className="quiet">Looking for devices…</p>}

          {load.state === "error" && onWeb && (
            <div className="notice panel">
              <h2>AnyGear couldn’t start in this browser</h2>
              <p>{load.message}</p>
              <button type="button" className="btn btn-primary" onClick={() => void refresh()}>
                Try again
              </button>
            </div>
          )}

          {load.state === "error" && !onWeb && (
            <div className="notice panel">
              <h2>AnyGear can’t reach its service</h2>
              <p>{load.message}</p>
              <button type="button" className="btn btn-primary" onClick={() => void refresh()}>
                Try again
              </button>
            </div>
          )}

          {/* Shown once, on first open, in place of the home screen. */}
          {load.state === "ready" && page === "overview" && !prefs.welcomed && (
            <Welcome
              web={onWeb}
              onDone={() => updatePrefs({ ...prefs, welcomed: true })}
              onAdd={onWeb ? () => void addDevice() : undefined}
            />
          )}

          {load.state === "ready" && page === "overview" && prefs.welcomed && (
            <Overview
              groups={groups}
              onOpen={open}
              onMute={muteFromTile}
              muted={(k) => {
                const u = units.find((x) => x.key === k);
                return u ? mainEndpoint(u.endpoints).muted : null;
              }}
              facts={(k) => deviceFacts(known[k])}
              searching={searching}
              onClearSearch={() => setQuery("")}
              hiddenCount={hiddenCount}
              onShowHidden={() => updatePrefs({ ...prefs, showHidden: true })}
              onAdd={onWeb ? () => void addDevice() : undefined}
            />
          )}
          {page === "macros" && <MacrosPage />}
          {page === "settings" && <SettingsPage prefs={prefs} onPrefs={updatePrefs} version={version} />}
          {page === "audio" && currentAudio && (
            <AudioPage
              key={currentAudio.key}
              endpoints={currentAudio.endpoints}
              devices={audio}
              onDevices={setAudio}
              show={showControls(currentAudio.key)}
            />
          )}
          {page === "device" && currentDevice && (
            <DevicePage
              key={deviceKey(currentDevice)}
              device={currentDevice}
              onControls={onControls}
              show={showControls(deviceKey(currentDevice))}
              version={version}
            />
          )}
        </main>
      </div>
    </div>
  );
}
