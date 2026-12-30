// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [react()],

  test: {
    include: ['src/**/*.test.ts'],
  },

  clearScreen: false,

  // Restrict dep-scan to the actual app entry so vite doesn't try to crawl
  // cargo-generated HTML under src-tauri/target/doc/ (which references
  // release-build artifacts that don't resolve).
  optimizeDeps: {
    entries: ['index.html'],
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
}));
