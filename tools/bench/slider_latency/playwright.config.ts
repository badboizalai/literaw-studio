// Playwright config for SPEC-U03 slider latency & Develop perf benchmarks (TC-PERF-DEVUI-001..004).
// Web UI benches run against vite preview; native Tier A/B/C e2e latency connects via LITERAW_E2E_CDP.
import { defineConfig, devices } from "@playwright/test";

const vite = "pnpm -C ui exec vite";
const out = "--outDir ../target/bench-develop";

export default defineConfig({
  projects: [
    { name: "latency", testDir: ".", testMatch: "slider_latency.spec.ts" },
    ...(!process.env.LITERAW_E2E_CDP
      ? [{ name: "develop", testDir: "../../../e2e/develop" }]
      : []),
  ],
  outputDir: "../../../target/bench-slider-latency",
  forbidOnly: !!process.env.CI,
  workers: 1,
  timeout: 120_000,
  use: { ...devices["Desktop Chrome"], baseURL: "http://127.0.0.1:4174", viewport: { width: 1366, height: 768 } },
  webServer: process.env.LITERAW_E2E_CDP
    ? undefined
    : {
        command: `${vite} build --mode test ${out} && ${vite} preview ${out} --host 127.0.0.1 --port 4174 --strictPort`,
        cwd: "../../..",
        env: process.env.LITERAW_VITE_NODE_OPTIONS ? { NODE_OPTIONS: process.env.LITERAW_VITE_NODE_OPTIONS } : {},
        url: "http://127.0.0.1:4174",
        timeout: 120_000,
      },
});
