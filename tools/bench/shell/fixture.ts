import { execFile, spawn } from "node:child_process";
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import { chromium, expect, test as base, type Page, type TestInfo } from "@playwright/test";

const uiRequire = createRequire(resolve("ui/package.json"));
const axe = uiRequire("axe-core") as { source: string };
const driverUrl = "http://127.0.0.1:4444";
const cdpPort = 9222;
const completedOnboarding = JSON.stringify({
  schema: 1,
  setupVersion: 1,
  skipped: false,
  genres: [],
  coachMarksEnabled: false,
  coachMarksSeen: [],
});

/** Pre-seed completed onboarding so isolated native profiles enter the main shell instead of the first-run wizard. */
export async function seedCompletedOnboarding(profile: string) {
  const dir = join(profile, "LiteRAW");
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, "onboarding.json"), completedOnboarding);
}

export async function attachAppLogs(info: TestInfo, profile: string) {
  const dir = join(profile, "LiteRAW", "logs");
  const files = await readdir(dir).catch((error) => {
    if (error.code === "ENOENT") return [];
    throw error;
  });
  for (const file of files.filter((name) => name.endsWith(".jsonl"))) {
    await info.attach(file, { path: join(dir, file), contentType: "application/x-ndjson" });
  }
}

export const test = base.extend<{ shell: Page; native: boolean }>({
  native: !!process.env.SHELL_APP,
  shell: async ({ native }, use, info) => {
    const profile = await mkdtemp(join(tmpdir(), "literaw-shell-"));
    if (native) await seedCompletedOnboarding(profile);
    const driverArgs = process.env.SHELL_EDGE_DRIVER ?
      ["--native-driver", process.env.SHELL_EDGE_DRIVER] : [];
    const driver = native ? spawn("tauri-driver", driverArgs, {
      stdio: ["ignore", "pipe", "pipe"],
      env: {
        ...process.env,
        APPDATA: profile,
        LOCALAPPDATA: profile,
      },
    }) : undefined;
    const output: Buffer[] = [];
    driver?.stdout?.on("data", (chunk: Buffer) => output.push(chunk));
    driver?.stderr?.on("data", (chunk: Buffer) => output.push(chunk));
    let driverError: Error | undefined;
    driver?.on("error", (error) => { driverError = error; });
    driver?.on("exit", (code, signal) => {
      driverError = new Error(`tauri-driver exited (code ${code}, signal ${signal})`);
    });
    let sessionId: string | undefined;
    let endpoint = `http://127.0.0.1:${cdpPort}`;
    try {
      if (native) {
        await expect.poll(async () => {
          if (driverError) throw driverError;
          return fetch(`${driverUrl}/status`, {
            signal: AbortSignal.timeout(1000),
          }).then(async (response) => response.ok && (await response.json()).value?.ready === true)
            .catch(() => false);
        }, { timeout: 15_000 }).toBe(true);
        const response = await fetch(`${driverUrl}/session`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ capabilities: { alwaysMatch: {
            "tauri:options": {
              application: resolve(process.env.SHELL_APP!),
              webviewOptions: {
                userDataFolder: join(profile, "webview"),
                additionalBrowserArguments: [`--remote-debugging-port=${cdpPort}`],
              },
            },
          } } }),
          signal: AbortSignal.timeout(30_000),
        });
        const { value } = await response.json();
        if (!response.ok || !value.sessionId) throw new Error(JSON.stringify(value));
        sessionId = value.sessionId;
        const debuggerAddress = value.capabilities?.["ms:edgeOptions"]?.debuggerAddress;
        if (typeof debuggerAddress === "string" && /^(127\.0\.0\.1|localhost):\d+$/.test(debuggerAddress)) {
          endpoint = `http://${debuggerAddress}`;
        }
      }
      const browser = native ? await chromium.connectOverCDP(endpoint) : await chromium.launch();
      try {
        const shell = native ? browser.contexts()[0]?.pages()[0] :
          await browser.newPage({ viewport: { width: 1366, height: 768 } });
        if (!shell) throw new Error("WebView2 page is missing");

        // TC-E2E-016 — deny external web resources before navigation, keep native IPC.
        const external = /^(?:https?|wss?):\/\/(?!127\.0\.0\.1:4173(?:\/|$)|(?:ipc|tauri|literaw)\.localhost(?:\/|$))/;
        const requests: string[] = [];
        await shell.route(external, (route) => {
          requests.push(new URL(route.request().url()).origin);
          return route.abort();
        });
        await shell.routeWebSocket(external, (socket) => {
          requests.push(new URL(socket.url()).origin);
          return socket.close();
        });
        if (native) {
          await info.attach("initial-webview-url", { body: shell.url() });
          // Reloading about:blank would cancel Tauri's pending navigation to the app.
          await shell.waitForURL(/^https?:\/\/tauri\.localhost\//, { timeout: 15_000 });
          await shell.reload();
        } else await shell.goto("http://127.0.0.1:4173");
        await expect(shell.locator("#tab-library")).toBeVisible();
        await shell.evaluate(axe.source);
        await use(shell);
        if (requests.length) await info.attach("external-origins", { body: JSON.stringify(requests) });
        expect(requests, "external resource requests").toEqual([]);
      } finally {
        await browser.close();
      }
    } finally {
      if (sessionId) {
        await fetch(`${driverUrl}/session/${sessionId}`, {
          method: "DELETE", signal: AbortSignal.timeout(5000),
        }).catch(() => {});
      }
      if (driver?.pid) {
        // Terminating the proxy on Windows also needs to stop its native driver.
        await promisify(execFile)("taskkill", ["/PID", String(driver.pid), "/T", "/F"]).catch(() => {});
      }
      try {
        if (native) {
          await info.attach("tauri-driver-output", { body: Buffer.concat(output), contentType: "text/plain" });
          await attachAppLogs(info, profile);
        }
      } finally {
        await rm(profile, { recursive: true, force: true, maxRetries: 5 });
      }
    }
  },
});
