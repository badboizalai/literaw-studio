import { defineConfig } from "@playwright/test";

const vite = "pnpm -C ui exec vite";
const out = "--outDir ../target/canvas-e2e-ui";

export default defineConfig({
  testDir: "../../canvas",
  outputDir: "../../../../target/canvas-e2e",
  forbidOnly: !!process.env.CI,
  workers: 1,
  use: {
    baseURL: "http://127.0.0.1:4178",
    viewport: { width: 1366, height: 768 },
    launchOptions: { args: ["--enable-unsafe-swiftshader"] },
  },
  webServer: {
    command: `${vite} build --mode test ${out} && ${vite} preview ${out} --host 127.0.0.1 --port 4178 --strictPort`,
    cwd: "../../../..",
    url: "http://127.0.0.1:4178",
    timeout: 120_000,
  },
});
