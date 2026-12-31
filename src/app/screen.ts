/** Turning a picture into the dots of a keyboard's own screen, apart from the page so it can be tested. */

export type Shading = "dots" | "solid";

/**
 * Which dots light up, from a picture's RGBA pixels: 1 for lit, row by row. "dots" spreads greys
 * out as patterns of dots (Floyd-Steinberg), which suits photos; "solid" cuts at half brightness,
 * which suits logos and text. Transparent parts count as black.
 */
export function toDots(rgba: ArrayLike<number>, width: number, height: number, shading: Shading, invert: boolean): Uint8Array {
  const grey = new Float32Array(width * height);
  for (let i = 0; i < grey.length; i++) {
    const at = i * 4;
    const light = (0.2126 * rgba[at] + 0.7152 * rgba[at + 1] + 0.0722 * rgba[at + 2]) * (rgba[at + 3] / 255);
    grey[i] = invert ? 255 - light : light;
  }
  const dots = new Uint8Array(grey.length);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x;
      const lit = grey[i] >= 128;
      dots[i] = lit ? 1 : 0;
      if (shading === "solid") continue;
      // What this dot got wrong is shared out over the ones still to come.
      const off = (grey[i] - (lit ? 255 : 0)) / 16;
      if (x + 1 < width) grey[i + 1] += off * 7;
      if (y + 1 === height) continue;
      if (x > 0) grey[i + width - 1] += off * 3;
      grey[i + width] += off * 5;
      if (x + 1 < width) grey[i + width + 1] += off;
    }
  }
  return dots;
}

/** Eight dots to a byte, the leftmost in the high bit, as the service takes them. */
export function pack(dots: Uint8Array): Uint8Array {
  const out = new Uint8Array(dots.length / 8);
  dots.forEach((lit, i) => {
    if (lit) out[i >> 3] |= 0x80 >> (i & 7);
  });
  return out;
}

/** Where to draw a picture on the screen: filling it (edges cut off) or fitting whole inside it. */
export function place(from: { width: number; height: number }, to: { width: number; height: number }, fill: boolean) {
  const pick = fill ? Math.max : Math.min;
  const scale = pick(to.width / from.width, to.height / from.height);
  const width = from.width * scale;
  const height = from.height * scale;
  return { x: (to.width - width) / 2, y: (to.height - height) / 2, width, height };
}
