import { useMemo } from "react";
import { css, type Rgb } from "./color.ts";
import type { IconKind } from "./groups.ts";
import { DeviceIcon } from "./icons.tsx";
import { layoutKeys, posKey, type KeyAt } from "./keys.ts";
import type { CapabilityState, DeviceControls } from "./types.ts";

/** How a keyboard's keys are lit, for its picture. */
export type ArtLook =
  | { kind: "off" }
  | { kind: "solid"; color: Rgb; glow: number }
  | { kind: "rainbow"; glow: number }
  | { kind: "per_key"; colors: Record<string, Rgb>; glow: number };

/** A device's picture on the home screen. */
export type Art =
  | { kind: "keyboard"; keys: KeyAt[]; look: ArtLook }
  | { kind: "mouse" }
  | { kind: "wheel" }
  | { kind: "icon"; icon: IconKind };

function cap<K extends CapabilityState["kind"]>(c: DeviceControls | null | undefined, kind: K) {
  if (c?.state.status !== "ready") return undefined;
  return c.state.capabilities.find((x): x is Extract<CapabilityState, { kind: K }> => x.kind === kind);
}

/** The picture for a device, from what it reports: a keyboard is drawn from its own keys. */
export function artFor(controls: DeviceControls | null | undefined, icon: IconKind): Art {
  const keys = cap(controls, "actuation")?.keys;
  if (keys && keys.length > 0) {
    const zone = cap(controls, "lighting")?.zones.find((z) => z.id === "keys");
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
    return { kind: "keyboard", keys: keys.map(({ row, col, code }) => ({ row, col, code })), look };
  }
  if (icon === "mouse") return { kind: "mouse" };
  if (icon === "wheel") return { kind: "wheel" };
  return { kind: "icon", icon };
}

function KeyboardArt({ keys, look }: { keys: KeyAt[]; look: ArtLook }) {
  const signature = keys.map((k) => `${k.row}:${k.col}`).join(",");
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const layout = useMemo(() => layoutKeys(keys), [signature]);
  const u = 10;
  const pad = 6;
  const w = layout.width * u + pad * 2;
  const h = layout.rows * u + pad * 2;
  const glow = look.kind === "off" ? 0 : look.glow;
  return (
    <svg className="art art-keyboard" viewBox={`0 0 ${w} ${h}`} data-look={look.kind} aria-hidden="true" style={{ "--glow": glow } as React.CSSProperties}>
      <rect className="art-case" x={0.5} y={0.5} width={w - 1} height={h - 1} rx={5} />
      {layout.keys.map((k) => {
        const fill =
          look.kind === "solid"
            ? css(look.color)
            : look.kind === "per_key"
              ? (look.colors[posKey(k)] ?? null)
              : look.kind === "rainbow"
                ? `hsl(${(k.x / layout.width) * 300} 90% 60%)`
                : null;
        const color = typeof fill === "string" ? fill : fill ? css(fill) : null;
        const lit = color !== null && color !== "rgb(0 0 0)";
        return (
          <rect
            key={posKey(k)}
            className="art-key"
            data-lit={lit || undefined}
            x={pad + k.x * u + 0.7}
            y={pad + k.y * u + 0.7}
            width={k.w * u - 1.4}
            height={u - 1.4}
            rx={1.6}
            style={lit ? ({ "--c": color } as React.CSSProperties) : undefined}
          />
        );
      })}
    </svg>
  );
}

function MouseArt() {
  return (
    <svg className="art art-mouse" viewBox="0 0 120 180" aria-hidden="true">
      <path className="art-body" d="M60 6C29 6 15 38 15 78v40c0 34 19 56 45 56s45-22 45-56V78C105 38 91 6 60 6Z" />
      <path className="art-line" d="M60 6v64M16 70c26 7 62 7 88 0" />
      <rect className="art-detail" x="55" y="24" width="10" height="24" rx="5" />
    </svg>
  );
}

function WheelArt() {
  return (
    <svg className="art art-wheel" viewBox="0 0 200 200" aria-hidden="true">
      <circle className="art-rim" cx="100" cy="100" r="78" />
      <path className="art-spoke" d="M26 108c24-6 44-6 54 4M174 108c-24-6-44-6-54 4M100 126v52" />
      <circle className="art-hub" cx="100" cy="106" r="24" />
      <rect className="art-mark" x="95" y="18" width="10" height="16" rx="2" />
    </svg>
  );
}

/** A device's picture: drawn from the device itself where AnyGear knows enough. */
export function DeviceArt({ art }: { art: Art }) {
  switch (art.kind) {
    case "keyboard":
      return <KeyboardArt keys={art.keys} look={art.look} />;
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
