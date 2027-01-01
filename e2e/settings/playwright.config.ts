import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  outputDir: "../../target/e2e-settings",
  workers: 1,
  forbidOnly: !!process.env.CI,
  use: {
    baseURL: "http://127.0.0.1:4173",
    viewport: { width: 1366, height: 768 },
    trace: "retain-on-failure",
  },
  webServer: {
    command: "pnpm -C ui exec vite build --mode test --outDir ../target/settings-ui && pnpm -C ui exec vite preview --outDir ../target/settings-ui --host 127.0.0.1 --port 4173 --strictPort",
    cwd: "../..",
    url: "http://127.0.0.1:4173",
    timeout: 120_000,
  },
});
