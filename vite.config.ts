import { defineConfig } from "vite";
import { resolve } from "node:path";

// Two lightweight HTML entry points: the always-on-top rhythm bar and the
// local preferences panel. No framework, no external assets, no network.
export default defineConfig({
  root: resolve(__dirname, "src"),
  publicDir: false,
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    modulePreload: false,
    outDir: resolve(__dirname, "dist"),
    emptyOutDir: true,
    target: "es2022",
    minify: "esbuild",
    sourcemap: false,
    rollupOptions: {
      input: {
        bar: resolve(__dirname, "src/bar.html"),
        settings: resolve(__dirname, "src/settings.html"),
      },
    },
  },
});
