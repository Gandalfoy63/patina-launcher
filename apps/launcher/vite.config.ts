import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Must match build.devUrl in crates/launcher/tauri.conf.json.
const TAURI_DEV_PORT = 1420;

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: TAURI_DEV_PORT,
    strictPort: true,
  },
});
