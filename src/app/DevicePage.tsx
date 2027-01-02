import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Bug } from "lucide-react";
import { applyProfile, canReadGhub, deviceControls, deviceSet, errorText, exportProfile, importGhub, importProfile, perAppProfiles, profileApps, profiles, readProfile } from "./backend.ts";
import { BatteryPill, CenteringCard, DpiCard, OnboardCard, PollingCard, RangeCard, StrengthCard, type Apply } from "./cards.tsx";
import { deviceKind } from "./deviceKind.ts";
import { KeyActionsCard, bindingsFrom } from "./advanced.tsx";
import { DeadZoneCard, KeyPairsCard, KeyTravelCard } from "./keyboard.tsx";
import { KeyboardSettingsPanel } from "./keyboardSettings.tsx";
import { KeymapCard, originalFrom, type Original } from "./keymap.tsx";
import { physicalKeys } from "./keys.ts";
import { useKeyboardBoard, viaLayoutId } from "./viaLayout.ts";
import { LightingPanel } from "./lighting.tsx";
import { ClickFeelCard } from "./clicks.tsx";
import { ButtonsCard, DpiStagesCard } from "./mouse.tsx";
import { ProfileMenu, type ProfileAction } from "./profiles.tsx";
import { DeviceTest } from "./DeviceTest.tsx";
import { evidenceDetail } from "./evidence.ts";
import { openExternal, reportBug, reportDevice } from "./report.ts";
import { deviceRequestUrl } from "../web/links.ts";
import { sectionOf, sectionsFor, type SectionId } from "./sections.ts";
import { FfbLutCard } from "./ffb.tsx";
import { AutoOffCard, EqualizerCard, SidetoneCard } from "./headset.tsx";
import { PedalsCard, RevLightsCard, WheelButtonsCard, WheelLiveCard, useLiveInputs } from "./wheel.tsx";
import { ForceCurveCard, PedalRangesCard, RimLightsCard, WheelBaseCard, WheelTuningCards } from "./moza.tsx";
import { ScreenCard } from "./screen.tsx";
import { hidIcon } from "./groups.ts";
import { DeviceIcon } from "./icons.tsx";
import { ShowButtons, type ShowControls } from "./ShowButtons.tsx";
import { Toast, type ToastMessage } from "./Toast.tsx";
import { deviceName, formatId, hex4, type CapabilityState, type Device, type DeviceControls, type ProfileList } from "./types.ts";

/** Settings change slowly; refresh on this interval (also catches a mouse waking up). */
const REFRESH_MS = 5000;

type Load =
  | { state: "loading" }
  | { state: "ready"; controls: DeviceControls | null }
  | { state: "error"; message: string };

const KIND_NOUN: Record<string, string> = { mouse: "mouse", keyboard: "keyboard", wheel: "wheel", headset: "headset" };

const KIND_NAMES: Record<string, string> = {
  mouse: "Mouse",
  keyboard: "Keyboard",
  wheel: "Racing wheel",
  headset: "Headset",
};

export function kindLabel(device: Device, controls: DeviceControls | null | undefined): string {
  return (controls && KIND_NAMES[controls.kind]) || deviceKind(device);
}

/** One device: header, settings and (tucked away) its technical details. Key it by device. */
export function DevicePage({
  device,
  onControls,
  show: showButtons,
  version,
}: {
  device: Device;
  onControls: (c: DeviceControls | null) => void;
  show: ShowControls;
  /** The app's version, for bug reports. */
  version: string | null;
}) {
  // The app lists devices every 2 seconds and hands over a new object each time. Requests and
  // timers follow the device by its USB ID, so a refresh doesn't restart them (they used to
  // re-read the device and its profiles every 2 seconds instead of every 5).
  const current = device;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  device = useMemo(() => current, [current.vendor_id, current.product_id]);
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const toastId = useRef(0);
  const [profileList, setProfileList] = useState<ProfileList | null>(null);
  const [original, setOriginal] = useState<Original | null>(null);
  /** "Test this device" takes the place of the settings while it runs. */
  const [testing, setTesting] = useState(false);
  useEffect(() => setTesting(false), [device.vendor_id, device.product_id]);

  // Profiles, and how the keymap was before AnyGear changed it (for "changed" marks and Reset).
  const loadProfiles = useCallback(async () => {
    try {
      const list = await profiles(device, "list");
      setProfileList(list);
      if (list.profiles.some((p) => p.original)) {
        const first = await readProfile(device, "Original");
        setOriginal(originalFrom(first.values));
      } else setOriginal(null);
    } catch {
      // Profiles are an extra: the page works without them.
      setProfileList(null);
    }
  }, [device]);

  const refresh = useCallback(async () => {
    try {
      const controls = await deviceControls(device);
      setLoad({ state: "ready", controls });
      onControls(controls);
    } catch (error) {
      // A background refresh that fails (another app talking to the device at the same moment,
      // say) keeps the settings on screen; the next refresh or change will tell.
      setLoad((prev) => (prev.state === "ready" && prev.controls ? prev : { state: "error", message: errorText(error) }));
    }
  }, [device, onControls]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const configurable = load.state === "ready" && load.controls !== null;
  useEffect(() => {
    if (configurable) void loadProfiles();
  }, [configurable, loadProfiles]);

  const show = (t: Omit<ToastMessage, "id">) => setToast({ ...t, id: ++toastId.current });
  const closeToast = useCallback(() => setToast(null), []);

  const apply: Apply = async (value, done, undo) => {
    setBusy(true);
    try {
      const controls = await deviceSet(device, value);
      setLoad({ state: "ready", controls });
      onControls(controls);
      // A sleeping device keeps the change and applies it when it wakes; say so plainly.
      const text = controls.asleep ? `${done}. It applies as soon as the ${KIND_NOUN[controls.kind] ?? "device"} wakes up.` : done;
      show({ tone: "ok", text, undo: undo && (() => void apply(undo, "Change undone")) });
    } catch (error) {
      show({ tone: "fail", text: errorText(error) });
    } finally {
      setBusy(false);
      void loadProfiles();
    }
  };

  /** Something the device does once, with nothing to undo. */
  const act = async (work: () => Promise<void>, done: string) => {
    setBusy(true);
    try {
      await work();
      show({ tone: "ok", text: done });
    } catch (error) {
      show({ tone: "fail", text: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const onProfile = async (a: ProfileAction): Promise<boolean> => {
    setBusy(true);
    try {
      switch (a.kind) {
        case "apply": {
          const done = await applyProfile(device, a.name);
          setLoad({ state: "ready", controls: done.controls });
          onControls(done.controls);
          setProfileList(done.profiles);
          show({ tone: "ok", text: `${a.name} is applied` });
          break;
        }
        case "save":
          setProfileList(await profiles(device, "save", a.name));
          show({ tone: "ok", text: `Saved as ${a.name.trim()}` });
          break;
        case "rename":
          setProfileList(await profiles(device, "rename", a.name, a.to));
          show({ tone: "ok", text: `Renamed to ${a.to.trim()}` });
          break;
        case "delete":
          setProfileList(await profiles(device, "delete", a.name));
          show({ tone: "ok", text: `${a.name} is deleted` });
          break;
        case "export":
          if (await exportProfile(device, a.name)) show({ tone: "ok", text: `${a.name} is saved to a file` });
          break;
        case "import": {
          const list = await importProfile(device);
          if (!list) return false;
          setProfileList(list);
          show({ tone: "ok", text: "Profile imported. Pick it in the list to apply it." });
          break;
        }
        case "ghub":
          setProfileList(await importGhub(device, a.ids, a.link));
          show({ tone: "ok", text: a.ids.length === 1 ? "Profile imported. Pick it in the list to apply it." : `${a.ids.length} profiles imported. Pick one in the list to apply it.` });
          break;
        case "link":
          setProfileList(await profileApps(device, "link_app", a.name, a.app));
          show({ tone: "ok", text: `${a.name} switches on when ${a.app.trim()} is in front` });
          break;
        case "unlink":
          setProfileList(await profileApps(device, "unlink_app", "", a.app));
          show({ tone: "ok", text: `${a.app} no longer switches profiles` });
          break;
        case "fallback":
          setProfileList(await profileApps(device, "set_fallback", a.name));
          show({ tone: "ok", text: a.name ? `Other apps switch to ${a.name}` : "Other apps keep the current profile" });
          break;
      }
      return true;
    } catch (error) {
      show({ tone: "fail", text: errorText(error) });
      return false;
    } finally {
      setBusy(false);
      if (a.kind === "apply") void loadProfiles();
    }
  };

  const controls = load.state === "ready" ? load.controls : null;
  const caps = controls?.state.status === "ready" ? controls.state.capabilities : [];
  const battery = caps.find((c): c is Extract<CapabilityState, { kind: "battery" }> => c.kind === "battery");
  const actuation = caps.find((c): c is Extract<CapabilityState, { kind: "actuation" }> => c.kind === "actuation");
  const rapid = caps.find((c): c is Extract<CapabilityState, { kind: "rapid_trigger" }> => c.kind === "rapid_trigger");
  const tapHold = caps.find((c): c is Extract<CapabilityState, { kind: "tap_hold" }> => c.kind === "tap_hold");
  const dks = caps.find((c): c is Extract<CapabilityState, { kind: "dks" }> => c.kind === "dks");
  const pairs = caps.find((c): c is Extract<CapabilityState, { kind: "key_pairs" }> => c.kind === "key_pairs");
  const bindings = bindingsFrom(tapHold, dks);
  const lighting = caps.find((c): c is Extract<CapabilityState, { kind: "lighting" }> => c.kind === "lighting");
  const keyColors = caps.find((c): c is Extract<CapabilityState, { kind: "key_colors" }> => c.kind === "key_colors");
  const options = caps.find((c): c is Extract<CapabilityState, { kind: "keyboard_options" }> => c.kind === "keyboard_options");
  const polling = caps.find((c): c is Extract<CapabilityState, { kind: "polling_rate" }> => c.kind === "polling_rate");
  const debounce = caps.find((c): c is Extract<CapabilityState, { kind: "debounce" }> => c.kind === "debounce");
  const liveInput = caps.find((c): c is Extract<CapabilityState, { kind: "live_input" }> => c.kind === "live_input");
  const range = caps.find((c): c is Extract<CapabilityState, { kind: "wheel_range" }> => c.kind === "wheel_range");
  const tuning = caps.find((c): c is Extract<CapabilityState, { kind: "wheel_tuning" }> => c.kind === "wheel_tuning");
  const keyMap = caps.find((c): c is Extract<CapabilityState, { kind: "key_map" }> => c.kind === "key_map");
  const dpi = caps.find((c): c is Extract<CapabilityState, { kind: "dpi" }> => c.kind === "dpi");
  const stages = caps.find((c): c is Extract<CapabilityState, { kind: "dpi_stages" }> => c.kind === "dpi_stages");
  const onboard = caps.some((c) => c.kind === "onboard_memory" && c.enabled);
  // Drawn and named as built, so a remapped key keeps its place and its name on the other tabs.
  const { board, keys: boardKeys } = useKeyboardBoard(controls?.definition, keyMap);
  const viaBoard = viaLayoutId(controls?.definition) ? board : undefined;
  const builtKeys = actuation ? physicalKeys(actuation.keys, keyMap?.layout) : viaBoard ? boardKeys.map((k) => ({ ...k, depth: 0 })) : [];

  // Sections are tabs; the last one opened is remembered per device for this session.
  const kinds = caps.map((c) => c.kind);
  const sections = sectionsFor(kinds);
  // Razer, Glorious, SteelSeries and Corsair mice always use their own DPI steps, and have no shift step.
  const ownSteps = /^(razer|glorious|steelseries|corsair)-/.test(controls?.definition ?? "");
  const cableOnly =
    controls?.through_receiver && controls.definition.startsWith("corsair-") ? "Plug the mouse in with its cable to change this." : undefined;
  const storeKey = `anygear.section.${device.vendor_id}:${device.product_id}`;
  const [picked, setPicked] = useState<SectionId | null>(() => {
    try {
      return (sessionStorage.getItem(storeKey) as SectionId | null) ?? null;
    } catch {
      return null;
    }
  });
  const section: SectionId | null = sections.find((s) => s.id === picked)?.id ?? sections[0]?.id ?? null;
  // A wheel's live state, read only while one of its own tabs is open.
  const { live, problem: liveProblem } = useLiveInputs(device, !!liveInput && (section === "steering" || section === "pedals" || section === "wheel_buttons"));
  // The first section fades in with the page; later tab switches swap at once, without replaying it.
  const [switched, setSwitched] = useState(false);
  const chooseSection = (id: SectionId) => {
    if (id !== section) setSwitched(true);
    setPicked(id);
    try {
      sessionStorage.setItem(storeKey, id);
    } catch {
      // Remembering the tab is a nicety.
    }
  };
  // Never reached yet while asleep: there are no settings to show.
  const unreachable = controls?.state.status === "not_responding";
  // Asleep but known: settings stay on screen and editable.
  const sleeping = controls?.asleep ?? false;
  const waiting = controls?.pending.length ?? 0;

  return (
    <div className="device-page">
      <header className="device-head">
        <span className="head-icon" data-sleeping={sleeping || unreachable || undefined}>
          <DeviceIcon kind={hidIcon(device, controls)} size={26} />
        </span>
        <div className="head-text">
          <h1>{controls?.name ?? deviceName(device)}</h1>
          <p className="device-meta">
            <span className="head-status">
              <span className="status-dot" data-state={sleeping || unreachable ? undefined : "ok"} />
              {sleeping || unreachable ? "Sleeping" : "Connected"}
            </span>
            <span className="meta-sep" aria-hidden="true" />
            <span>{kindLabel(device, controls)}</span>
            {controls?.through_receiver && (
              <>
                <span className="meta-sep" aria-hidden="true" />
                <span>Through {deviceName(device)}</span>
              </>
            )}
            {waiting > 0 && (
              <>
                <span className="meta-sep" aria-hidden="true" />
                <span className="waiting">
                  {waiting === 1 ? "1 change" : `${waiting} changes`} waiting for it to wake
                </span>
              </>
            )}
          </p>
        </div>
        <div className="head-side">
          <ShowButtons show={showButtons} />
          {battery && <BatteryPill cap={battery} />}
          {controls && (controls.untested || controls.experimental) && controls.state.status === "ready" && (
            <button
              type="button"
              className="badge badge-button"
              aria-pressed={testing}
              title={
                controls.untested
                  ? "Nobody has tried AnyGear with this model yet. Its settings are read from the device itself and every change is checked before it’s kept. Click to test yours and tell us how it went, so it can become tested."
                  : `${evidenceDetail(controls.evidence)} Click to test yours.`
              }
              onClick={() => setTesting(true)}
            >
              <span className="status-dot" data-state="warn" />
              {controls.untested ? "Untested" : "Experimental"}
            </button>
          )}
          {/* Last, so its menu opens leftward inside the page. */}
          {profileList && controls && controls.state.status === "ready" && !testing && (
            <ProfileMenu list={profileList} busy={busy} perApp={perAppProfiles} rateRestarts={controls.kind === "keyboard" && Boolean(polling)} ghub={canReadGhub(device, controls.kind) ? device : undefined} onAction={onProfile} />
          )}
        </div>
      </header>

      {load.state === "loading" && (
        <div className="cards" aria-busy="true" aria-label="Reading settings">
          <div className="card skeleton" data-wide />
          <div className="card skeleton" />
          <div className="card skeleton" />
        </div>
      )}

      {load.state === "error" && (
        <div className="notice panel" role="alert">
          <h2>AnyGear couldn’t read this device</h2>
          <p>{load.message}</p>
          <div className="notice-actions">
            <button type="button" className="btn btn-secondary" onClick={() => void refresh()}>
              Try again
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => reportBug({ version, device: reportDevice(device, controls), problem: load.message })}
            >
              <Bug size={15} strokeWidth={1.8} aria-hidden="true" /> Report this problem
            </button>
          </div>
        </div>
      )}

      {load.state === "ready" && controls === null && (
        <div className="notice panel" role="status">
          <h2>{deviceName(device)} isn’t supported yet</h2>
          <p>
            AnyGear can see it but can’t change its settings, so it leaves it alone: nothing is sent
            to it.{" "}
            {/receiver/i.test(deviceName(device))
              ? "If a mouse or keyboard is paired to this receiver, that one isn’t supported yet. "
              : ""}
            Ask for it and we’ll add it; support is added one device family at a time.
          </p>
          <div className="notice-actions">
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => openExternal(deviceRequestUrl({ name: deviceName(device), id: formatId(device) }))}
            >
              Ask for this device
            </button>
          </div>
        </div>
      )}

      {unreachable && controls && (
        <div className="notice panel">
          <h2>{controls.name} is sleeping</h2>
          <p>
            {controls.kind === "keyboard" ? "Press a key" : "Move it once"} and its settings will appear here. After
            that, you can change them even while it sleeps.
          </p>
          <button type="button" className="btn btn-secondary" onClick={() => void refresh()}>
            Check again
          </button>
        </div>
      )}

      {testing && controls && (
        <div className="cards">
          <DeviceTest
            device={device}
            controls={controls}
            version={version}
            onControls={(c) => {
              setLoad({ state: "ready", controls: c });
              onControls(c);
              void loadProfiles();
            }}
            onClose={() => setTesting(false)}
          />
        </div>
      )}

      {!testing && controls?.notice && controls.state.status === "ready" && (
        <div className="notice panel" role="status">
          <h2>Some settings can’t be reached</h2>
          <p>{controls.notice}</p>
          <button type="button" className="btn btn-secondary" onClick={() => void refresh()}>
            Try again
          </button>
        </div>
      )}

      {!testing && sections.length > 1 && (
        <nav className="segmented section-tabs" role="tablist" aria-label={`${controls?.name ?? deviceName(device)} settings`}>
          {sections.map((sec) => (
            <button
              key={sec.id}
              type="button"
              role="tab"
              aria-selected={sec.id === section}
              aria-controls="device-section"
              onClick={() => chooseSection(sec.id)}
            >
              {sec.title}
            </button>
          ))}
        </nav>
      )}

      {!testing && caps.length > 0 && (
        <div
          id="device-section"
          key={section}
          className="cards section-body"
          data-switched={switched || undefined}
          role={sections.length > 1 ? "tabpanel" : undefined} aria-busy={busy}>
          {section === "lighting" && lighting && (
            <LightingPanel kind={controls?.kind} lighting={lighting} keyColors={keyColors} keys={builtKeys} board={viaBoard} bindings={bindings} busy={busy} apply={apply} />
          )}
          {section === "keymap" && keyMap && <KeymapCard definition={controls?.definition} keymap={keyMap} bindings={bindings} original={original} busy={busy} apply={apply} />}
          {section === "steering" && liveInput && <WheelLiveCard live={live} problem={liveProblem} range={range ? (range.degrees ?? range.max) : null} />}
          {section === "pedals" && liveInput && <PedalsCard live={live} problem={liveProblem} names={liveInput.pedals} />}
          {section === "wheel_buttons" && liveInput && <WheelButtonsCard live={live} problem={liveProblem} />}
          {section === "ffb" && caps.some((c) => c.kind === "ffb_lut") && <FfbLutCard device={device} name={controls?.name ?? deviceName(device)} />}
          {section === "settings" && (options || debounce || (polling && controls?.kind === "keyboard")) && (
            <KeyboardSettingsPanel options={options} polling={polling} debounce={debounce} busy={busy} apply={apply} />
          )}
          {caps
            .filter((cap) => sectionOf(cap.kind, kinds) === section)
            .map((cap) => {
              switch (cap.kind) {
                case "dpi":
                  // With onboard memory on, the mouse's own DPI steps set it; that card replaces this one.
                  return onboard && stages && !ownSteps ? null : <DpiCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "dpi_stages":
                  return ownSteps ? (
                    <DpiStagesCard key={cap.kind} cap={cap} current={dpi?.value ?? null} onboard shift={false} busy={busy} apply={apply} />
                  ) : (
                    <DpiStagesCard key={cap.kind} cap={cap} current={dpi?.value ?? null} onboard={onboard} busy={busy} apply={apply} />
                  );
                case "mouse_buttons":
                  return <ButtonsCard key={cap.kind} cap={cap} onboard={onboard} busy={busy} apply={apply} />;
                case "click_feel":
                  return <ClickFeelCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "polling_rate":
                  // A keyboard's polling rate sits with its other settings.
                  return controls?.kind === "keyboard" ? null : <PollingCard key={cap.kind} cap={cap} busy={busy} apply={apply} note={cableOnly} />;
                case "onboard_memory":
                  return <OnboardCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "wheel_range":
                  return <RangeCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "wheel_centering":
                  return <CenteringCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "ffb_strength":
                  return <StrengthCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "wheel_tuning":
                  return <WheelTuningCards key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "ffb_curve":
                  return <ForceCurveCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "pedal_ranges":
                  return <PedalRangesCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "rim_lights":
                  return <RimLightsCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "equalizer":
                  return <EqualizerCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "sidetone":
                  return <SidetoneCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "auto_off":
                  return <AutoOffCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "rev_lights":
                  return <RevLightsCard key={cap.kind} device={device} leds={cap.leds} live={live} />;
                case "screen":
                  return <ScreenCard key={cap.kind} device={device} width={cap.width} height={cap.height} />;
                case "actuation":
                  return (
                    <KeyTravelCard
                      key={cap.kind}
                      actuation={{ ...cap, keys: builtKeys }}
                      rapid={rapid}
                      pairs={pairs?.pairs}
                      bindings={bindings}
                      busy={busy}
                      apply={apply}
                    />
                  );
                case "dead_zone":
                  return <DeadZoneCard key={cap.kind} cap={cap} busy={busy} apply={apply} />;
                case "key_pairs":
                  return actuation ? (
                    <KeyPairsCard key={cap.kind} cap={cap} keys={builtKeys} bindings={bindings} busy={busy} apply={apply} />
                  ) : null;
                case "tap_hold":
                case "dks":
                  // One card for both, shown once (at mod-tap's place when there is one).
                  if (!actuation || (cap.kind === "dks" && tapHold)) return null;
                  return (
                    <KeyActionsCard key="key-actions" keys={actuation.keys} tapHold={tapHold} dks={dks} bindings={bindings} busy={busy} apply={apply} />
                  );
                default:
                  // Battery lives in the header; rapid trigger in the key travel card; lighting,
                  // key colours and keyboard options in their panels above.
                  return null;
              }
            })}
          {section === "steering" && tuning && <WheelBaseCard device={device} cap={tuning} busy={busy} apply={apply} onAction={(work, done) => void act(work, done)} />}
        </div>
      )}

      <details className="tech">
        <summary>Technical details</summary>
        <dl className="tech-list">
          <dt>Device ID</dt>
          <dd className="mono">{formatId(device)}</dd>
          <dt>Reported name</dt>
          <dd>{deviceName(device)}</dd>
          <dt>Maker</dt>
          <dd>{device.manufacturer?.trim() || "Unknown"}</dd>
          {controls && (
            <>
              <dt>Definition</dt>
              <dd className="mono">{controls.definition}</dd>
            </>
          )}
        </dl>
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
            {current.interfaces.map((i, index) => (
              <tr key={`${index}-${i.path}`}>
                <td className="mono">{i.interface_number}</td>
                <td className="mono">{hex4(i.usage_page)}</td>
                <td className="mono">{hex4(i.usage)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>

      <Toast toast={toast} onClose={closeToast} />
    </div>
  );
}
