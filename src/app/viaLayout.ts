/**
 * Where a VIA keyboard's keys are, from VIA's own layout data (definitions/via/layouts.json,
 * served one keyboard at a time as /via/<vvvv-pppp>.json). Pure functions, so they can be tested,
 * and a hook that loads the file.
 */

import { useEffect, useMemo, useState } from "react";
import { layoutKeys, posKey, type KeyAt, type PlacedKey } from "./keys.ts";
import type { KeyCode } from "./types.ts";

/**
 * One keyboard's layout: `o` gives how many choices each layout option has (split backspace,
 * the bottom row and so on); each of `k` is [row, col, x, y, w, h, option, choice] in key units,
 * plus [r, rx, ry] when the key is turned by r degrees about (rx, ry). Option -1 means the key
 * is always there.
 */
export interface ViaLayout {
  o: number[];
  k: number[][];
  /** Each option's name, then its choices' names; an on/off option has its name only. */
  n?: string[][];
}

/** A key drawn where it sits on the board, perhaps taller than wide or turned. */
export interface BoardKey extends PlacedKey {
  /** Height in key units; 1 when not given. */
  h?: number;
  /** Degrees, about (ox, oy), measured from the key's own top left corner in key units. */
  r?: number;
  ox?: number;
  oy?: number;
}

export interface Board {
  keys: BoardKey[];
  width: number;
  rows: number;
}

/** The id of a VIA keyboard's layout file, from its definition id ("via-vvvv-pppp"). */
export function viaLayoutId(definition: string | undefined): string | null {
  const m = /^via-([0-9a-f]{4}-[0-9a-f]{4})$/.exec(definition ?? "");
  return m ? m[1] : null;
}

/**
 * Which choice of each layout option is in use, from the number VIA keeps them in: each option
 * takes as many bits as its choices need (at least one), and the last option sits lowest.
 * Without a number, every option is at its first choice.
 */
export function layoutChoices(counts: number[], packed: number | undefined | null): number[] {
  const out = counts.map(() => 0);
  if (packed === undefined || packed === null) return out;
  let shift = 0;
  for (let i = counts.length - 1; i >= 0; i--) {
    const bits = Math.max(1, Math.ceil(Math.log2(counts[i])));
    const choice = Math.floor(packed / 2 ** shift) % 2 ** bits;
    out[i] = choice < counts[i] ? choice : 0;
    shift += bits;
  }
  return out;
}

/** A layout option's name as VIA files often write it ("SplitBackspace", "ISOEnter") with spaces put back. */
export function optionName(raw: string): string {
  return raw
    .replace(/_/g, " ")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/\s+/g, " ")
    .trim();
}

/** The number VIA keeps layout choices in, from each option's choice: the inverse of `layoutChoices`. */
export function packChoices(counts: number[], choices: number[]): number {
  let packed = 0;
  let shift = 0;
  for (let i = counts.length - 1; i >= 0; i--) {
    const bits = Math.max(1, Math.ceil(Math.log2(counts[i])));
    packed += (choices[i] ?? 0) * 2 ** shift;
    shift += bits;
  }
  return packed;
}

/**
 * The keys to draw: those always there and those of the choices in use, at most once per matrix
 * position, moved so the board starts at 0,0. `codes` names each key by what it does on the
 * first layer.
 */
export function placeVia(layout: ViaLayout, packed: number | undefined | null, codes: Map<string, number>): Board {
  const choices = layoutChoices(layout.o, packed);
  const seen = new Set<string>();
  const keys: BoardKey[] = [];
  for (const [row, col, x, y, w, h, option, choice, r, rx, ry] of layout.k) {
    if (option >= 0 && (choices[option] ?? 0) !== choice) continue;
    const id = posKey({ row, col });
    if (seen.has(id)) continue;
    seen.add(id);
    const key: BoardKey = { row, col, code: codes.get(id) ?? 0, x, y, w, h };
    if (r) Object.assign(key, { r, ox: rx - x, oy: ry - y });
    keys.push(key);
  }
  // The board's bounds, with turned keys' corners where they end up.
  const corners = keys.flatMap((k) => {
    const h = k.h ?? 1;
    const pts = [
      [k.x, k.y],
      [k.x + k.w, k.y],
      [k.x, k.y + h],
      [k.x + k.w, k.y + h],
    ];
    if (!k.r) return pts;
    const a = (k.r * Math.PI) / 180;
    const cx = k.x + (k.ox ?? 0);
    const cy = k.y + (k.oy ?? 0);
    return pts.map(([px, py]) => [cx + (px - cx) * Math.cos(a) - (py - cy) * Math.sin(a), cy + (px - cx) * Math.sin(a) + (py - cy) * Math.cos(a)]);
  });
  if (corners.length === 0) return { keys: [], width: 0, rows: 0 };
  const minX = Math.min(...corners.map((p) => p[0]));
  const minY = Math.min(...corners.map((p) => p[1]));
  const maxX = Math.max(...corners.map((p) => p[0]));
  const maxY = Math.max(...corners.map((p) => p[1]));
  for (const k of keys) {
    k.x -= minX;
    k.y -= minY;
  }
  return { keys, width: maxX - minX, rows: maxY - minY };
}

/** Matrix positions the layout draws, so keys nobody can press aren't offered. */
export function keysOn<T extends KeyAt>(board: Board, keys: T[]): T[] {
  const drawn = new Set(board.keys.map(posKey));
  return keys.filter((k) => drawn.has(posKey(k)));
}

type Loaded = { id: string; layout: ViaLayout | null };

/** Loads a VIA keyboard's layout; `undefined` while loading, `null` for other keyboards or when it can't be had. */
export function useViaLayout(definition: string | undefined): ViaLayout | null | undefined {
  const id = viaLayoutId(definition);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  useEffect(() => {
    if (!id) return;
    let live = true;
    fetch(`/via/${id}.json`)
      .then((r) => (r.ok ? (r.json() as Promise<ViaLayout>) : null))
      .catch(() => null)
      .then((layout) => {
        if (live) setLoaded({ id, layout });
      });
    return () => {
      live = false;
    };
  }, [id]);
  if (!id) return null;
  return loaded?.id === id ? loaded.layout : undefined;
}

/**
 * The board to draw a keyboard on and the keys on it. A VIA keyboard is drawn from VIA's own
 * layout, with the layout choices the keyboard says are in use; others, or a VIA keyboard whose
 * layout can't be loaded, from their keys in matrix order. `board` is null while a layout loads.
 */
export function useKeyboardBoard(
  definition: string | undefined,
  keymap: { layout: KeyCode[]; layout_options?: number } | undefined,
): { board: Board | null; keys: KeyCode[]; layout: ViaLayout | null } {
  const via = useViaLayout(definition);
  const isVia = viaLayoutId(definition) !== null;
  const layout = keymap?.layout ?? [];
  const options = keymap?.layout_options;
  const signature = layout.map((k) => `${k.row}:${k.col}:${k.code}`).join(",");
  return useMemo(() => {
    if (via) {
      const board = placeVia(via, options, new Map(layout.map((k) => [posKey(k), k.code])));
      return { board, keys: keysOn(board, layout), layout: via };
    }
    if (isVia && via === undefined) return { board: null, keys: [], layout: null };
    // Without a layout, a VIA keyboard's empty matrix positions aren't keys.
    const keys = isVia ? layout.filter((k) => k.code !== 0) : layout;
    return { board: layoutKeys(keys), keys, layout: null };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [via, isVia, options, signature]);
}

/** Where a key sits on the board, as CSS variables. */
export function keyStyle(k: BoardKey): Record<string, string | number> {
  const style: Record<string, string | number> = { "--x": k.x, "--y": k.y, "--w": k.w };
  if (k.h && k.h !== 1) style["--h"] = k.h;
  if (k.r) Object.assign(style, { "--r": `${k.r}deg`, "--ox": k.ox ?? 0, "--oy": k.oy ?? 0 });
  return style;
}
