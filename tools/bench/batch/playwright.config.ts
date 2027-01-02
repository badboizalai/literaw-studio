import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "../../../e2e/batch",
  outputDir: "../../../target/e2e-batch",
  forbidOnly: !!process.env.CI,
  workers: 1,
  timeout: 25 * 60_000,
});
