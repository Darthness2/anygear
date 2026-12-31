import { useEffect, useRef, useState } from "react";
import { ImageUp } from "lucide-react";
import { deviceScreen, errorText } from "./backend.ts";
import { Card } from "./cards.tsx";
import { pack, place, toDots, type Shading } from "./screen.ts";
import type { Device } from "./types.ts";

/** A keyboard's own small screen: pick a picture, see it dot for dot, and show it there. */
export function ScreenCard({ device, width, height }: { device: Device; width: number; height: number }) {
  const [picture, setPicture] = useState<{ name: string; image: ImageBitmap } | null>(null);
  const [fill, setFill] = useState(true);
  const [shading, setShading] = useState<Shading>("dots");
  const [invert, setInvert] = useState(false);
  const [dots, setDots] = useState<Uint8Array | null>(null);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<{ text: string; failed: boolean } | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const file = useRef<HTMLInputElement>(null);

  useEffect(() => () => picture?.image.close(), [picture]);

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d", { willReadFrequently: true });
    if (!ctx) return;
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, width, height);
    if (!picture) return setDots(null);
    const at = place(picture.image, { width, height }, fill);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(picture.image, at.x, at.y, at.width, at.height);
    const pixels = ctx.getImageData(0, 0, width, height);
    const next = toDots(pixels.data, width, height, shading, invert);
    next.forEach((lit, i) => pixels.data.set(lit ? [255, 255, 255, 255] : [0, 0, 0, 255], i * 4));
    ctx.putImageData(pixels, 0, 0);
    setDots(next);
  }, [picture, fill, shading, invert, width, height]);

  const choose = async (chosen: File | undefined) => {
    if (!chosen) return;
    try {
      setPicture({ name: chosen.name, image: await createImageBitmap(chosen) });
      setSaid(null);
    } catch {
      setSaid({ text: "AnyGear couldn’t open that file as a picture. Try a PNG or JPG.", failed: true });
    }
  };

  const send = async (next: Uint8Array, done: string) => {
    setBusy(true);
    try {
      await deviceScreen(device, pack(next));
      setSaid({ text: done, failed: false });
    } catch (e) {
      setSaid({ text: errorText(e), failed: true });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card title="Screen" wide aside={<span className="mono card-hint">{width} × {height}</span>}>
      <div className="ks-stage">
        <canvas
          ref={canvas}
          className="ks-screen"
          width={width}
          height={height}
          role="img"
          aria-label={picture ? `${picture.name} as the keyboard’s screen will show it` : "The keyboard’s screen, empty"}
        />
        {!picture && <p className="ks-empty">Choose a picture to see how it will look</p>}
      </div>
      <input
        ref={file}
        type="file"
        accept="image/*"
        hidden
        onChange={(e) => {
          void choose(e.target.files?.[0]);
          e.target.value = "";
        }}
      />
      {picture && (
        <div className="ks-options">
          <div className="segmented" role="radiogroup" aria-label="Size">
            <button type="button" role="radio" aria-checked={fill} onClick={() => setFill(true)}>Fill</button>
            <button type="button" role="radio" aria-checked={!fill} onClick={() => setFill(false)}>Whole picture</button>
          </div>
          <div className="segmented" role="radiogroup" aria-label="Shading">
            <button type="button" role="radio" aria-checked={shading === "dots"} onClick={() => setShading("dots")}>Photo</button>
            <button type="button" role="radio" aria-checked={shading === "solid"} onClick={() => setShading("solid")}>Logo or text</button>
          </div>
          <label className="rev-follow">
            <span>Swap black and white</span>
            <button type="button" role="switch" className="switch" aria-checked={invert} aria-label="Swap black and white" onClick={() => setInvert(!invert)}>
              <span />
            </button>
          </label>
        </div>
      )}
      <div className="ks-actions">
        {dots && (
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void send(dots, "Sent to the keyboard’s screen.")}>
            Show on keyboard
          </button>
        )}
        <button type="button" className={dots ? "btn btn-secondary" : "btn btn-primary"} onClick={() => file.current?.click()}>
          <ImageUp size={16} strokeWidth={1.6} aria-hidden="true" /> {picture ? "Choose another" : "Choose a picture"}
        </button>
        <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void send(new Uint8Array(width * height), "The screen is cleared.")}>
          Clear the screen
        </button>
      </div>
      {said && (
        <p className="card-note" role={said.failed ? "alert" : "status"}>
          {said.text}
        </p>
      )}
      <p className="card-hint">
        The picture isn’t saved in the keyboard, so you’ll need to send it again after unplugging it. An animated GIF
        shows its first frame. If SteelSeries GG is running, it may draw over your picture.
      </p>
    </Card>
  );
}
