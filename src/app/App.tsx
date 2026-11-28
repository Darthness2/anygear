import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AudioPage, audioKindLabel } from "./AudioPage.tsx";
import { audioList, audioSet, deviceControls, errorText, inTauri, listDevices, serviceStatus } from "./backend.ts";
import { DevicePage, kindLabel } from "./DevicePage.tsx";
import { deviceKind } from "./deviceKind.ts";
import { GROUPS, audioGroup, audioIcon, hidGroup, hidIcon, matches, type GroupId } from "./groups.ts";
import { Overview } from "./Overview.tsx";
import { applyTheme, loadPrefs, savePrefs, type Prefs } from "./prefs.ts";
import { SettingsPage } from "./SettingsPage.tsx";
import { Sidebar, type SidebarGroup, type SidebarItem } from "./Sidebar.tsx";
import { TitleBar } from "./TitleBar.tsx";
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
  const searchRef = useRef<HTMLInputElement>(null);

  const updatePrefs = useCallback((p: Prefs) => {
    setPrefs(p);
    savePrefs(p);
  }, []);

  useEffect(() => applyTheme(prefs.theme), [prefs.theme]);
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

  const refresh = useCallback(async () => {
    try {
      const devices = await listDevices();
      setLoad({ state: "ready", devices });
      // Audio is optional: a system without audio support still shows its other devices.
      audioList().then(setAudio).catch(() => setAudio([]));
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

  // Keep the tray's Sound output menu in step with the outputs and the default.
  const outputs = audio.filter((a) => a.direction === "output");
  const traySignature = outputs.map((a) => `${a.id}:${a.is_default}:${a.name}`).join("|");
  useEffect(() => {
    void syncTray(audio.filter((a) => a.direction === "output"));
    // Only when the outputs or the default change, not on every volume refresh.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [traySignature]);

  const devices = load.state === "ready" ? load.devices : [];

  // Ask once about each newly seen device, so the sidebar can show real names and live values.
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

  const groups: SidebarGroup[] = useMemo(() => {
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
        sub: c === null ? `${kind}, no settings yet` : sleeping ? `${kind}, sleeping` : kind,
        icon: hidIcon(d, c),
        meta: hidMeta(c),
        quiet: c === null,
        sleeping,
      };
      if (matches(query, name, item.sub, d.manufacturer)) items[hidGroup(d, c)].push(item);
    }
    for (const a of audio) {
      const { label, hardware } = splitAudioName(a.name);
      const item: SidebarItem = {
        key: audioKey(a),
        name: label,
        sub: hardware ?? audioKindLabel(a),
        icon: audioIcon(a),
        meta: a.muted ? "Muted" : `${a.volume}%`,
        tags: a.is_default ? ["Default"] : undefined,
      };
      if (matches(query, label, hardware, audioKindLabel(a))) items[audioGroup(a)].push(item);
    }
    for (const list of Object.values(items)) {
      // Configurable first, then the default audio device, then by name.
      list.sort(
        (x, y) =>
          Number(!!x.quiet) - Number(!!y.quiet) || Number(!!y.tags) - Number(!!x.tags) || x.name.localeCompare(y.name),
      );
    }
    return GROUPS.map((g) => ({ ...g, items: items[g.id] }));
  }, [devices, audio, known, query]);

  const currentAudio = selected.startsWith("audio:") ? audio.find((a) => audioKey(a) === selected) ?? null : null;
  const currentDevice = devices.find((d) => deviceKey(d) === selected) ?? null;
  // A device that was unplugged while open falls back to the overview.
  const page = selected === "settings" ? "settings" : currentAudio ? "audio" : currentDevice ? "device" : "overview";
  const currentKey = currentDevice ? deviceKey(currentDevice) : null;
  const onControls = useCallback(
    (c: DeviceControls | null) => {
      if (currentKey) setKnown((k) => ({ ...k, [currentKey]: c }));
    },
    [currentKey],
  );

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
    const a = audio.find((x) => audioKey(x) === key);
    if (a) void audioSet(a.id, { kind: "muted", value: !a.muted }).then(setAudio).catch(() => {});
  };

  const footer = (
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
          searching={query.trim() !== ""}
          footer={footer}
        />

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

          {load.state === "ready" && page === "overview" && (
            <Overview
              groups={groups}
              onOpen={open}
              onMute={muteFromTile}
              muted={(k) => audio.find((a) => audioKey(a) === k)?.muted ?? null}
            />
          )}
          {page === "settings" && <SettingsPage prefs={prefs} onPrefs={updatePrefs} version={version} />}
          {page === "audio" && currentAudio && (
            <AudioPage key={audioKey(currentAudio)} device={currentAudio} devices={audio} onDevices={setAudio} />
          )}
          {page === "device" && currentDevice && (
            <DevicePage key={deviceKey(currentDevice)} device={currentDevice} onControls={onControls} />
          )}
        </main>
      </div>
    </div>
  );
}
