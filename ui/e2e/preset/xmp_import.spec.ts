// TC-E2E-XMP-001
import { expect, test } from "@playwright/test";
import vi from "../../../locales/vi.json" with { type: "json" };
import { openDevelop } from "../../../e2e/help/develop";

test("imports a folder and shows its report and XMP badge", async ({ page }) => {
  await openDevelop(page);
  await page.evaluate(() => {
    const internals = (window as unknown as { __TAURI_INTERNALS__: {
      invoke: (command: string, args: unknown) => Promise<unknown>;
      convertFileSrc: (path: string) => string;
      transformCallback: (callback: (event: unknown) => void) => number;
    } }).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    let imported = false;
    // The shared stand-in drops event callbacks; keep them so the batch job can finish.
    const callbacks: ((event: unknown) => void)[] = [];
    let done: number | undefined;
    internals.transformCallback = (callback) => callbacks.push(callback) - 1;
    internals.convertFileSrc = (path) => `/${path}`;
    internals.invoke = async (command, args) => {
      switch (command) {
        case "plugin:event|listen": {
          const { event, handler } = args as { event: string; handler: number };
          if (event === "job://done") done = handler;
          return 1;
        }
        case "plugin:dialog|open":
          return "/presets";
        case "preset_import_xmp_batch":
          imported = true;
          callbacks[done!]({ event: "job://done", id: 1, payload: { jobId: "job-xmp" } });
          return "job-xmp";
        case "preset_import_xmp_batch_result":
          return {
            summary: { ok: 1, duplicates: 0, failed: 0, meanCoverage: 1 },
            items: [{ fileName: "portrait.xmp", status: "imported", report: {
              mapped: [{ crs: "Exposure2012", value: "0.5", groupKey: "common.xmp_import.field.basic" }],
              approximated: [], unsupported: [], unknown: [], clamped: [], invalid: [], info: [],
              coverage: 1, accuracy: "normal",
            } }],
          };
        case "preset_list":
          return imported ? [{
            id: "x_portrait", hash: "0123456789abcdef", source: "user", nameText: { vi: "Chân dung" },
            groups: ["tone"], amountDefault: 100, favorite: false,
          }] : [];
        case "preset_get":
          return { preset: { extra: { xmp_accuracy: "low", xmp_unsupported_count: 1 } } };
        default:
          return invoke(command, args);
      }
    };
  });

  await page.getByRole("button", { name: vi.common.xmp_import.report.folder }).click();
  await page.getByRole("button", { name: vi.common.xmp_import.report.keep_both }).click();
  const report = page.getByRole("dialog", { name: vi.common.xmp_import.report.title });
  await expect(report.getByText("portrait.xmp")).toBeVisible();
  await expect(report.getByText("Exposure2012")).toBeVisible();
  await report.getByRole("tab", { name: vi.common.xmp_import.report.mapped }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(report.getByRole("tab", { name: vi.common.xmp_import.report.approximated })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByText(vi.preset.import.badge_xmp.label)).toBeVisible();
});
