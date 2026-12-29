// Library E2E and soak on the web build, flag `library-compare` on.
// Run: `pnpm exec playwright test -c tools/bench/library_soak` (add `--project soak` or `e2e` for one of them).
import { defineConfig, devices } from "@playwright/test";

const vite = "pnpm -C ui exec vite";
const out = "--outDir ../build/library-ui";

export default defineConfig({
  outputDir: "../../../build/library-results",
  forbidOnly: !!process.env.CI,
  workers: 1,
  use: { ...devices["Desktop Chrome"], baseURL: "http://localhost:4174" },
  projects: [
    { name: "e2e", testDir: "../../../ui/e2e/library" },
    { name: "soak", testDir: "." },
  ],
  webServer: {
    command: `${vite} build ${out} && ${vite} preview ${out} --port 4174 --strictPort`,
    cwd: "../../..",
    env: { VITE_LIBRARY_COMPARE: "1" },
    url: "http://localhost:4174",
    timeout: 120_000,
  },
});
