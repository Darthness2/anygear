import { readFileSync } from "node:fs";
import type { Connect, Plugin } from "vite";

/**
 * Serves each VIA keyboard's layout as /via/<vvvv-pppp>.json, from the one bundled file
 * (definitions/via/layouts.json, made by scripts/import-via.mjs). The app loads only the one it
 * needs. Used by the website and the desktop app's builds alike.
 */
const SOURCE = "definitions/via/layouts.json";

let cache: Record<string, unknown> | null = null;
const layouts = () => (cache ??= JSON.parse(readFileSync(SOURCE, "utf8")) as Record<string, unknown>);

const serve: Connect.NextHandleFunction = (req, res, next) => {
  const m = /^\/via\/([0-9a-f]{4}-[0-9a-f]{4})\.json$/.exec(req.url ?? "");
  const layout = m ? layouts()[m[1]] : undefined;
  if (!layout) return next();
  res.setHeader("Content-Type", "application/json");
  res.end(JSON.stringify(layout));
};

export const viaLayouts: Plugin = {
  name: "anygear-via-layouts",
  configureServer: (server) => void server.middlewares.use(serve),
  configurePreviewServer: (server) => void server.middlewares.use(serve),
  generateBundle() {
    for (const [id, layout] of Object.entries(layouts())) {
      this.emitFile({ type: "asset", fileName: `via/${id}.json`, source: JSON.stringify(layout) });
    }
  },
};
