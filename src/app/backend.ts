import { invoke } from "@tauri-apps/api/core";
import { onWeb, webBackend } from "./platform.ts";
import type { Macro, MacroList } from "./macros.ts";
import { browserName, osName } from "../web/links.ts";
import type { CheckResult, Plan, Report } from "./deviceTest.ts";
import type { FfbLut, FfbStep, GameLut, GameStatus } from "./ffbRun.ts";
import { MOCK_DEVICES, mockAudioEqualizer,
  mockSetUpEqualizer, mockAudioFormats, mockFfbStep, mockGameFile, mockGameLuts, mockGames, mockGhub, mockGhubImport, mockLut, mockAudioLevels, mockAudioList, mockAudioSet, mockControls, mockInputs, mockMacros, mockProfiles, mockRecentApps, mockReport, mockReportPlan, mockSet } from "./mock.ts";
import type {
  AudioDevice,
  AudioEqualizer,
  AudioFormat,
  AudioValue,
  CapabilityValue,
  Device,
  DeviceControls,
  GhubProfile,
  LiveInputs,
  Profile,
  ProfileList,
  RecentApps,
  ServiceStatus,
  RivalApp,
} from "./types.ts";

/** True inside the Tauri window. In a plain browser during development, mock data is used instead,
 *  except on the website's app page, which runs the real device code in the page. */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const useMock = !inTauri && !onWeb && import.meta.env.DEV;

/** The device in the shape every request takes. */
const ref = (d: Device) => ({ vendor_id: d.vendor_id, product_id: d.product_id });

/** On the website: one request to the device code in the page. */
const web = <T>(method: string, params?: unknown) => webBackend().call<T>(method, params);

export async function listDevices(): Promise<Device[]> {
  if (useMock) {
    // ?mock=empty and ?mock=error let the other states be checked too.
    const mode = new URLSearchParams(location.search).get("mock");
    if (mode === "error") throw "Could not start the AnyGear service: anygeard was not found.";
    if (mode === "empty") return [];
    // New objects each time, as the service and the page's device code give them.
    return structuredClone(MOCK_DEVICES);
  }
  if (onWeb) return web<Device[]>("devices.list");
  return invoke<Device[]>("list_devices");
}

export async function serviceStatus(): Promise<ServiceStatus> {
  if (useMock) return { version: "0.1.0" };
  if (onWeb) return web<ServiceStatus>("service.status");
  return invoke<ServiceStatus>("service_status");
}

export async function deviceControls(d: Device): Promise<DeviceControls | null> {
  if (useMock) return mockControls(d, new URLSearchParams(location.search).get("mock"));
  if (onWeb) return web<DeviceControls | null>("device.controls", ref(d));
  return invoke<DeviceControls | null>("device_controls", { vendorId: d.vendor_id, productId: d.product_id });
}

/** A wheel's live steering, pedals and buttons; null when the device has no live input. */
export async function deviceInputs(d: Device): Promise<LiveInputs | null> {
  if (useMock) return mockInputs(d);
  if (onWeb) return web<LiveInputs | null>("device.inputs", ref(d));
  return invoke<LiveInputs | null>("device_inputs", { vendorId: d.vendor_id, productId: d.product_id });
}

/** Lights a wheel's first `count` rev lights to test them (0 turns them off). Not a setting. */
export async function deviceLights(d: Device, count: number): Promise<void> {
  if (useMock) return;
  if (onWeb) return void (await web("device.lights", { ...ref(d), count }));
  await invoke("device_lights", { vendorId: d.vendor_id, productId: d.product_id, count });
}

/** Has a wheel base take where the wheel is now as its centre, or restart. Not a setting. */
export async function wheelAction(d: Device, action: "center" | "restart"): Promise<void> {
  if (useMock) return;
  if (onWeb) return void (await web("device.wheel_action", { ...ref(d), action }));
  await invoke("device_wheel_action", { vendorId: d.vendor_id, productId: d.product_id, action });
}

/** Shows a picture on a keyboard's screen: one bit per dot, row by row. Not a setting. */
export async function deviceScreen(d: Device, picture: Uint8Array): Promise<void> {
  if (useMock) return;
  if (onWeb) return void (await web("device.screen", { ...ref(d), picture: [...picture] }));
  await invoke("device_screen", { vendorId: d.vendor_id, productId: d.product_id, picture: [...picture] });
}

/** Gets a wheel ready to measure its force feedback: no force, its widest range. */
export async function ffbBegin(d: Device): Promise<void> {
  if (useMock) return;
  if (onWeb) return void (await web("device.ffb_begin", ref(d)));
  await invoke("ffb_call", { method: "begin", vendorId: d.vendor_id, productId: d.product_id });
}

/** Measures one force level (-1 to 1): the wheel is pushed and turns by itself. */
export async function ffbStep(d: Device, level: number): Promise<FfbStep> {
  if (useMock) return mockFfbStep(level);
  if (onWeb) return web<FfbStep>("device.ffb_step", { ...ref(d), level });
  return invoke<FfbStep>("ffb_call", { method: "step", vendorId: d.vendor_id, productId: d.product_id, level });
}

/**
 * Stops any force, gives the wheel its range and centring back and has it reconnect, so games
 * start afresh with it. False when it didn't reconnect (never on the website): then the person has
 * to turn it off and on before playing.
 */
export async function ffbEnd(d: Device): Promise<boolean> {
  if (useMock) {
    await new Promise((r) => setTimeout(r, 1500));
    return !new URLSearchParams(location.search).has("stays");
  }
  const end = onWeb
    ? await web<{ reconnected: boolean }>("device.ffb_end", ref(d))
    : await invoke<{ reconnected: boolean }>("ffb_call", { method: "end", vendorId: d.vendor_id, productId: d.product_id });
  return end.reconnected;
}

/** Turns a run into the correction LUT. Nothing touches the wheel. */
export async function makeLut(d: Device, steps: FfbStep[]): Promise<FfbLut> {
  if (useMock) return mockLut(steps);
  if (onWeb) return web<FfbLut>("ffb.lut", { steps });
  return invoke<FfbLut>("ffb_call", { method: "lut", vendorId: d.vendor_id, productId: d.product_id, steps });
}

/** The racing games found on this computer and whether each uses a LUT. Desktop app only. */
export async function gamesList(): Promise<GameStatus[]> {
  if (useMock) return mockGames("list");
  return invoke<GameStatus[]>("games_list");
}

/** The LUT files already in the games' settings folders. Desktop app only. */
export async function gameLuts(): Promise<GameLut[]> {
  if (useMock) return mockGameLuts();
  return invoke<GameLut[]>("games_luts");
}

/**
 * Puts a LUT in a game's settings (`install`), points Assetto Corsa at a LUT already in its
 * folder (`use`) or puts back what was there (`remove`). Desktop app only.
 */
export async function gamesCall(method: "install" | "use" | "remove", game: GameStatus["game"], file: string, text?: string): Promise<GameStatus> {
  if (useMock) return (await mockGames(method, game, file, text))[0];
  return invoke<GameStatus>("games_call", { method, game, file, text });
}

/** Renames or deletes a LUT file in a game's folder. Desktop app only. */
export async function gamesFile(method: "rename" | "delete", game: GameStatus["game"], file: string, to?: string): Promise<void> {
  if (useMock) return mockGameFile(method, game, file, to);
  await invoke("games_file", { method, game, file, to });
}

/** Shows a game's LUT file in the file manager. Desktop app only. */
export async function gamesReveal(game: GameStatus["game"], file: string): Promise<void> {
  if (useMock) return;
  await invoke("games_reveal", { game, file });
}

/** Saves a LUT to a file the person picks (a download on the website); false when they cancel. */
export async function saveLut(text: string, fileName: string): Promise<boolean> {
  if (inTauri) return invoke<boolean>("lut_save", { text, name: fileName.replace(/\.lut$/, "") });
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return true;
}

export async function deviceSet(d: Device, value: CapabilityValue): Promise<DeviceControls> {
  if (useMock) return mockSet(d, value);
  if (onWeb) return web<DeviceControls>("device.set", { ...ref(d), value });
  return invoke<DeviceControls>("device_set", { vendorId: d.vendor_id, productId: d.product_id, value });
}

/** The safe checks a guided report would run on this device now. */
export async function reportPlan(d: Device): Promise<Plan> {
  if (useMock) return mockReportPlan(d);
  if (onWeb) return web<Plan>("device.report_plan", ref(d));
  return invoke<Plan>("report_call", { method: "plan", vendorId: d.vendor_id, productId: d.product_id });
}

/** Makes one change of a guided report, or puts it back; says whether the device read back as asked. */
export async function reportCheck(d: Device, value: CapabilityValue): Promise<{ matched: boolean; controls: DeviceControls }> {
  if (useMock) {
    const controls = await mockSet(d, value);
    return { matched: true, controls };
  }
  if (onWeb) return web("device.report_check", { ...ref(d), value });
  return invoke("report_call", { method: "check", vendorId: d.vendor_id, productId: d.product_id, value });
}

/** Puts a guided report's results together. Nothing is sent anywhere: this only builds the JSON. */
export async function buildReport(d: Device, checks: CheckResult[], notes: string): Promise<Report> {
  if (useMock) return mockReport(d, checks, notes);
  if (onWeb) {
    // The page has to say where it runs; only the system's name and the browser, never a version of the system.
    const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
    const os = osName(navigator.userAgent, nav.userAgentData?.platform);
    return web<Report>("device.report", {
      ...ref(d),
      checks,
      notes: notes || undefined,
      platform: "web",
      os,
      browser: browserName(navigator.userAgent),
    });
  }
  return invoke<Report>("report_call", { method: "report", vendorId: d.vendor_id, productId: d.product_id, checks, notes: notes || null });
}

/** Saves a report to a file the person picks; false when they cancel. */
export async function saveReport(text: string, name: string): Promise<boolean> {
  if (inTauri) return invoke<boolean>("report_save", { text, name });
  downloadText(profileFileName(name), text);
  return true;
}

type ProfileAction = "list" | "save" | "rename" | "delete";

/** Lists, saves (current settings, as `name`), renames (`name` to `to`) or deletes profiles. */
export async function profiles(d: Device, method: ProfileAction, name?: string, to?: string): Promise<ProfileList> {
  if (useMock) return mockProfiles(d, method, name, to) as ProfileList;
  if (onWeb) return web<ProfileList>(`profiles.${method}`, { ...ref(d), name, to });
  return invoke<ProfileList>("profiles_call", { method, vendorId: d.vendor_id, productId: d.product_id, name, to });
}

/** Per-app profiles work only in the desktop app: a web page can't see which app is in front. */
export const perAppProfiles = inTauri || useMock;

type AppAction = "link_app" | "unlink_app" | "set_fallback";

/**
 * Links `app` to profile `name`, unlinks `app`, or sets the profile for apps without a link
 * (`name`; empty for none).
 */
export async function profileApps(d: Device, method: AppAction, name: string, app = ""): Promise<ProfileList> {
  if (useMock) return mockProfiles(d, method, name, "", app) as ProfileList;
  return invoke<ProfileList>("profiles_call", { method, vendorId: d.vendor_id, productId: d.product_id, name, app });
}

/** Lists, saves (`macro`, replacing `replaces`), deletes (`name`) or stops macros. Desktop app only. */
export async function macros(method: "list" | "save" | "delete" | "stop", params: { macro?: Macro; replaces?: string | null; name?: string } = {}): Promise<MacroList> {
  if (useMock) return mockMacros(method, params);
  return invoke<MacroList>("macros_call", { method, params });
}

/** Other makers' apps running now that fight AnyGear over devices. Desktop app only. */
export async function rivalApps(): Promise<RivalApp[]> {
  if (useMock) return mockRivals.filter((r) => !mockClosed.has(r.name));
  if (onWeb) return [];
  return (await invoke<{ running: RivalApp[] }>("rivals_call", { method: "list" })).running;
}

/** Closes one of them; returns the programs of it still running (empty when it closed). */
export async function closeRival(name: string): Promise<string[]> {
  if (useMock) {
    mockClosed.add(name);
    return [];
  }
  return (await invoke<{ left: string[] }>("rivals_call", { method: "close", name })).left;
}

const mockRivals: RivalApp[] = [
  { name: "Logitech G HUB", programs: ["lghub", "lghub_agent"], startup: "In G HUB, open Settings and turn off “Start at login”, or uninstall it." },
];
const mockClosed = new Set<string>();

/** The app in front and the apps seen lately, to pick one to link. */
export async function recentApps(): Promise<RecentApps> {
  if (useMock) return mockRecentApps();
  return invoke<RecentApps>("apps_recent");
}

/** Applies a saved profile: only what differs is changed. */
export async function applyProfile(d: Device, name: string): Promise<{ controls: DeviceControls; profiles: ProfileList }> {
  if (useMock) return mockProfiles(d, "apply", name) as { controls: DeviceControls; profiles: ProfileList };
  if (onWeb) return web("profiles.apply", { ...ref(d), name });
  return invoke("profiles_call", { method: "apply", vendorId: d.vendor_id, productId: d.product_id, name });
}

/** A saved profile's settings (the app reads the original keymap from it). */
export async function readProfile(d: Device, name: string): Promise<Profile> {
  if (useMock) return mockProfiles(d, "export", name) as Profile;
  if (onWeb) return web<Profile>("profiles.export", { ...ref(d), name });
  return invoke<Profile>("profiles_call", { method: "export", vendorId: d.vendor_id, productId: d.product_id, name });
}

/** Saves a profile to a file the person picks; false when they cancel. */
export async function exportProfile(d: Device, name: string): Promise<boolean> {
  if (useMock) return true;
  if (onWeb) {
    const profile = await web<Profile>("profiles.export", { ...ref(d), name });
    downloadText(profileFileName(name), JSON.stringify(profile, null, 2));
    return true;
  }
  return invoke<boolean>("profile_export", { vendorId: d.vendor_id, productId: d.product_id, name });
}

/** Adds a profile from a file the person picks; null when they cancel. */
export async function importProfile(d: Device): Promise<ProfileList | null> {
  if (useMock) return null;
  if (onWeb) {
    const text = await pickTextFile();
    if (text === null) return null;
    let profile: unknown;
    try {
      profile = JSON.parse(text);
    } catch {
      throw "That file isn’t an AnyGear profile.";
    }
    return web<ProfileList>("profiles.import", { ...ref(d), profile });
  }
  return invoke<ProfileList | null>("profile_import", { vendorId: d.vendor_id, productId: d.product_id });
}

/** Whether G HUB may have profiles for a device that AnyGear can bring over (src-tauri/src/ghub.rs). */
export const canReadGhub = (d: Device, kind: string) => (inTauri || useMock) && d.vendor_id === 0x046d && (kind === "mouse" || kind === "wheel");

/** G HUB's profiles for a device, from where G HUB keeps them or (`pick`) a file the person
 *  chooses; null when there are none there, or they cancel. Desktop app only. */
export async function readGhub(d: Device, pick: boolean): Promise<GhubProfile[] | null> {
  if (useMock) return mockGhub(pick);
  return invoke<GhubProfile[] | null>("ghub_read", { vendorId: d.vendor_id, productId: d.product_id, pick });
}

/** Adds the G HUB profiles with these ids; `link` makes their apps switch to them. */
export async function importGhub(d: Device, ids: string[], link: boolean): Promise<ProfileList> {
  if (useMock) return mockGhubImport(d, ids, link);
  return invoke<ProfileList>("ghub_import", { vendorId: d.vendor_id, productId: d.product_id, ids, link });
}

/** The file name a profile is saved under, as the desktop app names it. */
export function profileFileName(name: string): string {
  const safe = [...name].map((c) => (/[\p{L}\p{N}]/u.test(c) || " -_()".includes(c) ? c : "-")).join("");
  return `${safe.trim()} (AnyGear).json`;
}

/** Saves text as a file through the browser's download. */
function downloadText(fileName: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const a = Object.assign(document.createElement("a"), { href: url, download: fileName });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Lets the person pick a profile file; null when they cancel. */
function pickTextFile(): Promise<string | null> {
  return new Promise((resolve, reject) => {
    const input = Object.assign(document.createElement("input"), { type: "file", accept: ".json,application/json" });
    input.addEventListener("cancel", () => resolve(null));
    input.addEventListener("change", () => {
      const file = input.files?.[0];
      if (!file) return resolve(null);
      if (file.size > 2 * 1024 * 1024) return reject("That file is too large to be an AnyGear profile.");
      file.text().then(resolve, () => reject("That file can’t be read."));
    });
    input.click();
  });
}

/** Tauri rejects with the Rust error string; anything else is turned into one. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Something went wrong talking to the AnyGear service.";
}

/** Stops the background service so an update can replace its program file. */
export async function prepareUpdate(): Promise<void> {
  if (useMock || onWeb) return;
  await invoke("prepare_update");
}

export async function audioList(): Promise<AudioDevice[]> {
  if (useMock) return mockAudioList();
  // A website can't change the computer's sound devices.
  if (onWeb) return [];
  return invoke<AudioDevice[]>("audio_list");
}

export async function audioSet(id: string, value: AudioValue): Promise<AudioDevice[]> {
  if (useMock) return mockAudioSet(id, value);
  if (onWeb) throw "Sound settings need the AnyGear app.";
  return invoke<AudioDevice[]>("audio_set", { id, value });
}

/** After a failed update, lets the app start the service again. */
export async function cancelUpdate(): Promise<void> {
  if (useMock || onWeb) return;
  await invoke("cancel_update");
}

export async function audioFormats(id: string): Promise<AudioFormat[]> {
  if (useMock) return mockAudioFormats(id);
  if (onWeb) return [];
  return invoke<AudioFormat[]>("audio_formats", { id });
}

/** Reads the equaliser the computer runs for an output, or changes it when `setting` is given. */
export async function audioEqualizer(id: string, setting?: { on: boolean; gains: number[] }): Promise<AudioEqualizer> {
  if (useMock) return mockAudioEqualizer(id, setting);
  if (onWeb) throw "Sound settings need the AnyGear app.";
  return invoke<AudioEqualizer>("audio_equalizer", { id, setting: setting ?? null });
}

/**
 * Sets Equalizer APO up for an output on Windows, downloading it first if it isn't there. Windows
 * asks for permission once. True means the PC must restart before it works.
 */
export async function setUpEqualizer(id: string): Promise<boolean> {
  if (useMock) return mockSetUpEqualizer(id);
  return invoke<boolean>("set_up_equalizer", { id });
}

/** How loud the sound through each active endpoint is right now (0 to 1). */
export async function audioLevels(): Promise<{ id: string; peak: number }[]> {
  if (useMock) return mockAudioLevels();
  if (onWeb) return [];
  return invoke<{ id: string; peak: number }[]>("audio_levels");
}
