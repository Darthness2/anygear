import { useEffect, useRef, useState } from "react";
import { SWATCHES, css, fromHex, hsvToRgb, rgbToHsv, sameRgb, toHex, type Hsv, type Rgb } from "./color.ts";

/**
 * A colour picker: a saturation and brightness square, a hue slider, swatches, and exact hex
 * and RGB fields. `onChange` follows the drag; `onCommit` fires once the choice is made.
 */
export function ColorPicker({
  value,
  onChange,
  onCommit,
  disabled,
}: {
  value: Rgb;
  onChange?: (c: Rgb) => void;
  onCommit: (c: Rgb) => void;
  disabled?: boolean;
}) {
  const [hsv, setHsv] = useState<Hsv>(() => rgbToHsv(value));
  const dragging = useRef(false);
  const square = useRef<HTMLDivElement>(null);
  const rgb = hsvToRgb(hsv);
  const [hex, setHex] = useState(toHex(value));

  // Follow the device, but keep the hue when the colour is grey (where hue is undefined).
  useEffect(() => {
    if (dragging.current) return;
    setHsv((prev) => {
      if (sameRgb(hsvToRgb(prev), value)) return prev;
      const next = rgbToHsv(value);
      return next.s === 0 ? { ...next, h: prev.h } : next;
    });
    setHex(toHex(value));
  }, [value]);

  const update = (next: Hsv, commit: boolean) => {
    setHsv(next);
    const c = hsvToRgb(next);
    setHex(toHex(c));
    onChange?.(c);
    if (commit) onCommit(c);
  };

  const fromPointer = (e: React.PointerEvent, commit: boolean) => {
    const r = square.current!.getBoundingClientRect();
    const s = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    const v = 1 - Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
    update({ ...hsv, s, v }, commit);
  };

  const setChannel = (i: number, text: string) => {
    const n = Math.min(255, Math.max(0, Number(text.replace(/\D/g, "")) || 0));
    const next = [...rgb] as Rgb;
    next[i] = n;
    update(rgbToHsv(next), true);
  };

  return (
    <div className="picker" data-disabled={disabled || undefined}>
      <div
        ref={square}
        className="picker-square"
        role="slider"
        aria-label="Saturation and brightness"
        aria-valuetext={`${Math.round(hsv.s * 100)}% saturation, ${Math.round(hsv.v * 100)}% brightness`}
        tabIndex={disabled ? -1 : 0}
        style={{ "--hue": `hsl(${hsv.h} 100% 50%)` } as React.CSSProperties}
        onPointerDown={(e) => {
          if (disabled) return;
          dragging.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          fromPointer(e, false);
        }}
        onPointerMove={(e) => dragging.current && fromPointer(e, false)}
        onPointerUp={(e) => {
          if (!dragging.current) return;
          dragging.current = false;
          fromPointer(e, true);
        }}
        onKeyDown={(e) => {
          const step = e.shiftKey ? 0.1 : 0.02;
          const moves: Record<string, Partial<Hsv>> = {
            ArrowLeft: { s: Math.max(0, hsv.s - step) },
            ArrowRight: { s: Math.min(1, hsv.s + step) },
            ArrowUp: { v: Math.min(1, hsv.v + step) },
            ArrowDown: { v: Math.max(0, hsv.v - step) },
          };
          if (moves[e.key]) {
            e.preventDefault();
            update({ ...hsv, ...moves[e.key] }, true);
          }
        }}
      >
        <span className="picker-dot" style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%`, background: css(rgb) }} />
      </div>

      <input
        className="picker-hue"
        type="range"
        min={0}
        max={359}
        value={Math.round(hsv.h)}
        disabled={disabled}
        aria-label="Hue"
        onChange={(e) => {
          dragging.current = true;
          update({ ...hsv, h: Number(e.target.value), s: hsv.s || 1, v: hsv.v || 1 }, false);
        }}
        onPointerUp={() => {
          dragging.current = false;
          onCommit(rgb);
        }}
        onKeyUp={() => {
          dragging.current = false;
          onCommit(rgb);
        }}
      />

      <div className="picker-swatches" role="group" aria-label="Colours">
        {SWATCHES.map((c) => (
          <button
            key={toHex(c)}
            type="button"
            className="swatch"
            aria-label={toHex(c)}
            aria-pressed={sameRgb(c, rgb)}
            disabled={disabled}
            style={{ background: css(c) }}
            onClick={() => update(rgbToHsv(c), true)}
          />
        ))}
      </div>

      <div className="picker-fields">
        <label className="picker-field picker-hex">
          <span>Hex</span>
          <input
            className="mono"
            value={hex}
            disabled={disabled}
            spellCheck={false}
            onChange={(e) => setHex(e.target.value.toUpperCase())}
            onBlur={() => {
              const c = fromHex(hex);
              if (c) update(rgbToHsv(c), !sameRgb(c, rgb));
              else setHex(toHex(rgb));
            }}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          />
        </label>
        {(["R", "G", "B"] as const).map((name, i) => (
          <label key={name} className="picker-field">
            <span>{name}</span>
            <input
              key={`${name}-${rgb[i]}`}
              className="mono"
              inputMode="numeric"
              defaultValue={rgb[i]}
              disabled={disabled}
              onBlur={(e) => Number(e.target.value) !== rgb[i] && setChannel(i, e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            />
          </label>
        ))}
      </div>
    </div>
  );
}
