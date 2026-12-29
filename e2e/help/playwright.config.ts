// Help and i18n E2E on the web UI in Chromium (docs/08-qa/01 §4: vite preview, no Tauri shell). Run: `pnpm e2e`.
import { defineConfig, devices } from "@playwright/test";

// --mode test keeps window.__literawHelp; build/ is git-ignored (tools/help-keys writes its .gitignore).
const vite = "pnpm -C ui exec vite";
const out = "--outDir ../build/e2e-ui";

export default defineConfig({
  testDir: "..",
  testMatch: ["help/*.spec.ts", "i18n/*.spec.ts", "preset/*.spec.ts"],
  outputDir: "../../build/e2e-results",
  forbidOnly: !!process.env.CI,
  use: { ...devices["Desktop Chrome"], baseURL: "http://localhost:4173", trace: "retain-on-failure" },
  webServer: {
    command: `${vite} build --mode test ${out} && ${vite} preview ${out} --port 4173 --strictPort`,
    cwd: "../..",
    url: "http://localhost:4173",
    timeout: 120_000,
  },
});
