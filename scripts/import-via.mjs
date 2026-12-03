// Turns VIA's keyboard definitions (https://github.com/the-via/keyboards, GPL-3.0) into the
// two files AnyGear bundles:
//
//   definitions/via/keyboards.tsv  which keyboards the service may change: matrix, lighting
//                                  zones and layout choices (read by anygear-core: the gate)
//   definitions/via/effects.tsv    the lighting effect lists keyboards name themselves
//   definitions/via/layouts.json   where each key is drawn and what the layout choices are
//                                  called (read by the app only)
//
// Only facts are kept: names, USB IDs, matrix sizes and key positions. Usage:
//
//   node scripts/import-via.mjs <checkout of the-via/keyboards> [<checkout of vial-kb/vial-qmk>]
//
// Keyboards running Vial (https://github.com/vial-kb/vial-qmk, GPL-2.0-or-later) answer the same
// keymap commands, so with a second checkout their vial.json files are added too, for IDs VIA
// doesn't list. Their lighting is left out: Vial reports an old VIA protocol, for which AnyGear
// doesn't change lighting. IDs more than one keyboard uses, or QMK's placeholder vendor 0xFEED,
// are left out, since AnyGear couldn't tell which keyboard it is.
//
// Keyboards AnyGear already has its own definition for are left out.

import { readFileSync, readdirSync, statSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const source = process.argv[2];
const vialSource = process.argv[3];
if (!source) {
  console.error("usage: node scripts/import-via.mjs <the-via/keyboards checkout> [<vial-kb/vial-qmk checkout>]");
  process.exit(1);
}

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) yield* walk(path);
    else if (name.endsWith(".json")) yield path;
  }
}

// USB IDs AnyGear's own definitions already claim.
const claimed = new Set();
for (const name of readdirSync("definitions").filter((n) => n.endsWith(".toml"))) {
  const text = readFileSync(join("definitions", name), "utf8");
  for (const m of text.matchAll(/vendor_id = (0x[0-9a-fA-F]+)\s*\n\s*product_id = (0x[0-9a-fA-F]+)/g)) {
    claimed.add(`${Number(m[1]).toString(16).padStart(4, "0")}-${Number(m[2]).toString(16).padStart(4, "0")}`);
  }
}

const round = (n) => Math.round(n * 1000) / 1000;

/**
 * Reads a KLE layout as VIA writes it (the rules of kle-serial): every key gets a position and
 * size in key units, its matrix position from the first legend ("row,col") and, for keys that
 * belong to one choice of a layout option, that option from the fourth legend ("option,choice").
 * Decals and rotary encoders are skipped.
 */
function readKle(rows) {
  const keys = [];
  const cur = { x: 0, y: 0, w: 1, h: 1, r: 0, rx: 0, ry: 0, d: false };
  for (const row of rows) {
    if (!Array.isArray(row)) continue;
    for (const item of row) {
      if (typeof item === "object") {
        if (item.r !== undefined) cur.r = item.r;
        if (item.rx !== undefined) {
          cur.rx = item.rx;
          cur.x = cur.rx;
          cur.y = cur.ry;
        }
        if (item.ry !== undefined) {
          cur.ry = item.ry;
          cur.x = cur.rx;
          cur.y = cur.ry;
        }
        if (item.x !== undefined) cur.x += item.x;
        if (item.y !== undefined) cur.y += item.y;
        if (item.w !== undefined) cur.w = item.w;
        if (item.h !== undefined) cur.h = item.h;
        if (item.d) cur.d = true;
        continue;
      }
      const labels = String(item).split("\n");
      const pos = /^(\d+),(\d+)$/.exec(labels[0]?.trim() ?? "");
      const option = /^(\d+),(\d+)$/.exec(labels[3]?.trim() ?? "");
      const encoder = (labels[9] ?? "").trim().startsWith("e");
      if (pos && !cur.d && !encoder) {
        keys.push({
          row: Number(pos[1]),
          col: Number(pos[2]),
          x: cur.x,
          y: cur.y,
          w: cur.w,
          h: cur.h,
          r: cur.r,
          rx: cur.rx,
          ry: cur.ry,
          option: option ? Number(option[1]) : -1,
          choice: option ? Number(option[2]) : 0,
        });
      }
      cur.x += cur.w;
      cur.w = 1;
      cur.h = 1;
      cur.d = false;
    }
    cur.y += 1;
    cur.x = cur.rx;
  }
  return keys;
}

/**
 * VIA draws each layout option's other choices away from the board; moves them onto the first
 * choice's place, as VIA does when one is picked.
 */
function alignChoices(keys) {
  const groups = new Map();
  for (const k of keys) {
    if (k.option < 0) continue;
    const id = `${k.option},${k.choice}`;
    if (!groups.has(id)) groups.set(id, []);
    groups.get(id).push(k);
  }
  const corner = (ks) => ({ x: Math.min(...ks.map((k) => k.x)), y: Math.min(...ks.map((k) => k.y)) });
  for (const [id, ks] of groups) {
    const [option, choice] = id.split(",").map(Number);
    const first = groups.get(`${option},0`);
    if (choice === 0 || !first || ks.some((k) => k.r !== 0)) continue;
    const a = corner(first);
    const b = corner(ks);
    for (const k of ks) {
      k.x += a.x - b.x;
      k.y += a.y - b.y;
    }
  }
}

// Lighting, from VIA's menus. The built-in menus (in VIA's reader package) use fixed effect
// lists, which anygear-core carries: R for underglow (rgblight), M for per-key RGB (rgb_matrix).
// A keyboard's own menus may list its own effects; those go to effects.tsv, each list once.
const CHANNEL_ZONE = { 1: "backlight", 2: "underglow", 3: "keys" };
const BUILT_IN = {
  qmk_backlight: [["backlight", ""]],
  qmk_rgblight: [["underglow", "R"]],
  qmk_backlight_rgblight: [
    ["backlight", ""],
    ["underglow", "R"],
  ],
  qmk_rgb_matrix: [["keys", "M"]],
};
const effectLists = [];
const effectIndex = new Map();

/** "05. BAND_SPIRAL_VAL" or "05.Band Sat" as people would write it: "Band spiral val". */
function effectName(raw) {
  let name = String(raw).replace(/^\s*\d+\s*[.:)-]\s*/, "").replace(/_/g, " ").trim();
  if (name === name.toUpperCase()) name = name.toLowerCase();
  name = name.charAt(0).toUpperCase() + name.slice(1);
  return /^(none|all off|off)$/i.test(name) ? "Off" : name;
}

function lightingOf(def) {
  const zones = new Map();
  const visit = (item) => {
    if (typeof item === "string") {
      for (const [zone, list] of BUILT_IN[item] ?? []) zones.set(zone, list);
      return;
    }
    if (Array.isArray(item)) return item.forEach(visit);
    if (!item || typeof item !== "object") return;
    const c = item.content;
    if (Array.isArray(c) && typeof c[0] === "string" && c[0].startsWith("id_qmk_")) {
      const m = /^id_qmk_(backlight|rgblight|rgb_matrix)_(\w+)$/.exec(c[0]);
      const channel = { backlight: 1, rgblight: 2, rgb_matrix: 3 }[m?.[1]];
      if (m && c[1] === channel) {
        const zone = CHANNEL_ZONE[channel];
        if (!zones.has(zone)) zones.set(zone, channel === 2 ? "R" : channel === 3 ? "M" : "");
        if (m[2] === "effect" && channel !== 1 && Array.isArray(item.options)) {
          const pairs = item.options.map((o, i) => (Array.isArray(o) ? [o[1], effectName(o[0])] : [i, effectName(o)]));
          if (pairs.every(([v]) => Number.isInteger(v) && v >= 0 && v < 256)) {
            const text = pairs.map(([v, n]) => `${v}=${n.replace(/[|=\s]+/g, " ").trim()}`).join("|");
            if (!effectIndex.has(text)) {
              effectIndex.set(text, effectLists.length);
              effectLists.push(text);
            }
            zones.set(zone, `E${effectIndex.get(text)}`);
          }
        }
      }
      return;
    }
    if (item.content) visit(item.content);
  };
  visit(def.menus ?? []);
  // Older definitions name lighting directly.
  if (typeof def.lighting === "string") for (const [zone, list] of BUILT_IN[def.lighting] ?? []) zones.set(zone, list);
  return [...zones].map(([zone, list]) => (list ? `${zone}=${list}` : zone)).join(",");
}

const gate = [];
const layouts = {};
let skipped = 0;

/** The gate line and layout of one keyboard, or null when it can't be used. */
function keyboard(def, id, lighting) {
  const rows = def.matrix?.rows;
  const cols = def.matrix?.cols;
  if (!(rows > 0 && rows <= 32) || !(cols > 0 && cols <= 32)) return null;
  const keys = readKle(def.layouts?.keymap ?? []).filter((k) => k.row < rows && k.col < cols);
  if (keys.length === 0) return null;
  alignChoices(keys);
  const name = String(def.name).replace(/[\t\r\n]+/g, " ").trim();
  // Option choices: a plain label is an on/off option (2 choices), a list names its choices.
  const labels = def.layouts?.labels ?? [];
  const options = labels.map((l) => (Array.isArray(l) ? Math.max(2, l.length - 1) : 2));
  return {
    line: [id, rows, cols, name, lighting, options.join(",")],
    layout: {
      o: options,
      n: labels.map((l) => (Array.isArray(l) ? l.map(String) : [String(l)])),
      k: keys.map((k) => {
        const out = [k.row, k.col, round(k.x), round(k.y), round(k.w), round(k.h), k.option, k.choice];
        if (k.r) out.push(round(k.r), round(k.rx), round(k.ry));
        return out;
      }),
    },
  };
}

/** "vvvv-pppp", or null for IDs that aren't real USB IDs. */
function usbId(vendor, product) {
  const vid = Number(vendor);
  const pid = Number(product);
  if (!(Number.isInteger(vid) && vid > 0 && vid <= 0xffff && Number.isInteger(pid) && pid >= 0 && pid <= 0xffff)) return null;
  return `${vid.toString(16).padStart(4, "0")}-${pid.toString(16).padStart(4, "0")}`;
}

for (const path of walk(join(source, "v3"))) {
  const def = JSON.parse(readFileSync(path, "utf8"));
  const id = usbId(def.vendorId, def.productId);
  const kb = id && !claimed.has(id) && !layouts[id] ? keyboard(def, id, lightingOf(def)) : null;
  if (!kb) {
    skipped++;
    continue;
  }
  gate.push(kb.line);
  layouts[id] = kb.layout;
}
const viaCount = gate.length;

if (vialSource) {
  const root = join(vialSource, "keyboards");
  const readJson = (path) => {
    try {
      return JSON.parse(readFileSync(path, "utf8"));
    } catch {
      return null;
    }
  };
  // QMK merges info.json (and keyboard.json) from the keyboards folder down to the keyboard's own.
  const usbOf = (dir) => {
    const parts = dir.slice(root.length + 1).split(/[\\/]/);
    let vid;
    let pid;
    let name;
    for (let i = 1; i <= parts.length; i++) {
      for (const file of ["info.json", "keyboard.json"]) {
        const info = readJson(join(root, ...parts.slice(0, i), file));
        if (info?.usb?.vid) vid = info.usb.vid;
        if (info?.usb?.pid) pid = info.usb.pid;
        if (info?.keyboard_name) name = [info.manufacturer, info.keyboard_name].filter(Boolean).join(" ");
      }
    }
    return { vid, pid, name };
  };
  const found = new Map();
  for (const path of walk(root)) {
    if (!path.endsWith(`${join("keymaps", "vial", "vial.json")}`)) continue;
    const def = readJson(path);
    if (!def) continue;
    const dir = path.slice(0, -join("keymaps", "vial", "vial.json").length - 1);
    const usb = def.vendorId && def.productId ? { vid: def.vendorId, pid: def.productId } : usbOf(dir);
    const id = usbId(usb.vid, usb.pid);
    if (!id) continue;
    if (!def.name) def.name = usb.name ?? usbOf(dir).name ?? dir.slice(root.length + 1).replace(/[\\/]/g, " ");
    if (!found.has(id)) found.set(id, []);
    found.get(id).push(def);
  }
  let added = 0;
  for (const [id, defs] of found) {
    // Several keyboards with one ID, or QMK's placeholder vendor: AnyGear couldn't tell them apart.
    if (defs.length > 1 || id.startsWith("feed-") || claimed.has(id) || layouts[id]) continue;
    const kb = keyboard(defs[0], id, "");
    if (!kb) continue;
    gate.push(kb.line);
    layouts[id] = kb.layout;
    added++;
  }
  console.log(`${added} more from Vial`);
}

gate.sort((a, b) => a[0].localeCompare(b[0]));
mkdirSync("definitions/via", { recursive: true });
const header = [
  "# VIA keyboards: vendor-product, matrix rows, matrix columns, name, lighting zones (zone=effect",
  "# list: R underglow, M per-key RGB, En line n of effects.tsv) and layout option choice counts.",
  "# Generated by scripts/import-via.mjs from https://github.com/the-via/keyboards (GPL-3.0) and",
  "# https://github.com/vial-kb/vial-qmk (GPL-2.0-or-later); facts only. AnyGear may change these",
  "# keyboards' keymaps, lighting and layout choices through VIA's protocol.",
];
writeFileSync(
  "definitions/via/keyboards.tsv",
  `${header.join("\n")}\n${gate.map((g) => g.join("\t")).join("\n")}\n`,
);
writeFileSync(
  "definitions/via/effects.tsv",
  [
    "# Lighting effect lists VIA keyboards name in their own menus: value=name, separated by |.",
    "# Generated by scripts/import-via.mjs from https://github.com/the-via/keyboards (GPL-3.0).",
    ...effectLists,
  ].join("\n") + "\n",
);
const sorted = Object.fromEntries(Object.keys(layouts).sort().map((k) => [k, layouts[k]]));
writeFileSync("definitions/via/layouts.json", `${JSON.stringify(sorted)}\n`);
console.log(`${gate.length} keyboards (${viaCount} from VIA), ${skipped} skipped`);
