import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { i18nPlugin } from "./i18n.compile.mjs";
import type { Plugin } from "vite";

// Non-literal import: keeps the Node-only guide builder out of the UI type-check program.
const guideModule = new URL("../tools/guide-build/src/vite.ts", import.meta.url).href;
const { guidePlugin } = (await import(/* @vite-ignore */ guideModule)) as { guidePlugin: () => Plugin };

export default defineConfig({
  plugins: [i18nPlugin(), guidePlugin(), svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
  resolve: process.env.VITEST ? { conditions: ["browser"] } : undefined,
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.ts", "src/**/*.test.ts"],
    exclude: ["node_modules/**"],
  },
});
