import { defineConfig, type Connect, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/** `/app` is the desktop app's UI on the website (web-app.html); vercel.json does the same. */
const appRoute: Connect.NextHandleFunction = (req, _res, next) => {
  if (req.url === "/app" || req.url?.startsWith("/app?")) req.url = req.url.replace("/app", "/web-app.html");
  next();
};
const appPage: Plugin = {
  name: "anygear-app-route",
  configureServer: (server) => void server.middlewares.use(appRoute),
  configurePreviewServer: (server) => void server.middlewares.use(appRoute),
};

export default defineConfig({
  plugins: [react(), appPage],
  server: { port: 1420, strictPort: true },
  build: {
    rollupOptions: {
      input: { home: "index.html", download: "download.html", app: "web-app.html" },
    },
  },
});
