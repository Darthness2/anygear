// Turns OpenRazer's facts about Razer mice (https://github.com/openrazer/openrazer,
// GPL-2.0-or-later) into definitions/razer/mice.tsv, which anygear-core loads as untested
// definitions. Only facts are kept: product IDs, names, the highest DPI, which polling rates a
// mouse takes and which of Razer's two polling rate commands it answers, the transaction ID its
// replies carry, whether it has a battery, and its lighting zones. No code is copied. Usage:
//
//   node scripts/import-razer.mjs <path to a checkout of openrazer/openrazer>

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const source = process.argv[2];
if (!source) {
  console.error("usage: node scripts/import-razer.mjs <openrazer checkout>");
  process.exit(1);
}

const header = readFileSync(join(source, "driver", "razermouse_driver.h"), "utf8");
const driver = readFileSync(join(source, "driver", "razermouse_driver.c"), "utf8");
const python = readFileSync(join(source, "daemon", "openrazer_daemon", "hardware", "mouse.py"), "utf8");

// USB_DEVICE_ID_RAZER_VIPER_MINI -> 0x008a
const pidOf = new Map();
for (const m of header.matchAll(/#define\s+(USB_DEVICE_ID_RAZER_\w+)\s+(0x[0-9a-fA-F]+)/g)) pidOf.set(m[1], Number(m[2]));

/** The body of one of a driver's functions (the mouse driver's unless another is given). */
function body(name, src = driver) {
  const start = src.indexOf(`static ssize_t ${name}(`);
  if (start < 0) throw new Error(`no ${name} in the driver`);
  return src.slice(start, src.indexOf("\n}\n", start));
}

/**
 * For each product ID, what the first group of `case` labels it sits in leads to: `look` is
 * given each line after the labels until a break or return, and its first answer counts.
 */
function perDevice(name, look, src = driver, ids = pidOf, ends = /\bbreak;|\breturn\b|default:/) {
  const out = new Map();
  let pending = [];
  for (const line of body(name, src).split("\n")) {
    const c = /case\s+(USB_DEVICE_ID_RAZER_\w+)\s*:/.exec(line);
    if (c) {
      pending.push(ids.get(c[1]));
      continue;
    }
    const found = look(line);
    if (found !== undefined) {
      for (const pid of pending) {
        if (pid === undefined) continue;
        out.set(pid, { ...found, ...(out.get(pid) ?? {}) });
      }
    }
    if (ends.test(line)) pending = [];
  }
  return out;
}

const tidOf = (line) => {
  const m = /transaction_id\.id\s*=\s*(0x[0-9a-fA-F]+)/.exec(line);
  return m ? { tid: Number(m[1]) } : undefined;
};
const dpi = perDevice("razer_attr_write_dpi", (line) => {
  if (/set_dpi_xy_byte|orochi2011|deathadder3_5g/.test(line)) return { odd: true };
  return tidOf(line);
});
const poll = perDevice("razer_attr_write_poll_rate", (line) => {
  if (/set_polling_rate2\(/.test(line)) return { command: 2 };
  if (/set_polling_rate\(/.test(line)) return { command: 1 };
  if (/orochi2011|deathadder3_5g/.test(line)) return { odd: true };
  return tidOf(line);
});

// Lighting: only mice that take Razer's extended matrix commands for a static colour and for
// brightness, both with the same transaction ID. Off, breathing and spectrum are offered where
// the driver sends them the same way and the daemon offers them for the mouse's zones.
const extended = (line) => {
  if (/mouse_extended_matrix|standard_/.test(line)) return { other: true };
  if (/razer_chroma_extended_matrix_/.test(line)) return { ext: true };
  return tidOf(line);
};
const lightFn = (name) => perDevice(`razer_attr_write_${name}`, extended);
const staticFn = lightFn("matrix_effect_static_common");
const brightnessFn = lightFn("led_brightness");
const EFFECTS = [
  ["off", lightFn("matrix_effect_none_common"), "none"],
  ["breath", lightFn("matrix_effect_breath_common"), "breath_single"],
  ["spectrum", lightFn("matrix_effect_spectrum_common"), "spectrum"],
];
const stagesFn = perDevice("razer_attr_write_dpi_stages", tidOf);
const extendedOk = (f, tid) => f && f.ext && !f.other && f.tid === tid;
// The daemon's method for a zone's static colour, and the zone's name in AnyGear.
const ZONES = [
  ["set_logo_static", "logo"],
  ["set_scroll_static", "scroll"],
  ["set_backlight_static", "backlight"],
  ["set_left_static", "left"],
  ["set_right_static", "right"],
];

// The daemon's classes: names, IDs, highest DPI, what each can do, inherited from the class named.
function readClasses(python) {
  const classes = new Map();
  for (const block of python.split(/^class /m).slice(1)) {
    const head = /^(\w+)\((?:__)?(\w+)\):/.exec(block);
    if (!head) continue;
    const doc = /"""\s*\n\s*Class for the (.+?)\s*\n/.exec(block);
    const pid = /^\s+USB_PID\s*=\s*(0x[0-9a-fA-F]+)/m.exec(block);
    const vid = /^\s+USB_VID\s*=\s*(0x[0-9a-fA-F]+)/m.exec(block);
    const dpiMax = /^\s+DPI_MAX\s*=\s*(\d+)/m.exec(block);
    const rates = /^\s+POLL_RATES\s*=\s*\[([\d,\s]+)\]/m.exec(block);
    const methods = /^\s+METHODS\s*=\s*((?:\w+\.METHODS\s*\+\s*)?\[[\s\S]*?\])/m.exec(block);
    classes.set(head[1], {
      parent: head[2],
      name: doc?.[1],
      pid: pid ? Number(pid[1]) : undefined,
      vid: vid ? Number(vid[1]) : undefined,
      dpiMax: dpiMax ? Number(dpiMax[1]) : undefined,
      rates: rates ? rates[1].split(",").map((r) => Number(r.trim())).filter(Boolean) : undefined,
      methods: methods ? methods[1] : undefined,
    });
  }
  const resolve = (name, key) => {
    for (let c = classes.get(name); c; c = classes.get(c.parent)) if (c[key] !== undefined) return c[key];
    return undefined;
  };
  const methodsOf = (name) => {
    const c = classes.get(name);
    if (!c?.methods) return c ? methodsOf(c.parent) : [];
    const list = [...c.methods.matchAll(/'(\w+)'/g)].map((m) => m[1]);
    const inherited = /^(\w+)\.METHODS/.exec(c.methods);
    return inherited ? [...methodsOf(inherited[1]), ...list] : list;
  };
  return { classes, resolve, methodsOf };
}
const { classes, resolve, methodsOf } = readClasses(python);

const rows = [];
const seen = new Set();
for (const [cls] of classes) {
  const pid = resolve(cls, "pid");
  const vid = resolve(cls, "vid") ?? 0x1532;
  let name = classes.get(cls).name ?? resolve(cls, "name");
  // Bluetooth connections aren't supported (as for Logitech).
  if (vid !== 0x1532 || pid === undefined || !name || seen.has(pid) || /bluetooth/i.test(cls + name)) continue;
  // Say how it's connected when the name doesn't, so a wired and a wireless one can be told apart.
  const how = /(Wired|Wireless|Receiver|Dongle)$/.exec(cls);
  if (how && !/\(|receiver|dongle|wired|wireless/i.test(name)) name = `${name} (${how[1]})`;
  const methods = methodsOf(cls);
  const d = dpi.get(pid);
  const p = poll.get(pid);
  const hasDpi = methods.includes("set_dpi_xy") && d && !d.odd && d.tid !== undefined;
  const hasPoll = methods.includes("set_poll_rate") && p && !p.odd && p.command && p.tid !== undefined;
  if (!hasDpi && !hasPoll) continue;
  const tid = hasDpi ? d.tid : p.tid;
  const lit = ZONES.filter(([m]) => methods.includes(m));
  const lt = staticFn.get(pid)?.tid;
  let lights = "";
  if (lit.length && extendedOk(staticFn.get(pid), lt) && extendedOk(brightnessFn.get(pid), lt)) {
    const effects = EFFECTS.filter(
      ([, fn, method]) => extendedOk(fn.get(pid), lt) && lit.every(([m]) => methods.includes(m.replace("static", method))),
    ).map(([e]) => e);
    const zones = lit.map(([, z]) => z).join(",");
    lights = `0x${lt.toString(16).padStart(2, "0")}:${zones}${effects.length ? `:${effects.join(",")}` : ""}`;
  }
  const dpiMax = hasDpi ? resolve(cls, "dpiMax") ?? 0 : 0;
  const rates = hasPoll ? resolve(cls, "rates") ?? [125, 500, 1000] : [];
  // The classic command only knows 125, 500 and 1000 Hz.
  const usable = p?.command === 1 ? rates.filter((r) => [125, 500, 1000].includes(r)) : rates;
  seen.add(pid);
  rows.push([
    pid.toString(16).padStart(4, "0"),
    name.replace(/^Razer\s+/i, "Razer ").replace(/\s+/g, " ").trim(),
    hasDpi && dpiMax > 0 ? dpiMax : "",
    hasPoll && usable.length ? `${p.command}:${usable.join(",")}` : "",
    `0x${tid.toString(16).padStart(2, "0")}`,
    methods.includes("get_battery") ? "battery" : "",
    lights,
    methods.includes("set_dpi_stages") && hasDpi && stagesFn.get(pid)?.tid !== undefined
      ? `stages:0x${stagesFn.get(pid).tid.toString(16).padStart(2, "0")}`
      : "",
  ]);
}
rows.sort((a, b) => a[0].localeCompare(b[0]));

mkdirSync("definitions/razer", { recursive: true });
writeFileSync(
  "definitions/razer/mice.tsv",
  [
    "# Razer mice: product ID (vendor 1532), name, highest DPI, polling rate command (1 classic or 2",
    "# newer) and the rates it takes, the transaction ID the mouse answers to, and whether it has a",
    "# battery, then its lighting: the transaction ID its lighting commands take, its zones, and",
    "# which effects besides a static colour it takes, then `stages:` and the transaction ID its",
    "# DPI steps command takes.",
    "# Generated by scripts/import-razer.mjs from https://github.com/openrazer/openrazer",
    "# (GPL-2.0-or-later); facts only. Untested: nobody has tried AnyGear with these mice yet.",
    ...rows.map((r) => {
      const cut = [...r];
      while (cut.length > 6 && cut[cut.length - 1] === "") cut.pop();
      return cut.join("\t");
    }),
  ].join("\n") + "\n",
);
console.log(`${rows.length} mice`);

// Razer keyboards (and keypads): only their backlight's lighting, where every command goes through
// Razer's extended matrix commands to the backlight zone with one transaction ID.
const kbdHeader = readFileSync(join(source, "driver", "razerkbd_driver.h"), "utf8");
const kbdDriver = readFileSync(join(source, "driver", "razerkbd_driver.c"), "utf8");
const kbdPython = readFileSync(join(source, "daemon", "openrazer_daemon", "hardware", "keyboards.py"), "utf8");
const kbdPid = new Map();
for (const m of kbdHeader.matchAll(/#define\s+(USB_DEVICE_ID_RAZER_\w+)\s+(0x[0-9a-fA-F]+)/g)) kbdPid.set(m[1], Number(m[2]));
const backlight = (line) => {
  if (/mouse_extended_matrix|standard_|active_varstore/.test(line)) return { other: true };
  if (/razer_chroma_extended_matrix_brightness\(VARSTORE,\s*BACKLIGHT_LED/.test(line)) return { ext: true };
  if (/razer_chroma_extended_matrix_effect_\w+\(VARSTORE,\s*BACKLIGHT_LED/.test(line)) return { ext: true };
  if (/razer_chroma_extended_matrix_/.test(line)) return { other: true };
  return tidOf(line);
};
// The keyboard driver checks its input inside a case and returns there, so only a break ends one.
const kbdFn = (name) => perDevice(`razer_attr_write_${name}`, backlight, kbdDriver, kbdPid, /\bbreak;|default:/);
const kbdStatic = kbdFn("matrix_effect_static");
const kbdBrightness = kbdFn("matrix_brightness");
const KBD_EFFECTS = [
  ["off", kbdFn("matrix_effect_none"), "set_none_effect"],
  ["breath", kbdFn("matrix_effect_breath"), "set_breath_single_effect"],
  ["spectrum", kbdFn("matrix_effect_spectrum"), "set_spectrum_effect"],
];
const kbd = readClasses(kbdPython);
const kbdRows = [];
const kbdSeen = new Set();
for (const [cls] of kbd.classes) {
  const pid = kbd.resolve(cls, "pid");
  const vid = kbd.resolve(cls, "vid") ?? 0x1532;
  let name = kbd.classes.get(cls).name ?? kbd.resolve(cls, "name");
  if (vid !== 0x1532 || pid === undefined || !name || kbdSeen.has(pid) || /bluetooth/i.test(cls + name)) continue;
  const how = /(Wired|Wireless|Receiver|Dongle)$/.exec(cls);
  if (how && !/\(|receiver|dongle|wired|wireless/i.test(name)) name = `${name} (${how[1]})`;
  const methods = kbd.methodsOf(cls);
  const tid = kbdStatic.get(pid)?.tid;
  if (!methods.includes("set_static_effect") || !extendedOk(kbdStatic.get(pid), tid) || !extendedOk(kbdBrightness.get(pid), tid)) continue;
  const effects = KBD_EFFECTS.filter(([, fn, method]) => methods.includes(method) && extendedOk(fn.get(pid), tid)).map(([e]) => e);
  kbdSeen.add(pid);
  kbdRows.push([
    pid.toString(16).padStart(4, "0"),
    name.replace(/^Razer\s+/i, "Razer ").replace(/\s+/g, " ").trim(),
    `0x${tid.toString(16).padStart(2, "0")}:backlight${effects.length ? `:${effects.join(",")}` : ""}`,
  ]);
}
kbdRows.sort((a, b) => a[0].localeCompare(b[0]));
writeFileSync(
  "definitions/razer/keyboards.tsv",
  [
    "# Razer keyboards and keypads: product ID (vendor 1532), name, then their backlight's lighting as",
    "# for mice (transaction ID, zone, effects besides a static colour). Only those whose lighting",
    "# goes through Razer's extended matrix commands. Generated by scripts/import-razer.mjs from",
    "# https://github.com/openrazer/openrazer (GPL-2.0-or-later); facts only. Untested.",
    ...kbdRows.map((r) => r.join("\t")),
  ].join("\n") + "\n",
);
console.log(`${kbdRows.length} keyboards`);
