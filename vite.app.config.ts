import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The desktop app's frontend. Built separately from the website so the site never ships it.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1421, strictPort: true },
  build: {
    outDir: "dist-app",
    rollupOptions: { input: "app.html" },
  },
});
