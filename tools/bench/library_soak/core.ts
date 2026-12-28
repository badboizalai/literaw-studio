// The web build has no Rust core: a minimal IPC stand-in for the library (SPEC-U02 E2E and soak).
import { expect, type Page } from "@playwright/test";

export interface Folder {
  path: string;
  /** File names; `count` synthetic ones when omitted. */
  names?: string[];
  count: number;
}

/** Opens the app with a core whose folder dialog returns `folders` in turn, wrapping around. */
export async function openApp(page: Page, folders: Folder[]) {
  await page.route(/\/(thumb|preview)\//, (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="2560" height="1920"><rect width="50%" height="50%"/></svg>',
    }),
  );
  await page.addInitScript((folders) => {
    let picks = 0;
    let loaded = 0; // folders whose last page was served
    const calls: { cmd: string; args: unknown }[] = [];
    const settings = {
      locale: "vi",
      theme: "dark",
      ui: { font_scale: 1, canvas_bg: "dark", level: "advanced" },
      tooltip: { mode: "off", delay_ms: 400, detail_level: "rich" },
    };
    const image = (folder: number, i: number) => ({
      imageId: `f${folder}i${i}`,
      filename: folders[folder].names?.[i] ?? `IMG_${i}.ARW`,
      kind: "raw", w: 6000, h: 4000, rating: 0, flag: null, label: null, hasSidecar: false, edited: false,
      captureTime: null, captureTimeEstimated: false, camera: null, iso: null, thumbEtag: null, errorCode: null,
    });
    const replies: Record<string, (args: Record<string, never>) => unknown> = {
      settings_get: () => settings,
      onboarding_get_state: () => ({ setupVersion: 1 }),
      app_get_state: () => ({ openSessions: [], runningJobs: [], safeMode: false }),
      preset_list: () => [],
      lib_pick_folder: () => {
        const n = picks++ % folders.length;
        return { folderId: String(n), path: folders[n].path };
      },
      lib_scan_folder: () => "job",
      lib_list_images: ({ folderId, offset, limit }) => {
        const folder = Number(folderId);
        const total = folders[folder].count;
        const length = Math.max(0, Math.min(limit, total - offset));
        if (offset + length >= total) document.documentElement.dataset.loaded = String(++loaded);
        return { total, items: Array.from({ length }, (_, i) => image(folder, offset + i)) };
      },
      lib_set_rating: ({ imageIds }) => ({ updated: (imageIds as string[]).length }),
      lib_set_flag: ({ imageIds }) => ({ updated: (imageIds as string[]).length }),
      lib_prefetch: () => null,
      "plugin:event|listen": () => 1,
      "plugin:event|unlisten": () => null,
    };
    Object.assign(window, {
      __calls: calls,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        convertFileSrc: (path: string) => `/${path}`,
        invoke: async (cmd: string, args: Record<string, never>) => {
          if (!replies[cmd]) throw `not mocked: ${cmd}`;
          if (cmd.startsWith("lib_set_")) calls.push({ cmd, args });
          return structuredClone(replies[cmd](args));
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, folders);
  await page.goto("/");
  await expect(page.locator("#tab-library")).toBeVisible();
}

export const calls = (page: Page) =>
  page.evaluate(() => (window as unknown as { __calls: { cmd: string; args: Record<string, unknown> }[] }).__calls);

/** Reaches `selector` with Shift+Tab only (plain Tab toggles the panels). */
export async function tabTo(page: Page, selector: string) {
  const target = page.locator(selector);
  for (let i = 0; i < 60; i++) {
    if (await target.evaluate((el) => el === document.activeElement)) return;
    await page.keyboard.press("Shift+Tab");
  }
  await expect(target).toBeFocused();
}

export async function openFolder(page: Page) {
  await page.locator("[data-open-folder]").click();
  await expect(page.getByRole("gridcell").first()).toBeVisible();
  await page.getByRole("grid").focus();
}
