// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Tauri serves the build from `dist`; in development it loads the dev server on a fixed port.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  clearScreen: false,
  server: { port: 1430, strictPort: true },
  build: { target: "chrome120", outDir: "dist", emptyOutDir: true },
});
