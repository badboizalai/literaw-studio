// The web build has no Rust core: a minimal IPC stand-in, then the guide's "Try" button mounts the Develop panels.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page } from "@playwright/test";

const catalog = JSON.parse(readFileSync(resolve(__dirname, "../../ui/tests/fixtures/param_catalog.raw.json"), "utf8"));

export async function openDevelop(page: Page) {
  await page.addInitScript((catalog) => {
    const settings = {
      locale: "vi",
      theme: "dark",
      ui: { font_scale: 1, canvas_bg: "dark", level: "advanced" },
      tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
    };
    const replies: Record<string, (args: { patch?: object }) => unknown> = {
      settings_get: () => settings,
      settings_set: ({ patch }) => {
        const { ui, ...rest } = patch as { ui?: object };
        Object.assign(settings, rest);
        Object.assign(settings.ui, ui);
        return settings;
      },
      onboarding_get_state: () => ({ setupVersion: 1 }),
      app_get_state: () => ({
        openSessions: [{ sessionId: "e2e", imageId: "e2e", paramsVersion: 0 }],
        runningJobs: [],
        safeMode: false,
      }),
      dev_param_catalog: () => catalog,
      dev_get_params: () => ({ params: {}, paramsVersion: 0, sourceKind: "raw" }),
      dev_wb_info: () => ({ asShot: { tempK: 5500, tint: 0 }, asShotValid: true, auto: null }),
      dev_list_profiles: () => [],
      look_list: () => [],
      preset_list: () => [],
      preset_amount_state: () => ({ active: false }),
      exp_preset_list: () => [],
      exp_estimate: () => ({ bytes: null, seconds: null }),
      exp_preview_name: () => ({ name: "e2e.jpg" }),
      "plugin:event|listen": () => 1,
      "plugin:event|unlisten": () => null,
      "plugin:event|emit": () => null,
    };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (command: string, args: { patch?: object }) => {
          if (!replies[command]) throw `not mocked: ${command}`; // Tauri rejects with a string, not an Error
          return structuredClone(replies[command](args));
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, catalog);
  await page.goto("/");
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent("help:open-guide", { detail: { anchor: "04-mau-sac-hsl-color-grading#", sourceKey: "common.shell.help" } }),
    ),
  );
  const tryButton = page.locator('[data-guide-try="edit.curve.point"]').first();
  await expect(tryButton).toHaveAttribute("aria-disabled", "false"); // the open session has been read
  await tryButton.click();
  await expect(page.locator('[data-panel="edit.detail"] [role="slider"]').first()).toBeVisible();
  // "Try" moves the focus to its control once that panel has loaded: wait, or it steals focus mid-test.
  await expect(page.locator("[data-panel] .guide-try-highlight")).toHaveCount(1);
  const close = page.locator('[data-guide-drawer] [data-help-key="common.guide.close"]');
  if (await close.isVisible()) await close.click();
  await expect(page.locator("[data-guide-drawer]")).toHaveCount(0);
  await page.mouse.move(0, 400);
  // Drop that control's tooltip and let the 600 ms warm-up window pass.
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await expect(page.getByRole("tooltip")).toHaveCount(0);
  await page.waitForTimeout(700);
}
