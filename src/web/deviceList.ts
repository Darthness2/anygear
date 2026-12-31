/**
 * Every device AnyGear can set up, for the website's device list (/devices). Built from the same
 * files the app uses (the TOML definitions, VIA's and Vial's keyboards, OpenRazer's and
 * SteelSeries mice and the evidence library's status file), so the list can't drift from what the app accepts. Pure
 * functions, so the tests can feed them the files directly.
 */

export type Kind = "mouse" | "keyboard" | "wheel" | "headset";

export type Status = "untested" | "experimental" | "confirmed";

export interface ListedDevice {
  /** The definition's id, like `logitech-g29` or `via-3434-0100`. */
  id: string;
  name: string;
  kind: Kind;
  /** What the reports in evidence/ add up to (definitions/evidence-status.tsv). */
  status: Status;
  /** Tried on a real one (status experimental or confirmed). */
  tested: boolean;
  /** A device most people would know: shown without searching. Small makers' and DIY keyboards aren't. */
  common: boolean;
  /** Capabilities someone saw working, in plain words. */
  verified: string[];
  /** Capabilities AnyGear changed and read back, but nobody watched the device. */
  readBack: string[];
  /** Capabilities someone saw not working. */
  issues: string[];
  /** How many people's reports count. */
  testedBy: number;
  /** Connections that verified something, like "receiver" or "cable"; others aren't tried. */
  triedOver: string[];
  /** USB IDs as `vvvv:pppp`, for people looking theirs up. */
  ids: string[];
  /** Connected through a Logitech receiver (Lightspeed, Unifying or Bolt). */
  receiver: boolean;
  /** What AnyGear can change or show, in plain words. */
  can: string[];
  /** Where the definition came from, for the small print. */
  source: "anygear" | "via" | "razer" | "steelseries";
}

/** Plain names for the capabilities a definition lists, in the order they're shown. */
const CAN: [string, string][] = [
  ["key_map", "Keymap"],
  ["actuation", "Actuation point"],
  ["rapid_trigger", "Rapid trigger"],
  ["dead_zone", "Dead zones"],
  ["key_pairs", "Snap tap"],
  ["tap_hold", "Mod-tap and toggle"],
  ["dks", "DKS"],
  ["lighting", "Lighting"],
  ["key_colors", "Per-key colour"],
  ["keyboard_options", "Keyboard options"],
  ["screen", "Screen pictures"],
  ["dpi", "DPI"],
  ["dpi_stages", "DPI steps"],
  ["mouse_buttons", "Button remapping"],
  ["click_feel", "Click feel"],
  ["onboard_memory", "Onboard memory"],
  ["wheel_range", "Rotation range"],
  ["wheel_centering", "Centring"],
  ["ffb_strength", "Force feedback strength"],
  ["wheel_tuning", "Wheelbase settings"],
  ["ffb_curve", "Force curve"],
  ["pedal_ranges", "Pedal range"],
  ["rim_lights", "RPM lights"],
  ["live_input", "Input test"],
  ["rev_lights", "Rev lights"],
  ["ffb_lut", "Force feedback LUT"],
  ["equalizer", "Equaliser"],
  ["sidetone", "Sidetone"],
  ["auto_off", "Auto-off"],
  ["polling_rate", "Polling rate"],
  ["battery", "Battery"],
];

export const KIND_NAMES: Record<Kind, string> = { mouse: "Mice", keyboard: "Keyboards", wheel: "Wheels", headset: "Headsets" };
export const KIND_ONE: Record<Kind, string> = { mouse: "Mouse", keyboard: "Keyboard", wheel: "Wheel", headset: "Headset" };

const hex4 = (n: number) => n.toString(16).padStart(4, "0");

/** Plain names for capability names, in display order (also used by the app's status badge). */
export function capabilityNames(caps: Iterable<string>): string[] {
  return plain(new Set(caps));
}

/** The capabilities a set of names stands for, in display order. */
function plain(caps: Set<string>): string[] {
  return CAN.filter(([c]) => caps.has(c)).map(([, name]) => name);
}

/**
 * Makers of keyboards sold ready to use (and a few very common kits) among VIA's and Vial's
 * keyboards. Everything else there is a small maker's or a DIY board: listed, but only shown when
 * searched for or asked for.
 */
const COMMON_KEYBOARDS = /^(?:Keychron|GMMK|Glorious|Drop|Akko|Epomaker|MonsGeek|Redragon|Skyloong|Mode|DOIO|DURGOD|Durgod|MelGeek|IDOBAO|KPrepublic|KBDfans|Zoom|YMDK|NuPhy|Womier|Ajazz|Royal Kludge|Iris|Sofle|Lily58)\b/i;

/** No evidence yet: what the device list starts from. */
const NO_EVIDENCE = { status: "untested" as Status, tested: false, verified: [], readBack: [], issues: [], testedBy: 0, triedOver: [] };

/** One of AnyGear's own definition files (definitions/*.toml). */
export function fromToml(text: string): ListedDevice | null {
  const field = (k: string) => new RegExp(`^${k} = "([^"]*)"`, "m").exec(text)?.[1];
  const name = field("name");
  const kind = field("kind") as Kind | undefined;
  if (!name || !kind || !(kind in KIND_NAMES)) return null;
  const capsLine = /^capabilities = \[([^\]]*)\]/m.exec(text)?.[1] ?? "";
  const caps = new Set([...capsLine.matchAll(/"(\w+)"/g)].map((m) => m[1]));
  const ids: string[] = [];
  let receiver = false;
  for (const block of text.split(/^\[\[match\]\]/m).slice(1)) {
    const num = (k: string) => {
      const m = new RegExp(`^${k} = (0x[0-9a-fA-F]+|\\d+)`, "m").exec(block.split(/^\[(?!\[)/m)[0]);
      return m ? Number(m[1]) : undefined;
    };
    const vendor = num("vendor_id");
    const product = num("product_id");
    if (vendor !== undefined && product !== undefined) ids.push(`${hex4(vendor)}:${hex4(product)}`);
    if (num("wireless_id") !== undefined) receiver = true;
  }
  const id = field("id") ?? name;
  return { ...NO_EVIDENCE, id, name, kind, common: true, ids, receiver, can: plain(caps), source: "anygear" };
}

const rows = (tsv: string) => tsv.split("\n").filter((l) => l.trim() && !l.startsWith("#"));

/** definitions/via/keyboards.tsv: keyboards running QMK with VIA or Vial. */
export function fromVia(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [id, , , name, zones, options] = line.split("\t");
    const can = ["Keymap"];
    if (zones?.trim()) can.push("Lighting");
    if (options?.trim()) can.push("Layout choices");
    return {
      ...NO_EVIDENCE,
      id: `via-${id}`,
      name,
      kind: "keyboard",
      common: COMMON_KEYBOARDS.test(name),
      ids: [id.replace("-", ":")],
      receiver: false,
      can,
      source: "via",
    };
  });
}

/** definitions/razer/mice.tsv: Razer mice, from OpenRazer's facts. */
export function fromRazer(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [pid, name, dpi, poll, , battery, lighting] = line.split("\t");
    const caps = new Set<string>();
    if (dpi?.trim()) caps.add("dpi");
    if (poll?.trim()) caps.add("polling_rate");
    if (battery?.trim()) caps.add("battery");
    if (lighting?.trim()) caps.add("lighting");
    return { ...NO_EVIDENCE, id: `razer-${pid}`, name, kind: "mouse", common: true, ids: [`1532:${pid}`], receiver: false, can: plain(caps), source: "razer" };
  });
}

/** The SteelSeries protocols that ask for the battery (steelseries_mouse.rs). */
const STEELSERIES_BATTERY = /wireless|wired|^rival-650/;

/** definitions/steelseries/mice.tsv: SteelSeries mice, from rivalcfg's facts. */
export function fromSteelSeries(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [pid, name, protocol] = line.split("\t");
    const caps = new Set(["dpi_stages", "polling_rate"]);
    if (STEELSERIES_BATTERY.test(protocol)) caps.add("battery");
    return { ...NO_EVIDENCE, id: `steelseries-${pid}`, name, kind: "mouse", common: true, ids: [`1038:${pid}`], receiver: false, can: plain(caps), source: "steelseries" };
  });
}

export interface Evidence {
  status: Status;
  verified: string[];
  readBack: string[];
  matches: string[];
  reporters: number;
  issues: string[];
}

const list = (field: string | undefined) => (field ?? "").split(",").filter(Boolean);

/** definitions/evidence-status.tsv, written by scripts/evidence.mjs: what each device's reports add up to. */
export function parseEvidence(tsv: string): Map<string, Evidence> {
  const out = new Map<string, Evidence>();
  for (const line of rows(tsv)) {
    const [id, status, verified, readBack, matches, reporters, , issues] = line.split("\t");
    out.set(id, {
      status: status as Status,
      verified: list(verified),
      readBack: list(readBack),
      matches: list(matches),
      reporters: Number(reporters) || 0,
      issues: list(issues),
    });
  }
  return out;
}

/** "receiver" for `wireless:4093`, "cable" for `usb:c094`. */
const connection = (match: string) => (match.startsWith("wireless:") ? "receiver" : "cable");

function withEvidence(d: ListedDevice, e: Evidence | undefined): ListedDevice {
  if (!e) return d;
  const names = (caps: string[]) => plain(new Set(caps));
  return {
    ...d,
    status: e.status,
    tested: e.status !== "untested",
    verified: names(e.verified),
    readBack: names(e.readBack),
    issues: names(e.issues),
    testedBy: e.reporters,
    triedOver: [...new Set(e.matches.map(connection))],
  };
}

const RANK: Record<Status, number> = { confirmed: 2, experimental: 1, untested: 0 };

/** Among untested devices: AnyGear's own definitions, then Razer's and SteelSeries' mice, then known keyboard makers, then the rest. */
const reach = (d: ListedDevice) => (!d.common ? 0 : d.source === "anygear" ? 3 : d.source === "razer" || d.source === "steelseries" ? 2 : 1);

/** Everything: tested devices first, then devices most people know, then by name. */
/** definitions/razer/keyboards.tsv: Razer keyboards and keypads, lighting only. */
export function fromRazerKeyboards(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [pid, name] = line.split("\t");
    return { ...NO_EVIDENCE, id: `razer-${pid}`, name, kind: "keyboard", common: true, ids: [`1532:${pid}`], receiver: false, can: plain(new Set(["lighting"])), source: "razer" };
  });
}

export function allDevices(sources: { toml: string[]; via: string; razer: string; razerKeyboards?: string; steelseries?: string; evidence?: string }): ListedDevice[] {
  const evidence = parseEvidence(sources.evidence ?? "");
  const all = [
    ...sources.toml.map(fromToml).filter((d): d is ListedDevice => d !== null),
    ...fromVia(sources.via),
    ...fromRazer(sources.razer),
    ...fromRazerKeyboards(sources.razerKeyboards ?? ""),
    ...fromSteelSeries(sources.steelseries ?? ""),
  ].map((d) => withEvidence(d, evidence.get(d.id)));
  const collator = new Intl.Collator("en", { sensitivity: "base", numeric: true });
  return all.sort(
    (a, b) => RANK[b.status] - RANK[a.status] || reach(b) - reach(a) || collator.compare(a.name, b.name),
  );
}

export interface Filter {
  query: string;
  kind: Kind | "all";
  testedOnly: boolean;
  /** Show small makers' and DIY keyboards without a search too. */
  everything?: boolean;
}

/** Whether a device is left out until someone searches or asks for everything. */
export const hiddenUnlessSearched = (d: ListedDevice, f: Filter) => !d.common && !f.everything && f.query.trim() === "";

/** Lowercase, with the separators people type in USB IDs made alike ("046D-C095" finds 046d:c095). */
const fold = (s: string) => s.toLowerCase().replace(/[\s_-]+/g, " ").trim();

/** Whether a device fits the filter: every word of the query is in its name, an ID or what it can do. */
export function matches(d: ListedDevice, f: Filter): boolean {
  if (f.kind !== "all" && d.kind !== f.kind) return false;
  if (f.testedOnly && !d.tested) return false;
  if (hiddenUnlessSearched(d, f)) return false;
  const words = fold(f.query.replace(/(\b[0-9a-f]{4})[:_-]([0-9a-f]{4}\b)/gi, "$1:$2")).split(" ").filter(Boolean);
  if (words.length === 0) return true;
  const hay = fold([d.name, ...d.ids, ...d.can, KIND_ONE[d.kind], d.status].join(" "));
  return words.every((w) => hay.includes(w));
}
