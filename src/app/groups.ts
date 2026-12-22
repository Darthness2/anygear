import { deviceKind } from "./deviceKind.ts";
import { deviceKey, splitAudioName, type AudioDevice, type Device, type DeviceControls } from "./types.ts";

/** Sidebar groups, in display order. */
export type GroupId = "input" | "racing" | "output" | "mic" | "other";

export const GROUPS: { id: GroupId; title: string }[] = [
  { id: "input", title: "Mice and keyboards" },
  { id: "racing", title: "Racing and controllers" },
  { id: "output", title: "Sound output" },
  { id: "mic", title: "Microphones" },
  { id: "other", title: "Other devices" },
];

/** The icon a device gets: what it is, as plainly as AnyGear can tell. */
export type IconKind = "mouse" | "keyboard" | "wheel" | "controller" | "headphones" | "speaker" | "monitor" | "digital" | "mic" | "other";

export function hidIcon(d: Device, c: DeviceControls | null | undefined): IconKind {
  if (c?.kind === "mouse" || c?.kind === "keyboard" || c?.kind === "wheel") return c.kind;
  if (c?.kind === "headset") return "headphones";
  switch (deviceKind(d)) {
    case "Mouse":
      return "mouse";
    case "Keyboard":
    case "Keyboard or mouse":
      return "keyboard";
    case "Wheel or joystick":
      return "wheel";
    case "Controller":
      return "controller";
    default:
      return "other";
  }
}

export function hidGroup(d: Device, c: DeviceControls | null | undefined): GroupId {
  const icon = hidIcon(d, c);
  if (icon === "mouse" || icon === "keyboard") return "input";
  if (icon === "wheel" || icon === "controller") return "racing";
  if (icon === "headphones") return "output";
  return "other";
}

export function audioIcon(a: AudioDevice): IconKind {
  if (a.direction === "input") return "mic";
  switch (a.form_factor) {
    case "headphones":
    case "headset":
      return "headphones";
    case "display":
      return "monitor";
    case "spdif":
      return "digital";
    default:
      return "speaker";
  }
}

export function audioGroup(a: AudioDevice): GroupId {
  return a.direction === "output" ? "output" : "mic";
}

/** Case-insensitive match on any of the given texts, for the search box. */
export function matches(query: string, ...texts: (string | null | undefined)[]): boolean {
  const q = query.trim().toLowerCase();
  return !q || texts.some((t) => t?.toLowerCase().includes(q));
}

/**
 * Whether a device appears without asking. "unused" devices (not configurable, not playing,
 * not the default) are tucked away automatically; "hidden" ones were hidden by hand; pinned ones
 * always show.
 */
export type Visibility = "shown" | "unused" | "hidden";

export function visibility(key: string, inUse: boolean, prefs: { pinned: string[]; hidden: string[] }): Visibility {
  if (prefs.hidden.includes(key)) return "hidden";
  if (inUse || prefs.pinned.includes(key)) return "shown";
  return "unused";
}

/** Audio that played or recorded this recently still counts as in use, so it doesn't flicker away between songs. */
export const RECENT_MS = 10 * 60 * 1000;

/** One entry in the app for audio: a single endpoint, or a device that both plays and records. */
export interface AudioUnit {
  key: string;
  /** Outputs first, then inputs. */
  endpoints: AudioDevice[];
}

/**
 * Windows puts everything it counts as part of the computer in one container: built-in sound,
 * monitors, virtual devices and any USB port the mainboard calls fixed. An all-zero ID is no ID.
 */
const COMPUTER_CONTAINER = "00000000-0000-0000-ffff-ffffffffffff";
const NO_CONTAINER = "00000000-0000-0000-0000-000000000000";

/**
 * Which physical device an endpoint belongs to, or null when nothing says. Inside the computer's
 * own container the hardware name tells devices apart; a headset's game and voice (or chat)
 * halves count as one.
 */
function physicalDevice(a: AudioDevice): string | null {
  const container = a.container?.replace(/[{}]/g, "").toLowerCase();
  if (!container || container === NO_CONTAINER) return null;
  if (container !== COMPUTER_CONTAINER) return a.container;
  const hardware = /\((.+)\)$/.exec(a.name.trim())?.[1];
  return hardware ? `${container}:${hardware.replace(/ (game|voice|chat)$/i, "").toLowerCase()}` : null;
}

/**
 * Groups endpoints that belong to the same physical device when it has both an output and an
 * input (a headset, IEMs on a DAC with a mic), so one page controls both. Devices with several
 * outputs and no input (two monitors on one graphics card) stay separate.
 */
export function audioUnits(list: AudioDevice[]): AudioUnit[] {
  const byDevice = new Map<string, AudioDevice[]>();
  for (const a of list) {
    const device = physicalDevice(a);
    if (device) byDevice.set(device, [...(byDevice.get(device) ?? []), a]);
  }
  const merged = new Set<string>();
  const units: AudioUnit[] = [];
  for (const [device, members] of byDevice) {
    if (members.some((m) => m.direction === "output") && members.some((m) => m.direction === "input")) {
      members.forEach((m) => merged.add(m.id));
      const endpoints = [...members].sort((a, b) => Number(a.direction === "input") - Number(b.direction === "input"));
      units.push({ key: `audio:dev:${device}`, endpoints });
    }
  }
  for (const a of list) if (!merged.has(a.id)) units.push({ key: `audio:${a.id}`, endpoints: [a] });
  return units;
}

/** The endpoint that stands for a device: its default output, or its first; a microphone only without outputs. */
export function mainEndpoint(endpoints: AudioDevice[]): AudioDevice {
  const same = endpoints.filter((e) => e.direction === endpoints[0].direction);
  return same.find((e) => e.is_default) ?? same[0];
}

/** Names for choosing between endpoints of one device, no two the same. */
export function endpointLabels(endpoints: AudioDevice[]): string[] {
  const unique = (names: string[]) => new Set(names).size === names.length;
  const labels = endpoints.map((e) => splitAudioName(e.name).label);
  if (unique(labels)) return labels;
  // The same hardware twice: what differs is the part before the brackets.
  const chosen = endpoints.map((e) => e.name.replace(/\s*\(.*\)$/, "") || e.name);
  if (unique(chosen)) return chosen;
  return chosen.map((name, i) => (chosen.indexOf(name) === chosen.lastIndexOf(name) ? name : `${name} ${chosen.slice(0, i + 1).filter((n) => n === name).length}`));
}

/**
 * A wireless mouse charging by cable shows up twice: once by its cable and once through its
 * receiver, which then says it is asleep. Both are the same mouse, so only one is listed: the
 * cable one, unless the cable one isn't answering and the receiver one is. `twins` maps each
 * device left out to the one listed in its place, so an open page can follow it.
 */
export function withoutReceiverTwins(
  devices: Device[],
  known: Record<string, DeviceControls | null | undefined>,
): { devices: Device[]; twins: Map<string, string> } {
  const awake = (c: DeviceControls) => !c.asleep && c.state.status === "ready";
  const byCable = new Map<string, Device>();
  for (const d of devices) {
    const c = known[deviceKey(d)];
    if (c && !c.through_receiver && !byCable.has(c.definition)) byCable.set(c.definition, d);
  }
  const twins = new Map<string, string>();
  for (const d of devices) {
    const c = known[deviceKey(d)];
    if (!c?.through_receiver) continue;
    const cable = byCable.get(c.definition);
    if (!cable) continue;
    const cableControls = known[deviceKey(cable)]!;
    if (awake(c) && !awake(cableControls)) twins.set(deviceKey(cable), deviceKey(d));
    else twins.set(deviceKey(d), deviceKey(cable));
  }
  return { devices: devices.filter((d) => !twins.has(deviceKey(d))), twins };
}
