import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "../../../ui/e2e",
  testMatch: process.env.SHELL_APP
    ? "**/shell/*.spec.ts"
    : ["**/shell/*.spec.ts", "**/develop/open-edit.spec.ts", "**/retouch/heal.spec.ts", "**/context/context.spec.ts"],
  outputDir: "../../../build/e2e-shell",
  forbidOnly: !!process.env.CI,
  workers: 1,
  timeout: 90_000,
  use: { baseURL: "http://127.0.0.1:4173", viewport: { width: 1366, height: 768 } },
  webServer: process.env.SHELL_APP ? undefined : {
    command: "pnpm -C ui exec vite build --manifest --outDir ../build/shell-ui && pnpm -C ui exec vite preview --outDir ../build/shell-ui --host 127.0.0.1 --port 4173 --strictPort",
    cwd: "../../..",
    url: "http://127.0.0.1:4173",
    timeout: 120_000,
  },
});
