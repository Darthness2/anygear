import { useId, useMemo } from "react";
import { css, type Rgb } from "./color.ts";
import type { IconKind } from "./groups.ts";
import { DeviceIcon } from "./icons.tsx";
import { layoutKeys, physicalKeys, posKey, type KeyAt } from "./keys.ts";
import type { CapabilityState, DeviceControls } from "./types.ts";
import { placeVia, useViaLayout, viaLayoutId, type BoardKey } from "./viaLayout.ts";

/** How a keyboard's keys are lit, for its picture. */
export type ArtLook =
  | { kind: "off" }
  | { kind: "solid"; color: Rgb; glow: number }
  | { kind: "rainbow"; glow: number }
  | { kind: "per_key"; colors: Record<string, Rgb>; glow: number };

/** A device's picture on the home screen. */
export type Art =
  | { kind: "keyboard"; keys: KeyAt[]; look: ArtLook; via?: { definition: string; options?: number } }
  | { kind: "mouse" }
  | { kind: "wheel" }
  | { kind: "icon"; icon: IconKind };

function cap<K extends CapabilityState["kind"]>(c: DeviceControls | null | undefined, kind: K) {
  if (c?.state.status !== "ready") return undefined;
  return c.state.capabilities.find((x): x is Extract<CapabilityState, { kind: K }> => x.kind === kind);
}

/** The picture for a device, from what it reports: a keyboard is drawn from its own keys. */
export function artFor(controls: DeviceControls | null | undefined, icon: IconKind): Art {
  const current = cap(controls, "actuation")?.keys;
  const keyMap = cap(controls, "key_map");
  // A VIA keyboard is drawn from VIA's layout data, named by its first layer.
  const via = viaLayoutId(controls?.definition) && keyMap ? { definition: controls!.definition, options: keyMap.layout_options } : undefined;
  const keys = current ? physicalKeys(current, keyMap?.layout) : via ? keyMap?.layout.filter((k) => k.code !== 0) : undefined;
  if (keys && keys.length > 0) {
    const zones = cap(controls, "lighting")?.zones;
    const zone = zones?.find((z) => z.id === "keys") ?? zones?.find((z) => z.id === "backlight") ?? zones?.find((z) => z.id === "underglow");
    const effect = zone?.effects.find((e) => e.id === zone.effect);
    const glow = zone ? 0.3 + 0.7 * (zone.brightness / Math.max(1, zone.brightness_max)) : 0;
    let look: ArtLook = { kind: "off" };
    if (zone && effect && effect.name !== "Off") {
      if (effect.per_key) {
        const colors: Record<string, Rgb> = {};
        for (const k of cap(controls, "key_colors")?.keys ?? []) colors[posKey(k)] = k.color;
        look = { kind: "per_key", colors, glow };
      } else if ((effect.colorful && zone.colorful) || !effect.color) look = { kind: "rainbow", glow };
      else look = { kind: "solid", color: zone.color, glow };
    }
    return { kind: "keyboard", keys: keys.map(({ row, col, code }) => ({ row, col, code })), look, via };
  }
  if (icon === "mouse") return { kind: "mouse" };
  if (icon === "wheel") return { kind: "wheel" };
  return { kind: "icon", icon };
}

/**
 * A keyboard drawn from its own keys, lit the way backlit keyboards are: the keycaps stay dark,
 * and the light shows through each legend and spills onto the plate around the keys.
 */
function KeyboardArt({ keys, look, via }: { keys: KeyAt[]; look: ArtLook; via?: { definition: string; options?: number } }) {
  const signature = keys.map((k) => `${k.row}:${k.col}`).join(",");
  const viaLayout = useViaLayout(via?.definition);
  const layout = useMemo(
    () => (viaLayout ? placeVia(viaLayout, via?.options, new Map(keys.map((k) => [posKey(k), k.code]))) : layoutKeys(keys)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [signature, viaLayout, via?.options],
  );
  const blur = `art-blur-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const u = 10;
  const pad = 6;
  const w = layout.width * u + pad * 2;
  const h = layout.rows * u + pad * 2;
  const glow = look.kind === "off" ? 0 : look.glow;
  const keysLit = layout.keys.map((k) => {
    const fill =
      look.kind === "solid"
        ? css(look.color)
        : look.kind === "per_key"
          ? (look.colors[posKey(k)] ?? null)
          : look.kind === "rainbow"
            ? `hsl(${(k.x / layout.width) * 300} 90% 60%)`
            : null;
    const color = typeof fill === "string" ? fill : fill ? css(fill) : null;
    return { k, color: color !== null && color !== "rgb(0 0 0)" ? color : null };
  });
  const cap = (k: (typeof layout.keys)[number]) => ({
    x: pad + k.x * u + 0.8,
    y: pad + k.y * u + 0.8,
    width: k.w * u - 1.6,
    height: ((k as BoardKey).h ?? 1) * u - 1.6,
  });
  // Turned keys (ergonomic boards) turn about the point VIA's layout gives.
  const turn = (k: (typeof layout.keys)[number]) => {
    const b = k as BoardKey;
    return b.r ? `rotate(${b.r} ${pad + (b.x + (b.ox ?? 0)) * u} ${pad + (b.y + (b.oy ?? 0)) * u})` : undefined;
  };
  return (
    <svg className="art art-keyboard" viewBox={`0 0 ${w} ${h}`} data-look={look.kind} aria-hidden="true" style={{ "--glow": glow } as React.CSSProperties}>
      <defs>
        <filter id={blur} x="-20%" y="-20%" width="140%" height="140%">
          <feGaussianBlur stdDeviation="1.8" />
        </filter>
      </defs>
      <rect className="art-case" x={0.5} y={0.5} width={w - 1} height={h - 1} rx={5} />
      {/* The light on the plate, under and between the keys. */}
      <g className="art-spill" filter={`url(#${blur})`}>
        {keysLit.map(({ k, color }) =>
          color ? <rect key={posKey(k)} {...cap(k)} rx={2} transform={turn(k)} style={{ "--c": color } as React.CSSProperties} /> : null,
        )}
      </g>
      {keysLit.map(({ k, color }) => {
        const c = cap(k);
        return (
          <g key={posKey(k)} className="art-key" transform={turn(k)} data-lit={color ? "" : undefined} style={color ? ({ "--c": color } as React.CSSProperties) : undefined}>
            <rect className="art-cap" {...c} rx={1.6} />
            {/* The legend, top left, where the light shines through. */}
            <rect className="art-legend" x={c.x + 1.6} y={c.y + 1.6} width={Math.min(3.2, c.width - 3.2)} height={1.4} rx={0.7} />
          </g>
        );
      })}
    </svg>
  );
}

/** A mouse seen from above: a solid body, two buttons, a scroll wheel and a soft rim light. */
function MouseArt() {
  return (
    <svg className="art art-mouse" viewBox="0 0 120 180" aria-hidden="true">
      <path className="ga-body" d="M60 6C29 6 15 38 15 78v40c0 34 19 56 45 56s45-22 45-56V78C105 38 91 6 60 6Z" />
      <path className="ga-button" d="M57.5 9.5C34 11.5 19.5 38 18 69.5c13 4 26 5.6 39.5 6Z" />
      <path className="ga-button" d="M62.5 9.5C86 11.5 100.5 38 102 69.5c-13 4-26 5.6-39.5 6Z" />
      <path className="ga-shade" d="M17.5 92c0 0 0 22 0 26c0 30 17 51 42.5 53c-16-8-26-30-26-58c0-12-6-17-16.5-21Z" />
      <path className="ga-light" d="M23 60C25 38 36 20 50 13" />
      <rect className="ga-wheel" x="54" y="21" width="12" height="30" rx="6" />
      <path className="ga-ridge" d="M56.5 27h7M56.5 31.5h7M56.5 36h7M56.5 40.5h7M56.5 45h7" />
      <rect className="ga-dot" x="57.5" y="58" width="5" height="9" rx="2.5" />
    </svg>
  );
}

/** A wheel facing you: a thick rim, three spokes into a hub, two buttons and the top marker. */
function WheelArt() {
  return (
    <svg className="art art-wheel" viewBox="0 0 200 200" aria-hidden="true">
      <circle className="ga-rim-edge" cx="100" cy="100" r="80" />
      <circle className="ga-rim" cx="100" cy="100" r="80" />
      <path className="ga-light ga-rim-light" d="M38 62A72 72 0 0 1 82 26" />
      <path className="ga-spoke-edge" d="M26 104c22-2 44 0 54 10M174 104c-22-2-44 0-54 10M100 132v42" />
      <path className="ga-spoke" d="M26 104c22-2 44 0 54 10M174 104c-22-2-44 0-54 10M100 132v42" />
      <circle className="ga-hub" cx="100" cy="108" r="28" />
      <circle className="ga-hub-inner" cx="100" cy="108" r="15" />
      <circle className="ga-dot" cx="60" cy="106" r="4" />
      <circle className="ga-dot" cx="140" cy="106" r="4" />
      <rect className="ga-mark" x="94" y="12" width="12" height="18" rx="2.5" />
    </svg>
  );
}

/** A device's picture: drawn from the device itself where AnyGear knows enough. */
export function DeviceArt({ art }: { art: Art }) {
  switch (art.kind) {
    case "keyboard":
      return <KeyboardArt keys={art.keys} look={art.look} via={art.via} />;
    case "mouse":
      return <MouseArt />;
    case "wheel":
      return <WheelArt />;
    default:
      return (
        <span className="art art-icon">
          <DeviceIcon kind={art.icon} size={72} />
        </span>
      );
  }
}
