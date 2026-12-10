/**
 * AnyGear in the browser: the device code that runs in the service on a computer, built as
 * WebAssembly (crates/anygear-web), plus what it needs from the page (crates/anygear-core/src/web.rs
 * is the other side of every function here):
 *
 * - devices through WebHID, which Chrome, Edge and Opera on a computer have;
 * - settings and profiles in this site's local storage, under "anygear:";
 * - waiting (sleeps, device replies) without freezing the page, through JavaScript Promise
 *   Integration: the WebAssembly pauses while the page carries on.
 *
 * Requests run one at a time, in order, like the service's device lock. Nothing leaves the
 * browser: there is no server behind this page.
 */
import type { WebBackend } from "../../app/platform.ts";
import { inputFields, inputReportIds, interfacesOf, parsePath, reportBytes, type CollectionInfo } from "./hid.ts";
import wasmUrl from "./anygear_web.wasm?url";

// --- The WebHID and JSPI parts of the platform that TypeScript doesn't describe yet. ---

interface HidInputEvent extends Event {
  device: HidDevice;
  reportId: number;
  data: DataView;
}
interface HidDevice extends EventTarget {
  readonly opened: boolean;
  readonly vendorId: number;
  readonly productId: number;
  readonly productName: string;
  readonly collections: readonly CollectionInfo[];
  open(): Promise<void>;
  sendReport(reportId: number, data: BufferSource): Promise<void>;
  sendFeatureReport(reportId: number, data: BufferSource): Promise<void>;
  receiveFeatureReport(reportId: number): Promise<DataView>;
}
interface HidConnectionEvent extends Event {
  device: HidDevice;
}
interface Hid extends EventTarget {
  getDevices(): Promise<HidDevice[]>;
  requestDevice(options: { filters: object[] }): Promise<HidDevice[]>;
}
interface Jspi {
  Suspending: new (f: (...args: never[]) => unknown) => unknown;
  promising: (f: unknown) => (...args: number[]) => Promise<number>;
}

const hid = (globalThis.navigator as unknown as { hid?: Hid } | undefined)?.hid;
const jspi = WebAssembly as unknown as Partial<Jspi>;

/** Why this browser can't run AnyGear, or null when it can. */
export function unsupported(): string | null {
  if (!globalThis.isSecureContext) return "AnyGear needs a secure (https) page to reach devices.";
  if (!hid) return "This browser can’t reach USB devices. Open this page in Chrome or Edge on a computer, or download the app.";
  if (typeof jspi.Suspending !== "function" || typeof jspi.promising !== "function") {
    return "This browser is too old for AnyGear. Update Chrome or Edge, or download the app.";
  }
  return null;
}

// --- Devices ---

const ids = new WeakMap<HidDevice, string>();
const byId = new Map<string, HidDevice>();
let nextId = 1;

function idOf(device: HidDevice): string {
  let id = ids.get(device);
  if (!id) {
    id = `webhid-${nextId++}`;
    ids.set(device, id);
  }
  byId.set(id, device);
  return id;
}

interface Handle {
  device: HidDevice;
  /** The input report IDs this interface receives (empty: all of them). */
  reports: Set<number>;
  queue: Uint8Array[];
  wake: (() => void) | null;
}

const handles = new Map<number, Handle>();
let nextHandle = 1;
/** The latest input report of each ID, per device, for live controller readings. */
const latest = new WeakMap<HidDevice, Map<number, Uint8Array>>();
const listening = new WeakSet<HidDevice>();
const gone = new WeakSet<HidDevice>();

function onInput(event: Event) {
  const { device, reportId, data } = event as HidInputEvent;
  const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice();
  let seen = latest.get(device);
  if (!seen) latest.set(device, (seen = new Map()));
  seen.set(reportId, bytes);
  for (const h of handles.values()) {
    if (h.device !== device || (h.reports.size && !h.reports.has(reportId))) continue;
    h.queue.push(reportBytes(reportId, bytes));
    // Nobody is reading: keep the newest, as the operating system's buffer does.
    if (h.queue.length > 64) h.queue.shift();
    h.wake?.();
  }
}

async function opened(device: HidDevice) {
  if (!device.opened) await device.open();
  if (!listening.has(device)) {
    listening.add(device);
    device.addEventListener("inputreport", onInput);
  }
}

hid?.addEventListener("disconnect", (event) => {
  const { device } = event as HidConnectionEvent;
  gone.add(device);
  for (const [n, h] of handles) {
    if (h.device === device) {
      h.wake?.();
      handles.delete(n);
    }
  }
  const id = ids.get(device);
  if (id) byId.delete(id);
});

async function deviceAt(path: string): Promise<{ device: HidDevice; collection: CollectionInfo } | null> {
  const where = parsePath(path);
  if (!where) return null;
  let device = byId.get(where.id);
  if (!device) {
    // The list may be older than the page's last look: look again.
    for (const d of (await hid?.getDevices()) ?? []) idOf(d);
    device = byId.get(where.id);
  }
  const collection = device?.collections[where.collection];
  return device && collection && !gone.has(device) ? { device, collection } : null;
}

// --- The WebAssembly module and the functions it imports ---

interface Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  result_ptr(): number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let wasm: Exports | null = null;
let lastError = "";

const memory = () => new Uint8Array(wasm!.memory.buffer);
const textAt = (ptr: number, len: number) => decoder.decode(memory().slice(ptr, ptr + len));
/** Copies `data` into the module's buffer if it fits; the length either way, so it can ask again. */
function put(out: number, cap: number, data: Uint8Array): number {
  if (data.length <= cap) memory().set(data, out);
  return data.length;
}
function fail(message: string): number {
  lastError = message;
  return -1;
}
const problem = (e: unknown) => (e instanceof Error ? e.message : String(e));

const imports = {
  now_ms: () => performance.now(),
  unix_ms: () => Date.now(),
  sleep_ms: (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)),

  hid_list: async (out: number, cap: number) => {
    try {
      const devices = (await hid?.getDevices()) ?? [];
      const list = devices.filter((d) => !gone.has(d)).flatMap((d) => interfacesOf(d, idOf(d)));
      return put(out, cap, encoder.encode(JSON.stringify(list)));
    } catch (e) {
      return fail(`The browser couldn’t list devices: ${problem(e)}`);
    }
  },

  hid_open: async (ptr: number, len: number) => {
    const found = await deviceAt(textAt(ptr, len)).catch(() => null);
    if (!found) return fail("The device isn’t connected any more.");
    try {
      await opened(found.device);
    } catch (e) {
      const name = found.device.productName || "the device";
      // Linux lets only root open devices unless a rule allows it, and says so as a failed open.
      if (/linux/i.test(navigator.userAgent) && !/android|cros/i.test(navigator.userAgent)) {
        return fail(`The browser couldn’t open ${name}. On Linux, AnyGear’s device rule has to be added once: see anygear.app/download#linux. (${problem(e)})`);
      }
      return fail(`The browser couldn’t open ${name}. Close other programs that use it and try again. (${problem(e)})`);
    }
    const n = nextHandle++;
    handles.set(n, { device: found.device, reports: inputReportIds(found.collection), queue: [], wake: null });
    return n;
  },

  hid_close: (handle: number) => {
    handles.delete(handle);
  },

  hid_write: async (handle: number, ptr: number, len: number) => {
    const h = handles.get(handle);
    if (!h) return fail("The device isn’t connected any more.");
    const report = memory().slice(ptr, ptr + len);
    try {
      // As on a computer, the first byte is the report ID (0 when the device doesn't number them).
      await h.device.sendReport(report[0], report.subarray(1));
      return 0;
    } catch (e) {
      return fail(`The browser couldn’t send to the device: ${problem(e)}`);
    }
  },

  hid_send_feature: async (handle: number, ptr: number, len: number) => {
    const h = handles.get(handle);
    if (!h) return fail("The device isn’t connected any more.");
    const report = memory().slice(ptr, ptr + len);
    try {
      await h.device.sendFeatureReport(report[0], report.subarray(1));
      return 0;
    } catch (e) {
      return fail(`The browser couldn’t send to the device: ${problem(e)}`);
    }
  },

  hid_get_feature: async (handle: number, id: number, out: number, cap: number) => {
    const h = handles.get(handle);
    if (!h) return fail("The device isn’t connected any more.");
    try {
      const view = await h.device.receiveFeatureReport(id);
      let bytes = new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
      // Some browsers put the report ID first; the device code wants the data only.
      if (bytes.length > cap) bytes = bytes.subarray(bytes.length - cap);
      memory().set(bytes, out);
      return bytes.length;
    } catch (e) {
      return fail(`The browser couldn’t read from the device: ${problem(e)}`);
    }
  },

  hid_read: async (list: number, count: number, out: number, cap: number, timeout: number) => {
    const view = new DataView(wasm!.memory.buffer);
    const mine: Handle[] = [];
    for (let i = 0; i < count; i++) {
      const h = handles.get(view.getInt32(list + i * 4, true));
      if (h) mine.push(h);
    }
    if (!mine.length) return fail("The device isn’t connected any more.");
    const deadline = performance.now() + timeout;
    for (;;) {
      for (const h of mine) {
        const report = h.queue.shift();
        if (report) return put(out, cap, report.subarray(0, cap));
      }
      if (mine.some((h) => gone.has(h.device))) return fail("The device was unplugged.");
      const left = deadline - performance.now();
      if (left <= 0) return 0;
      await new Promise<void>((resolve) => {
        const done = () => {
          clearTimeout(timer);
          for (const h of mine) h.wake = null;
          resolve();
        };
        const timer = setTimeout(done, left);
        for (const h of mine) h.wake = done;
      });
    }
  },

  hid_live: async (ptr: number, len: number, out: number, cap: number) => {
    const found = await deviceAt(textAt(ptr, len)).catch(() => null);
    if (!found) return fail("The device isn’t connected any more.");
    try {
      await opened(found.device);
    } catch (e) {
      return fail(problem(e));
    }
    const reports = [...(latest.get(found.device) ?? new Map<number, Uint8Array>())].map(([id, data]) => [id, [...data]]);
    const seen = { fields: inputFields(found.collection), reports };
    return put(out, cap, encoder.encode(JSON.stringify(seen)));
  },

  store_read: (key: number, keyLen: number, out: number, cap: number) => {
    const text = localStorage.getItem(`anygear:${textAt(key, keyLen)}`);
    return text === null ? -1 : put(out, cap, encoder.encode(text));
  },

  store_write: (key: number, keyLen: number, text: number, textLen: number) => {
    try {
      localStorage.setItem(`anygear:${textAt(key, keyLen)}`, textAt(text, textLen));
      return 0;
    } catch {
      return fail("This browser’s storage for AnyGear is full.");
    }
  },

  store_remove: (key: number, keyLen: number) => {
    localStorage.removeItem(`anygear:${textAt(key, keyLen)}`);
  },

  last_error: (out: number, cap: number) => put(out, cap, encoder.encode(lastError)),

  panicked: (ptr: number, len: number) => {
    console.error("AnyGear stopped:", textAt(ptr, len));
  },
};

/** The imports that wait, which pause the WebAssembly while the page carries on. */
const waiting = new Set(["sleep_ms", "hid_list", "hid_open", "hid_write", "hid_send_feature", "hid_get_feature", "hid_read", "hid_live"]);

interface Module {
  exports: Exports;
  call: (ptr: number, len: number) => Promise<number>;
}

let loaded: Promise<Module> | null = null;

function load(): Promise<Module> {
  loaded ??= (async () => {
    const wrapped = Object.fromEntries(
      Object.entries(imports).map(([name, f]) => [name, waiting.has(name) ? new jspi.Suspending!(f) : f]),
    );
    const response = await fetch(wasmUrl);
    if (!response.ok) throw new Error(`download failed (${response.status})`);
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), { anygear: wrapped } as WebAssembly.Imports);
    wasm = instance.exports as unknown as Exports;
    return { exports: wasm, call: jspi.promising!(instance.exports.call) };
  })();
  // A module that failed to load is tried again next time.
  loaded.catch(() => (loaded = null));
  return loaded;
}

async function run<T>(method: string, params: unknown): Promise<T> {
  const reason = unsupported();
  if (reason) throw reason;
  let m: Module;
  try {
    m = await load();
  } catch (e) {
    throw `AnyGear couldn’t start in this browser. Reload the page to try again. (${problem(e)})`;
  }
  const request = encoder.encode(JSON.stringify({ method, params: params ?? {} }));
  const ptr = m.exports.alloc(request.length);
  memory().set(request, ptr);
  let len: number;
  try {
    len = await m.call(ptr, request.length);
  } catch (e) {
    // The module stopped part-way: start a fresh one for the next request. Settings and
    // profiles are kept in storage; the old module's open devices are let go.
    loaded = null;
    handles.clear();
    console.error(e);
    throw "Something went wrong in AnyGear. Try again; if it keeps happening, reload the page.";
  }
  m.exports.dealloc(ptr, request.length);
  const at = m.exports.result_ptr();
  const reply = JSON.parse(textAt(at, len)) as { result?: T; error?: { message: string } };
  if (reply.error) throw reply.error.message;
  return reply.result as T;
}

let queue: Promise<unknown> = Promise.resolve();

/** One request, after the ones before it. */
function call<T>(method: string, params?: unknown): Promise<T> {
  const next = queue.then(() => run<T>(method, params));
  queue = next.catch(() => undefined);
  return next;
}

// The devices to offer, ready before anyone clicks: the browser only shows its device chooser
// straight after a click.
let filters: Promise<object[]> | null = null;
function deviceFilters(): Promise<object[]> {
  filters ??= call<object[]>("definitions.filters");
  filters.catch(() => (filters = null));
  return filters;
}

export const webBackend: WebBackend = {
  call,
  unsupported,
  /** Opens the browser's device chooser, listing only devices AnyGear has a definition for. */
  async addDevice() {
    if (!hid) throw unsupported();
    const chosen = await hid.requestDevice({ filters: await deviceFilters() });
    return chosen.length > 0;
  },
  /** Calls `f` when a device the site may use is plugged in or out; returns how to stop. */
  onChange(f) {
    hid?.addEventListener("connect", f);
    hid?.addEventListener("disconnect", f);
    return () => {
      hid?.removeEventListener("connect", f);
      hid?.removeEventListener("disconnect", f);
    };
  },
};

if (!unsupported()) void deviceFilters().catch(() => undefined);
