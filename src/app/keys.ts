/**
 * Keys of a keyboard as people know them: labels, sizes and where each sits, worked out from
 * the USB HID usage each matrix position types. Pure functions, so they can be tested.
 */

export interface KeyAt {
  row: number;
  col: number;
  code: number;
}

/** A matrix position. */
export interface KeyPos {
  row: number;
  col: number;
}

export interface PlacedKey extends KeyAt {
  /** Left edge and width in key units (1 = a letter key). */
  x: number;
  y: number;
  w: number;
}

const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS = "1234567890";

const NAMED: Record<number, [label: string, name: string]> = {
  0x28: ["Enter", "Enter"],
  0x29: ["Esc", "Escape"],
  0x2a: ["Back", "Backspace"],
  0x2b: ["Tab", "Tab"],
  0x2c: ["", "Space"],
  0x2d: ["-", "Minus"],
  0x2e: ["=", "Equals"],
  0x2f: ["[", "Left bracket"],
  0x30: ["]", "Right bracket"],
  0x31: ["\\", "Backslash"],
  0x32: ["#", "Hash"],
  0x33: [";", "Semicolon"],
  0x34: ["'", "Quote"],
  0x35: ["`", "Backtick"],
  0x36: [",", "Comma"],
  0x37: [".", "Full stop"],
  0x38: ["/", "Slash"],
  0x39: ["Caps", "Caps Lock"],
  0x46: ["PrtSc", "Print Screen"],
  0x47: ["ScrLk", "Scroll Lock"],
  0x48: ["Pause", "Pause"],
  0x49: ["Ins", "Insert"],
  0x4a: ["Home", "Home"],
  0x4b: ["PgUp", "Page Up"],
  0x4c: ["Del", "Delete"],
  0x4d: ["End", "End"],
  0x4e: ["PgDn", "Page Down"],
  0x4f: ["→", "Right arrow"],
  0x50: ["←", "Left arrow"],
  0x51: ["↓", "Down arrow"],
  0x52: ["↑", "Up arrow"],
  0x64: ["\\", "Backslash"],
  0x65: ["Menu", "Menu"],
  0xe0: ["Ctrl", "Left Ctrl"],
  0xe1: ["Shift", "Left Shift"],
  0xe2: ["Alt", "Left Alt"],
  0xe3: ["Win", "Left Windows"],
  0xe4: ["Ctrl", "Right Ctrl"],
  0xe5: ["Shift", "Right Shift"],
  0xe6: ["Alt", "Right Alt"],
  0xe7: ["Win", "Right Windows"],
};

/** What is printed on the key. */
export function keyLabel(code: number): string {
  return describe(code)[0];
}

/** What the key is called, for screen readers and messages. */
export function keyName(code: number): string {
  return describe(code)[1];
}

function describe(code: number): [string, string] {
  if (code >= 0x04 && code <= 0x1d) {
    const l = LETTERS[code - 0x04];
    return [l, l];
  }
  if (code >= 0x1e && code <= 0x27) {
    const d = DIGITS[code - 0x1e];
    return [d, d];
  }
  if (code >= 0x3a && code <= 0x45) {
    const f = `F${code - 0x39}`;
    return [f, f];
  }
  if (code > 0xff) return ["Fn", "Fn"];
  return NAMED[code] ?? ["?", `Key ${code.toString(16)}`];
}

const WIDTHS: Record<number, number> = {
  0x2a: 2, // Backspace
  0x2b: 1.5, // Tab
  0x31: 1.5, // Backslash
  0x39: 1.75, // Caps Lock
  0x28: 2.25, // Enter
  0xe1: 2.25, // Left Shift
  0xe5: 1.75, // Right Shift
  0xe0: 1.25, // Left Ctrl
  0xe3: 1.25, // Left Windows
  0xe2: 1.25, // Left Alt
  0x2c: 6.25, // Space
};

export function keyWidth(code: number): number {
  return WIDTHS[code] ?? 1;
}

const F1 = 0x3a;
const F12 = 0x45;
/** F1, F5 and F9 start the function key groups. */
const FN_GROUPS = [0x3a, 0x3e, 0x42];
const LEFT = 0x50;
const DOWN = 0x51;
const UP = 0x52;

/**
 * Places keys row by row, left to right in matrix order, with standard widths. The arrow
 * cluster is pushed to the right edge, and the up arrow sits above the down arrow.
 */
export function layoutKeys(keys: KeyAt[]): { keys: PlacedKey[]; width: number; rows: number } {
  const rowIds = [...new Set(keys.map((k) => k.row))].sort((a, b) => a - b);
  const rows = rowIds.map((r) => keys.filter((k) => k.row === r).sort((a, b) => a.col - b.col));
  const natural = rows.map((row) => row.reduce((sum, k) => sum + keyWidth(k.code), 0));
  const width = Math.max(0, ...natural);

  const placed: PlacedKey[][] = rows.map((row, y) => {
    let x = 0;
    const slack = width - natural[y];
    // A short function row gets the usual gaps: after Esc, F4, F8 and F12.
    const fnRow = slack > 0 && row.some((k) => k.code === F1);
    return row.map((k, i) => {
      if (k.code === LEFT && slack > 0) x += slack;
      if (fnRow && (FN_GROUPS.includes(k.code) || row[i - 1]?.code === F12)) x += slack / 4;
      const p = { ...k, x, y, w: keyWidth(k.code) };
      x += p.w;
      return p;
    });
  });

  // Line the up arrow up with the down arrow below it.
  const down = placed.flat().find((k) => k.code === DOWN);
  for (const row of placed) {
    const i = row.findIndex((k) => k.code === UP);
    if (i === -1 || !down || down.y !== row[i].y + 1) continue;
    const shift = down.x - row[i].x;
    if (shift > 0) for (let j = i; j < row.length; j++) row[j].x += shift;
  }

  return { keys: placed.flat(), width, rows: rows.length };
}

export const posKey = (p: { row: number; col: number }) => `${p.row}:${p.col}`;

/**
 * Keys as they are built (the factory layout), for drawing and naming physical keys: a remapped
 * Space bar is still drawn wide and called Space. Without a layout the keys are returned as they are.
 */
export function physicalKeys<T extends KeyAt>(keys: T[], layout: KeyAt[] | undefined): T[] {
  if (!layout || layout.length === 0) return keys;
  const built = new Map(layout.map((k) => [posKey(k), k.code]));
  return keys.map((k) => {
    const code = built.get(posKey(k));
    return code === undefined || code === k.code ? k : { ...k, code };
  });
}

/**
 * Snap tap partners of the chosen keys that aren't chosen themselves. A pair has one actuation
 * point and one rapid trigger switch, so changing either key changes its partner too.
 */
export function pairPartners(chosen: KeyPos[], pairs: { first: KeyPos; second: KeyPos }[]): KeyPos[] {
  const picked = new Set(chosen.map(posKey));
  const out: KeyPos[] = [];
  for (const p of pairs) {
    for (const [mine, other] of [
      [p.first, p.second],
      [p.second, p.first],
    ]) {
      if (picked.has(posKey(mine)) && !picked.has(posKey(other)) && !out.some((k) => posKey(k) === posKey(other))) out.push(other);
    }
  }
  return out;
}

/** Names as people list them: "A", "A and D", "A, D and Q". */
export function listOf(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** Micrometres as millimetres: two decimals, or three when that's what was set. */
export function mm(um: number): string {
  return um % 10 === 0 ? (um / 1000).toFixed(2) : (um / 1000).toFixed(3);
}

export const WASD = [0x1a, 0x04, 0x16, 0x07];

/** TD(n): the key is a mod-tap (n < 20) or toggle (20 to 39) key. */
export const isTapDance = (code: number) => (code & 0xff00) === 0x5700 && (code & 0xff) < 40;
/** DKS(n), n < 20. */
export const isDks = (code: number) => code >= 0x7e05 && code < 0x7e05 + 20;

const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

/** Every plain key an action can type: letters, digits, symbols, F-keys, navigation, modifiers. */
export const PLAIN_KEYS: number[] = [
  ...range(0x04, 0x1d),
  ...range(0x1e, 0x27),
  ...range(0x3a, 0x45),
  0x29, 0x2b, 0x39, 0x2c, 0x28, 0x2a,
  ...range(0x2d, 0x38).filter((c) => c !== 0x32),
  ...range(0xe0, 0xe7),
  0x52, 0x51, 0x50, 0x4f,
  ...range(0x46, 0x4e),
];
export const ARROWS = [0x52, 0x50, 0x51, 0x4f];

/**
 * The value most items share, and how many share it; ties go to the one seen first. The key map
 * states it once and marks only the keys that differ.
 */
export function mostCommon<T>(items: T[]): { value: T; count: number } | null {
  const counts = new Map<T, number>();
  for (const item of items) counts.set(item, (counts.get(item) ?? 0) + 1);
  let best: { value: T; count: number } | null = null;
  // A Map keeps insertion order, so the first seen wins a tie.
  for (const [value, count] of counts) if (!best || count > best.count) best = { value, count };
  return best;
}
