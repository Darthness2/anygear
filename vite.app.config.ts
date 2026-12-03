import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { viaLayouts } from "./vite.via.ts";

// The desktop app's frontend. Built separately from the website so the site never ships it.
export default defineConfig({
  plugins: [react(), viaLayouts],
  clearScreen: false,
  server: { port: 1421, strictPort: true },
  build: {
    outDir: "dist-app",
    rollupOptions: { input: "app.html" },
  },
});
