// TC-E2E-SEG-001 — Keyboard navigation, vi/en tooltips <= 80 chars, aria-live states,
// Segmenter capability lock, and no-face / no-sky guidance without errors.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: "vi" | "en") =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface SegMock {
  calls: { cmd: string; args: Record<string, unknown> }[];
  emit(event: string, payload: unknown): void;
}
declare global {
  interface Window { segMock: SegMock }
}

async function openMaskPanel(page: Page, locale: "vi" | "en", capability: "reduced" | "basic") {
  await page.route(/\/(thumb|preview)\//, (route) => route.fulfill({
    contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
  }));
  await page.addInitScript(({ catalog, locale, capability }) => {
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const calls: SegMock["calls"] = [];
    const emit = (event: string, payload: unknown) => {
      for (const [id, entry] of listeners) if (entry.event === event) callbacks.get(entry.handler)?.({ id, payload });
    };
    let next = 0;
    let version = 0;
    let masks: unknown[] = [];
    window.segMock = { calls, emit };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: (cb: (value: unknown) => void) => { callbacks.set(++next, cb); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
          calls.push({ cmd, args });
          switch (cmd) {
            case "settings_get":
            case "settings_set":
              return {
                locale,
                theme: "dark",
                ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
                tooltip: { mode: "on", delay_ms: 0, detail_level: "short" },
              };
            case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
            case "app_crash_list": return [];
            case "onboarding_get_state": return { setupVersion: 1 };
            case "lib_pick_folder": return { folderId: "folder", path: "/photos" };
            case "lib_list_images":
              return { items: [{ imageId: "img1", filename: "scene.DNG", kind: "raw", w: 64, h: 48, rating: 0 }], total: 1 };
            case "dev_open_image":
              return {
                sessionId: "s1",
                params: { masks },
                paramsVersion: version,
                sourceKind: "raw",
                readonly: false,
                meta: { width: 64, height: 48 },
                previewInit: { embeddedJpegUrl: "literaw://preview/img1/256" },
              };
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return { params: { masks }, paramsVersion: version, sourceKind: "raw" };
            case "ai_parsing_capability":
              return capability === "reduced"
                ? { capability: "reduced", missing: ["hair", "clothes", "others"] }
                : { capability: "basic", missing: ["person", "hair", "clothes", "others"], reason: "license_gate" };
            case "mask_ai_generate": {
              const task = String(args.task);
              if (task === "subject") {
                return { jobId: "job-sub" };
              }
              if (task === "sky") {
                masks = [...masks, { id: "m-sky", type: "ai", name_key: "edit.mask.sky.label" }];
                version += 1;
                emit("dev://params-changed", { sessionId: "s1", version, source: "ui", paths: ["/masks"] });
                return {
                  maskId: "m-sky",
                  paramsVersion: version,
                  classes: ["sky"],
                  missing: [],
                  capability: "basic",
                  lowConfidence: true,
                  suggestion: true,
                };
              }
              if (task === "background") {
                throw {
                  code: "E_AI_FAILED",
                  messageKey: "common.error.ai_failed",
                  severity: "error",
                  recoverable: true,
                  params: { reason: "empty_subject" },
                };
              }
              return {
                maskId: "m-all",
                paramsVersion: ++version,
                classes: ["person"],
                missing: [],
                capability: "reduced",
                lowConfidence: false,
                suggestion: false,
              };
            }
            case "dev_list_profiles":
            case "look_list":
            case "preset_list": return [];
            case "plugin:event|listen":
              listeners.set(++next, { event: String(args.event), handler: Number(args.handler) });
              return next;
            case "plugin:event|unlisten":
              listeners.delete(Number(args.eventId));
              return null;
            default: return null;
          }
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, { catalog, locale, capability });

  await page.goto("/");
  await page.locator("[data-open-folder]").click();
  await page.getByRole("gridcell").first().dblclick();
  await expect.poll(() => page.evaluate(() => window.segMock.calls.some((c) => c.cmd === "dev_open_image"))).toBe(true);
  const panel = page.locator('[data-panel="edit.mask"]');
  await expect(panel).toBeVisible();
  return panel;
}

for (const locale of ["vi", "en"] as const) {
  test(`TC-E2E-SEG-001 (${locale}): keyboard focus, tooltips <= 80, aria-live pending/suggestion/unavailable, and no-sky/no-face guidance`, async ({ page }) => {
    const messages = load(locale);
    const panel = await openMaskPanel(page, locale, "basic");
    const keys = ["subject", "sky", "background", "person_all"] as const;

    // Keyboard traversal across the four buttons and tooltip length check.
    const first = panel.locator('button[data-help-key="edit.mask.subject"]');
    await first.focus();
    for (let i = 0; i < keys.length; i++) {
      const key = keys[i];
      const expectedShort: string = messages.edit.mask[key].tooltip_short;
      expect(expectedShort.length).toBeLessThanOrEqual(80);
      await expect(panel.locator(`button[data-help-key="edit.mask.${key}"]`)).toBeFocused();
      if (i < keys.length - 1) await page.keyboard.press("Tab");
    }

    const status = panel.locator('[role="status"][aria-live="polite"]');

    // Segmenter unavailable locks only person_all and announces unavailable.
    const personBtn = panel.locator('button[data-help-key="edit.mask.person_all"]');
    await expect(personBtn).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Enter");
    await expect(status).toContainText(messages.common.mask.ai_unavailable);

    // Subject starts async job -> pending -> suggestion on completion.
    await first.focus();
    await page.keyboard.press("Enter");
    await expect(status).toContainText(messages.common.mask.ai_pending);
    await page.evaluate(() => {
      window.segMock.emit("job://done", {
        jobId: "job-sub",
        summary: {
          kind: "ai.mask",
          sessionId: "s1",
          maskId: "m-sub",
          paramsVersion: 2,
          task: "subject",
          classes: ["subject"],
          missing: [],
          capability: "basic",
          lowConfidence: false,
          suggestion: true,
          regenerated: false,
        },
      });
    });
    await expect(status).toContainText(messages.common.mask.ai_suggestion);

    // No sky -> polite guidance, no error alert.
    await panel.locator('button[data-help-key="edit.mask.sky"]').click();
    await expect(status).toContainText(messages.common.mask.sky_none);
    await expect(panel.locator('[role="alert"]')).toHaveCount(0);

    // No subject / no face on background -> polite guidance, no error alert.
    await panel.locator('button[data-help-key="edit.mask.background"]').click();
    await expect(status).toContainText(messages.common.mask.subject_none);
    await expect(panel.locator('[role="alert"]')).toHaveCount(0);
  });
}
