import { chromium, expect, test } from "@playwright/test";
import { execFile, spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { availableParallelism, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";
import { gzipSync } from "node:zlib";
import { attachAppLogs, seedCompletedOnboarding } from "../../../tools/bench/shell/fixture";

const exec = promisify(execFile);

// TC-PERF-SHELL-004
test("initial JS chunks fit the shell gzip budget", async ({ browserName }, info) => {
  expect(browserName).toBe("chromium");
  const dist = resolve(process.env.SHELL_DIST ?? "build/shell-ui");
  type Chunk = { file: string; imports?: string[]; isEntry?: boolean };
  const manifest = JSON.parse(await readFile(join(dist, ".vite/manifest.json"), "utf8")) as Record<string, Chunk>;
  const initial = new Set<string>();
  function visit(key: string) {
    if (initial.has(key)) return;
    initial.add(key);
    for (const dependency of manifest[key].imports ?? []) visit(dependency);
  }
  for (const [key, chunk] of Object.entries(manifest)) if (chunk.isEntry) visit(key);
  expect(initial.size).toBeGreaterThan(0);
  const files = await Promise.all([...initial].map(async (key) => {
    const file = manifest[key].file;
    return { file, gzipBytes: gzipSync(await readFile(join(dist, file))).length };
  }));
  const total = files.reduce((sum, file) => sum + file.gzipBytes, 0);
  await info.attach("initial-js-gzip", { body: JSON.stringify({ total, files }), contentType: "application/json" });
  // Vite currently embeds locale messages in the entry. The total includes those bytes.
  expect(total).toBeLessThanOrEqual(250_000);
});

test.describe("Windows release benchmark", () => {
  test.skip(!process.env.SHELL_APP, "Requires the Windows release executable");

  // TC-PERF-SHELL-002
  // TC-PERF-SHELL-003
  test("ten warm launches and idle measurements", async ({ browserName }, info) => {
    test.setTimeout(15 * 60_000);
    expect(browserName).toBe("chromium");
    const profile = await mkdtemp(join(tmpdir(), "literaw-shell-perf-"));
    await seedCompletedOnboarding(profile);
    const endpoint = "http://127.0.0.1:9222";
    const results = [];
    const output: Buffer[] = [];
    try {
      for (let run = 0; run <= 10; run++) {
        const start = performance.now();
        const app = spawn(resolve(process.env.SHELL_APP!), [], {
          env: {
            ...process.env, APPDATA: profile, LOCALAPPDATA: profile,
            WEBVIEW2_USER_DATA_FOLDER: join(profile, "webview"),
            WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222",
          },
          stdio: ["ignore", "pipe", "pipe"],
        });
        app.stdout.on("data", (chunk: Buffer) => output.push(chunk));
        app.stderr.on("data", (chunk: Buffer) => output.push(chunk));
        let launchError: Error | undefined;
        app.on("error", (error) => { launchError = error; });
        app.on("exit", (code, signal) => {
          launchError = new Error(`LiteRAW exited (code ${code}, signal ${signal}) before CDP was ready`);
        });
        try {
          await expect.poll(async () => {
            if (launchError) throw launchError;
            return fetch(`${endpoint}/json/version`).then((response) => response.ok, () => false);
          }, { intervals: [25], timeout: 15_000 }).toBe(true);
          const browser = await chromium.connectOverCDP(endpoint);
          try {
            const [context] = browser.contexts();
            const page = context.pages()[0] ?? await context.waitForEvent("page");
            await page.locator("#tab-edit").click();
            await expect(page.locator("#tab-edit")).toHaveAttribute("aria-selected", "true");
            const firstClickMs = performance.now() - start;
            if (run === 0) continue;
            await delay(60_000);
            const { stdout } = await exec("pwsh", ["-NoProfile", "-File",
              resolve("tools/bench/shell/idle.ps1"), String(app.pid), String(availableParallelism())]);
            const idle = JSON.parse(stdout) as { workingSetMb: number; cpuPercent: number };
            results.push({ firstClickMs, ...idle });
          } finally {
            await browser.close();
          }
        } finally {
          if (app.pid) await exec("taskkill", ["/PID", String(app.pid), "/T", "/F"]).catch(() => {});
        }
      }
    } finally {
      try {
        await info.attach("app-output", { body: Buffer.concat(output), contentType: "text/plain" });
        await attachAppLogs(info, profile);
        await info.attach("warm-and-idle", { body: JSON.stringify(results), contentType: "application/json" });
      } finally {
        await rm(profile, { recursive: true, force: true, maxRetries: 5 });
      }
    }
    const clickP95 = Math.max(...results.map(({ firstClickMs }) => firstClickMs));
    expect.soft(clickP95, "warm launch including CDP and click confirmation").toBeLessThanOrEqual(1500);
    for (const { workingSetMb, cpuPercent } of results) {
      expect.soft(workingSetMb).toBeLessThan(400);
      expect.soft(cpuPercent).toBeLessThan(1);
    }
  });
});
