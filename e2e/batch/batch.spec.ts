import { access, readdir, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, type Page } from "@playwright/test";
import { test as shellTest } from "../../tools/bench/shell/fixture";
import { BATCH_BUDGETS, checkBudgets, fps, p95, scanLogsForLeaks } from "../../tools/bench/batch/timing";

const LOG_TOKENS = ["Ảnh cưới", "Chị Hạnh & Anh Minh", "IMG 001.RAF", "Cô dâu"];

// The fixture attaches the isolated profile's .jsonl logs in its teardown. This auto fixture is set up
// first, so it is torn down last and can scan them.
const test = shellTest.extend<{ logLeakScan: void }>({
  logLeakScan: [async ({}, use, info) => {
    await use();
    if (!info.title.startsWith("TC-E2E-018") || info.status === "skipped") return;
    const logs = info.attachments.filter((a) => a.name.endsWith(".jsonl"));
    expect(logs.length, "no app log to scan").toBeGreaterThan(0);
    for (const log of logs) {
      const text = (log.body ?? await readFile(log.path!)).toString("utf8");
      expect(scanLogsForLeaks(text, LOG_TOKENS), `log leak in ${log.name}`).toEqual([]);
    }
  }, { auto: true }],
});

// Replace only the native folder picker; the real core indexes and scans the folder.
async function openFolder(page: Page, path: string) {
  const { folderId } = await page.evaluate(async (dir) => {
    const internals = (window as unknown as {
      __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<{ folderId: string }> };
    }).__TAURI_INTERNALS__;
    return internals.invoke("lib_open_path", { path: dir });
  }, path);
  await page.route(/^https?:\/\/ipc\.localhost\/lib_pick_folder$/, (route) => route.fulfill({
    json: { folderId, path },
    headers: {
      "access-control-allow-origin": new URL(page.url()).origin,
      "access-control-expose-headers": "Tauri-Response",
      "tauri-response": "ok",
    },
  }));
  await page.locator("[data-open-folder]").click();
  await expect(page.getByRole("gridcell").first()).toBeVisible({ timeout: 60_000 });
}

// Select the whole folder from the keyboard and confirm Sync. Returns ms until the report shows.
async function syncAll(page: Page): Promise<number> {
  await page.getByRole("grid").focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+End");
  await page.keyboard.press("Control+Shift+S");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  const start = performance.now();
  await dialog.locator('button[type="submit"]').click();
  await expect(page.locator(".toast .counts")).toBeVisible({ timeout: 15_000 });
  return performance.now() - start;
}

async function dismissReport(page: Page) {
  await page.locator(".toast .actions button").last().click();
  await expect(page.locator(".toast")).toHaveCount(0);
}

type AxeResult = { violations: Array<{ id: string; impact?: string | null; help: string }> };

async function runAxe(page: Page) {
  const result = await page.evaluate(async () => {
    const axe = (window as unknown as { axe: { run: () => Promise<AxeResult> } }).axe;
    return axe.run();
  });
  return result.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
}

async function setLanguage(page: Page, language: "vi" | "en") {
  await page.evaluate(async (lang) => {
    const internals = (window as unknown as {
      __TAURI_INTERNALS__: { invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };
    }).__TAURI_INTERNALS__;
    await internals.invoke("settings_set", { patch: { ui: { language: lang } } });
  }, language);
}

async function measureScrollFps(page: Page, durationMs = 2000): Promise<number> {
  const frames = await page.evaluate(
    (ms) =>
      new Promise<number[]>((resolve) => {
        const list = document.querySelector<HTMLElement>("[role='grid']");
        const stamps: number[] = [];
        const start = performance.now();
        function step(now: number) {
          stamps.push(now);
          if (list) list.scrollTop = ((now - start) / ms) * Math.max(400, list.scrollHeight);
          if (now - start < ms) requestAnimationFrame(step);
          else resolve(stamps);
        }
        requestAnimationFrame(step);
      }),
    durationMs,
  );
  return fps(frames);
}

// All specs in this file drive the real native Windows WebView2 app via SHELL_APP.
// Skip at suite level so the shell fixture does not launch Chromium on headless Linux/WSL.
test.skip(!process.env.SHELL_APP, "Requires native Windows WebView2 binary (SHELL_APP)");

// TC-E2E-005 — 200 images on Windows Tier B: 5x sync p95, one batch undo, grid scroll FPS.
// The export pause/resume/cancel part of TC-E2E-005 is manual (tools/bench/batch/README.md).
test("TC-E2E-005: batch 200-image sync, undo and scroll FPS", async ({ shell }, info) => {
  const batchDir = process.env.BATCH_200_DIR;
  test.skip(!batchDir, "Set BATCH_200_DIR to a 200-image RAW folder (BATCH-200) on Tier B SSD");
  await openFolder(shell, batchDir!);

  const syncSamples: number[] = [];
  for (let run = 0; run < 5; run += 1) {
    if (run) await dismissReport(shell);
    syncSamples.push(await syncAll(shell));
  }
  await dismissReport(shell);

  const undoStart = performance.now();
  await shell.keyboard.press("Control+z");
  await expect(shell.locator(".toast .counts")).toBeVisible({ timeout: 15_000 });
  const undo200Ms = performance.now() - undoStart;

  const scrollFps = await measureScrollFps(shell, 2000);
  const violations = checkBudgets({ sync200Ms: syncSamples, undo200Ms, scrollFps });
  await info.attach("tc-e2e-005-metrics.json", {
    body: JSON.stringify({ syncSamples, syncP95Ms: p95(syncSamples), undo200Ms, scrollFps }, null, 2),
    contentType: "application/json",
  });
  expect(violations, JSON.stringify(violations)).toEqual([]);
});

// TC-E2E-BAT-007, TC-E2E-021 — axe-core scan in vi and en; the keyboard-only + NVDA pass is manual.
test("TC-E2E-BAT-007 & TC-E2E-021: queue and library axe scan (vi/en)", async ({
  shell,
}) => {

  for (const lang of ["vi", "en"] as const) {
    await setLanguage(shell, lang);
    // Open Export / Queue view via shell navigation tab and verify aria-live region & axe cleanliness.
    await shell.locator("#tab-export").click();
    const queueHeading = shell.locator("#queue-title");
    await expect(queueHeading).toBeVisible({ timeout: 15_000 });
    await expect(shell.locator('p[aria-live="polite"]')).toBeAttached();
    expect(await runAxe(shell), `axe violations in QueueView (${lang})`).toEqual([]);

    // Return to Library and verify no serious/critical axe issues on batch controls.
    await shell.locator("#tab-library").click();
    expect(await runAxe(shell), `axe violations in Library (${lang})`).toEqual([]);
  }
});

// TC-E2E-016 — Offline-only execution and v1 guarantee that faces.db is never created.
test("TC-E2E-016: zero external network connections and no faces.db created in v1", async ({
  shell,
}) => {
  // Network interception and external-request assertion are enforced by tools/bench/shell/fixture.ts.
  await shell.locator("#tab-export").click();
  await expect(shell.locator("#queue-title")).toBeVisible({ timeout: 15_000 });
  await shell.locator("#tab-library").click();

  // Confirm no "People / Nhóm theo người" entry exists in v1 and no faces.db was created.
  await expect(shell.getByText(/Nhóm theo người|Group by person/i)).toHaveCount(0);
  // The fixture runs the app with LOCALAPPDATA set to a temporary profile, not the host's.
  const profiles = (await readdir(tmpdir())).filter((name) => name.startsWith("literaw-shell-"));
  expect(profiles.length).toBeGreaterThan(0);
  for (const name of profiles) {
    await expect(access(join(tmpdir(), name, "LiteRAW", "faces", "faces.db"))).rejects.toThrow();
  }
});

// TC-E2E-018 — Unicode paths never leak into application logs (scanned by logLeakScan above).
test("TC-E2E-018: Unicode folder and filenames do not leak into app logs", async ({ shell }) => {
  const unicodeDir = process.env.BATCH_UNICODE_DIR;
  test.skip(!unicodeDir, "Set BATCH_UNICODE_DIR to a Unicode folder with two or more RAW files");
  await openFolder(shell, unicodeDir!);
  await syncAll(shell);
});

// TC-PERF-BAT-004 & TC-PERF-BAT-005 — Tier B export and retouch throughput + RAM budgets.
test("TC-PERF-BAT-004 & TC-PERF-BAT-005: Tier B throughput and working-set evidence gate", async () => {
  const evidencePath = process.env.BATCH_PERF_EVIDENCE;
  test.skip(!evidencePath, "Set BATCH_PERF_EVIDENCE to the Tier B JSON measurement summary");

  const raw = JSON.parse(await readFile(evidencePath!, "utf8")) as {
    retouch100ExportS?: number;
    export100S?: number;
    peakRamBytes?: number;
    scrollFps?: number;
    sliderDuringExportP95Ms?: number;
  };
  const violations = checkBudgets(raw);
  expect(BATCH_BUDGETS.export100MaxS).toBe(360);
  expect(BATCH_BUDGETS.retouch100ExportMaxS).toBe(900);
  expect(violations, JSON.stringify(violations)).toEqual([]);
});
