/**
 * Every device AnyGear can set up, for the website's device list (/devices). Built from the same
 * files the app uses (the TOML definitions, VIA's and Vial's keyboards and OpenRazer's mice), so
 * the list can't drift from what the app accepts. Pure functions, so the tests can feed them the
 * files directly.
 */

export type Kind = "mouse" | "keyboard" | "wheel";

export interface ListedDevice {
  name: string;
  kind: Kind;
  /** Tried on a real one (the definition's status is experimental or confirmed). */
  tested: boolean;
  /** USB IDs as `vvvv:pppp`, for people looking theirs up. */
  ids: string[];
  /** Connected through a Logitech receiver (Lightspeed, Unifying or Bolt). */
  receiver: boolean;
  /** What AnyGear can change or show, in plain words. */
  can: string[];
  /** Where the definition came from, for the small print. */
  source: "anygear" | "via" | "razer";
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
  ["dpi", "DPI"],
  ["dpi_stages", "DPI steps"],
  ["mouse_buttons", "Button remapping"],
  ["onboard_memory", "Onboard memory"],
  ["wheel_range", "Rotation range"],
  ["wheel_centering", "Centring"],
  ["live_input", "Input test"],
  ["rev_lights", "Rev lights"],
  ["polling_rate", "Polling rate"],
  ["battery", "Battery"],
];

export const KIND_NAMES: Record<Kind, string> = { mouse: "Mice", keyboard: "Keyboards", wheel: "Wheels" };
export const KIND_ONE: Record<Kind, string> = { mouse: "Mouse", keyboard: "Keyboard", wheel: "Wheel" };

const hex4 = (n: number) => n.toString(16).padStart(4, "0");

/** The capabilities a set of names stands for, in display order. */
function plain(caps: Set<string>): string[] {
  return CAN.filter(([c]) => caps.has(c)).map(([, name]) => name);
}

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
  const status = field("status");
  return { name, kind, tested: status === "experimental" || status === "confirmed", ids, receiver, can: plain(caps), source: "anygear" };
}

const rows = (tsv: string) => tsv.split("\n").filter((l) => l.trim() && !l.startsWith("#"));

/** definitions/via/keyboards.tsv: keyboards running QMK with VIA or Vial. */
export function fromVia(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [id, , , name, zones, options] = line.split("\t");
    const can = ["Keymap"];
    if (zones?.trim()) can.push("Lighting");
    if (options?.trim()) can.push("Layout choices");
    return { name, kind: "keyboard", tested: false, ids: [id.replace("-", ":")], receiver: false, can, source: "via" };
  });
}

/** definitions/razer/mice.tsv: Razer mice, from OpenRazer's facts. */
export function fromRazer(tsv: string): ListedDevice[] {
  return rows(tsv).map((line) => {
    const [pid, name, dpi, poll, , battery] = line.split("\t");
    const caps = new Set<string>();
    if (dpi?.trim()) caps.add("dpi");
    if (poll?.trim()) caps.add("polling_rate");
    if (battery?.trim()) caps.add("battery");
    return { name, kind: "mouse", tested: false, ids: [`1532:${pid}`], receiver: false, can: plain(caps), source: "razer" };
  });
}

/** Everything, tested devices first, then by name. */
export function allDevices(sources: { toml: string[]; via: string; razer: string }): ListedDevice[] {
  const list = [
    ...sources.toml.map(fromToml).filter((d): d is ListedDevice => d !== null),
    ...fromVia(sources.via),
    ...fromRazer(sources.razer),
  ];
  const collator = new Intl.Collator("en", { sensitivity: "base", numeric: true });
  return list.sort((a, b) => Number(b.tested) - Number(a.tested) || collator.compare(a.name, b.name));
}

export interface Filter {
  query: string;
  kind: Kind | "all";
  testedOnly: boolean;
}

/** Lowercase, with the separators people type in USB IDs made alike ("046D-C095" finds 046d:c095). */
const fold = (s: string) => s.toLowerCase().replace(/[\s_-]+/g, " ").trim();

/** Whether a device fits the filter: every word of the query is in its name, an ID or what it can do. */
export function matches(d: ListedDevice, f: Filter): boolean {
  if (f.kind !== "all" && d.kind !== f.kind) return false;
  if (f.testedOnly && !d.tested) return false;
  const words = fold(f.query.replace(/(\b[0-9a-f]{4})[:_-]([0-9a-f]{4}\b)/gi, "$1:$2")).split(" ").filter(Boolean);
  if (words.length === 0) return true;
  const hay = fold([d.name, ...d.ids, ...d.can, KIND_ONE[d.kind]].join(" "));
  return words.every((w) => hay.includes(w));
}
