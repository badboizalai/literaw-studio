import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { i18nPlugin } from "./i18n.compile.mjs";
import { mkdir, writeFile } from "node:fs/promises";
import { relative } from "node:path";
import { fileURLToPath } from "node:url";
import { version as viteVersion, type Plugin } from "vite";

// Non-literal import: keeps the Node-only guide builder out of the UI type-check program.
const guideModule = new URL("../tools/guide-build/src/vite.ts", import.meta.url).href;
const { guidePlugin } = (await import(/* @vite-ignore */ guideModule)) as { guidePlugin: () => Plugin };

function noticesTrace(): Plugin {
  const root = fileURLToPath(new URL("../", import.meta.url));
  const traceDir = new URL("../node_modules/.cache/literaw/", import.meta.url);
  return {
    name: "literaw-notices-trace",
    apply: "build",
    async writeBundle(_options, bundle) {
      const modules = new Set<string>();
      for (const output of Object.values(bundle)) {
        if (output.type !== "chunk") continue;
        for (const [id, module] of Object.entries(output.modules)) {
          if (module.renderedLength === 0) continue;
          // Strip the query that Vite may attach to a real package module.
          const path = relative(root, id.split("?", 1)[0]).replaceAll("\\", "/");
          if (!path.startsWith("../") && path.split("/").includes("node_modules")) modules.add(path);
        }
      }
      await mkdir(traceDir, { recursive: true });
      await writeFile(new URL("vite-bundle-trace.json", traceDir), JSON.stringify({
        viteVersion,
        importer: "ui",
        bundledModules: [...modules].sort(),
      }) + "\n");
    },
  };
}

export default defineConfig({
  plugins: [i18nPlugin(), guidePlugin(), svelte(), noticesTrace()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
  resolve: process.env.VITEST ? { conditions: ["browser"] } : undefined,
  test: {
    environment: "jsdom",
    setupFiles: ["tests/setup.ts"],
    include: ["tests/**/*.test.ts", "src/**/*.test.ts"],
    exclude: ["node_modules/**"],
  },
});
