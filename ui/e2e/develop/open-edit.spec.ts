// The web build exercises real WebGL and the Tauri channel/event wire format against a stand-in core.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const vi = JSON.parse(readFileSync(new URL("../../../locales/vi.json", import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Mock {
  frame(imageId: string, red: number, final: boolean, version?: number): void;
  finishOpen(imageId: string): void;
  closed: string[];
  consumed: [string, number][];
  opened: string[];
  viewport: string[];
  presented: number[];
  samples: [number, number][];
  wbPicks: [number, number][];
  tatSteps: number[];
}
declare global { interface Window { developMock: Mock } }

async function openLibrary(page: Page) {
  await page.route(/\/(thumb|preview)\//, (route) => route.fulfill({
    contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
  }));
  await page.addInitScript(({ catalog, corruptKey }) => {
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const emit = (name: string, payload: unknown) => {
      for (const [id, entry] of listeners) if (entry.event === name) callbacks.get(entry.handler)?.({ id, payload });
    };
    const sessions = new Map<string, { handler: number; index: number; gen: number }>();
    const pending = new Map<string, () => void>();
    const opened: string[] = [];
    const closed: string[] = [];
    const consumed: [string, number][] = [];
    const viewport: string[] = [];
    const presented: number[] = [];
    const samples: [number, number][] = [];
    const wbPicks: [number, number][] = [];
    const tatSteps: number[] = [];
    const send = (imageId: string, red: number, final: boolean, version = 0) => {
      const session = sessions.get(imageId)!;
      const gen = ++session.gen;
      const w = 16, h = 12;
      const buffer = new ArrayBuffer(32 + w * h * 4);
      const header = new DataView(buffer);
      [0x4c525046, w, h, w * 4].forEach((v, i) => header.setUint32(i * 4, v, true));
      header.setUint16(16, 1, true);
      header.setUint16(18, Number(final), true);
      header.setUint32(20, gen, true);
      header.setBigUint64(24, BigInt(version), true);
      const rgba = new Uint8Array(buffer, 32);
      for (let i = 0; i < rgba.length; i += 4) rgba.set([red, 0, 0, 255], i);
      emit("dev://preview-frame", { sessionId: imageId, gen, w, h, version, level: 2, final, variant: "after" });
      callbacks.get(session.handler)?.({ index: session.index++, message: buffer });
    };
    // Sample the canvas immediately after the actual WebGL draw, before the default buffer clears.
    const draw = WebGL2RenderingContext.prototype.drawArrays;
    WebGL2RenderingContext.prototype.drawArrays = function (mode, first, count) {
      draw.call(this, mode, first, count);
      if (!(this.canvas instanceof HTMLCanvasElement) || this.canvas.getAttribute("role") !== "img") return;
      const pixel = new Uint8Array(4);
      this.readPixels(this.canvas.width >> 1, this.canvas.height >> 1, 1, 1, this.RGBA, this.UNSIGNED_BYTE, pixel);
      presented.push(pixel[0]);
    };
    let next = 0;
    let version = 0;
    const params = {};
    const items = ["first", "slow", "last", "broken"].map((imageId) => ({ imageId, filename: imageId + ".DNG", kind: "raw", w: 64, h: 48, rating: 0 }));
    window.developMock = { frame: send, finishOpen: (id) => pending.get(id)?.(), opened, closed, consumed, presented, viewport, samples, wbPicks, tatSteps };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: (callback: (value: unknown) => void) => { callbacks.set(++next, callback); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (cmd: string, args: Record<string, never> = {}) => {
          const { imageId, sessionId, generation, patch, event, handler, eventId, channel, quality, x, y, delta } = args;
          switch (cmd) {
            case "settings_get": return { locale: "vi", theme: "dark", ui: { font_scale: 1, canvas_bg: "dark", level: "basic" }, tooltip: { mode: "off" } };
            case "onboarding_get_state": return { setupVersion: 1 };
            case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
            case "lib_pick_folder": return { folderId: "folder", path: "/photos" };
            case "lib_list_images": return { items, total: items.length };
            case "dev_open_image": {
              const serialized = typeof channel === "string" ? channel : (channel as { toJSON(): string }).toJSON();
              sessions.set(imageId, { handler: Number(serialized.split("__CHANNEL__:")[1]), index: 0, gen: 0 });
              opened.push(imageId);
              if (imageId === "slow") await new Promise<void>((resolve) => pending.set(imageId, resolve));
              if (imageId === "broken") emit("dev://open-failed", {
                sessionId: imageId, error: { code: "E_DECODE_CORRUPT", messageKey: corruptKey, severity: "error", recoverable: true },
              });
              return { sessionId: imageId, params, paramsVersion: version, sourceKind: "raw", readonly: false,
                meta: { width: 64, height: 48 }, previewInit: { embeddedJpegUrl: "literaw://preview/" + imageId + "/256" } };
            }
            case "dev_close_image": closed.push(sessionId); return null;
            case "dev_frame_consumed": consumed.push([sessionId, generation]); return null;
            case "dev_set_viewport": viewport.push(quality); return null;
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return { params, paramsVersion: version, sourceKind: "raw" };
            case "dev_set_params": {
              Object.assign(params, patch);
              send(sessionId, 80 + ++version, true, version);
              return version;
            }
            case "dev_wb_info": return { asShot: { tempK: 5500, tint: 0 }, asShotValid: true, auto: null };
            case "dev_color_sample": {
              samples.push([x, y]);
              return { oklch: [0.5, 0.1, 120], bandWeights: [0, 0, 0, 1, 0, 0, 0, 0], zoneWeights: [0, 1, 0], sourceXy: [x, y] };
            }
            case "dev_wb_pick": {
              wbPicks.push([x, y]);
              return { patch: { wb: { mode: "picker", temp_k: 5200, tint: 4 } }, clamped: false, validFraction: 1 };
            }
            case "hsl_tat_patch": {
              tatSteps.push(delta);
              return { hsl: { green: { h: delta } } };
            }
            case "dev_list_profiles":
            case "look_list":
            case "preset_list": return [];
            case "plugin:event|listen": listeners.set(++next, { event, handler }); return next;
            case "plugin:event|unlisten": listeners.delete(eventId); return null;
            default: return null;
          }
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, { catalog, corruptKey: "common.error.decode_corrupt" });
  await page.goto("/");
  await page.locator("[data-open-folder]").click();
  await expect(page.getByRole("gridcell")).toHaveCount(4);
}

const colour = (page: Page) => page.evaluate(() => window.developMock.presented.at(-1));
const strip = (page: Page) => page.locator("#filmstrip-content");

// TC-E2E-VIEW-005
test("Enter opens Develop, then a final frame and an exposure edit reach the canvas", async ({ page }) => {
  await openLibrary(page);
  await page.getByRole("gridcell").first().click();
  await page.keyboard.press("Enter");
  await expect(page.locator("#tab-edit")).toHaveAttribute("aria-selected", "true");
  const embedded = page.locator(".embedded-crossfade img");
  await expect(embedded).toBeVisible();
  await page.evaluate(() => window.developMock.frame("first", 30, false));
  await expect.poll(() => page.evaluate(() => window.developMock.consumed)).toEqual([["first", 1]]);
  await expect(embedded).toBeVisible();
  await page.evaluate(() => window.developMock.frame("first", 80, true));
  await expect(embedded).toHaveCount(0);
  await expect.poll(() => colour(page)).toBe(80);
  await expect.poll(() => page.evaluate(() => window.developMock.viewport)).toContain("settled");

  const exposure = page.locator('[data-panel="edit.basic"] [role="slider"][data-help-key="edit.basic.exposure"]');
  await expect(exposure).toBeVisible();
  const track = (await exposure.boundingBox())!;
  await page.mouse.move(track.x + track.width / 2, track.y + track.height / 2);
  await page.mouse.down();
  await page.mouse.move(track.x + track.width * 0.7, track.y + track.height / 2);
  await page.mouse.up();
  await expect.poll(() => colour(page)).toBeGreaterThan(80); // colour encodes the new paramsVersion
  await expect.poll(() => page.evaluate(() => window.developMock.consumed)).toEqual([["first", 1], ["first", 2], ["first", 3]]);
});

// TC-E2E-VIEW-006
test("double-click opens Develop and switching quickly discards the previous sessions' frames", async ({ page }) => {
  await openLibrary(page);
  await page.getByRole("gridcell").first().dblclick();
  await expect(strip(page).getByRole("button", { name: "first.DNG" })).toHaveAttribute("aria-current", "true");
  await expect.poll(() => page.evaluate(() => window.developMock.opened)).toContain("first");
  await page.evaluate(() => window.developMock.frame("first", 80, true));
  await expect.poll(() => colour(page)).toBe(80);

  await strip(page).getByRole("button", { name: "slow.DNG" }).click();
  await expect.poll(() => page.evaluate(() => window.developMock.opened)).toContain("slow");
  await strip(page).getByRole("button", { name: "last.DNG" }).click();
  await page.evaluate(() => {
    window.developMock.frame("slow", 200, true);
    window.developMock.finishOpen("slow");
  });
  await expect.poll(() => page.evaluate(() => window.developMock.opened)).toEqual(["first", "slow", "last"]);
  await page.evaluate(() => {
    window.developMock.frame("last", 120, true);
    window.developMock.frame("first", 220, true);
  });
  await expect.poll(() => colour(page)).toBe(120);
  const { closed, presented } = await page.evaluate(() => window.developMock);
  expect(closed).toEqual(["first", "slow"]);
  expect(presented).not.toContain(200);
  expect(presented).not.toContain(220);
});

// TC-E2E-VIEW-008
test("WB eyedropper and HSL TAT map canvas pointers through L0 coordinates", async ({ page }) => {
  await openLibrary(page);
  await page.getByRole("gridcell").first().dblclick();
  await expect.poll(() => page.evaluate(() => window.developMock.opened)).toContain("first");
  await page.evaluate(() => window.developMock.frame("first", 80, true));
  await expect.poll(() => colour(page)).toBe(80);

  await page.locator('button[data-help-key="edit.wb.picker"]').click();
  const overlay = page.locator("#module-edit canvas.tools");
  const box = (await overlay.boundingBox())!;
  const cx = box.x + box.width / 2;
  const cy = box.y + box.height / 2;
  await page.mouse.click(cx, cy);
  await expect.poll(() => page.evaluate(() => window.developMock.wbPicks.length)).toBe(1);
  const { samples, wbPicks } = await page.evaluate(() => window.developMock);
  expect(samples[0][0]).toBeCloseTo(32, 0);
  expect(samples[0][1]).toBeCloseTo(24, 0);
  expect(wbPicks[0][0]).toBeCloseTo(32, 0);
  expect(wbPicks[0][1]).toBeCloseTo(24, 0);

  await page.locator('button[data-help-key="edit.hsl.tat"]').click();
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.mouse.move(cx, cy - 20);
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.developMock.tatSteps.length)).toBeGreaterThan(0);
  const { samples: afterTat, tatSteps } = await page.evaluate(() => window.developMock);
  expect(afterTat[1][0]).toBeCloseTo(32, 0);
  expect(afterTat[1][1]).toBeCloseTo(24, 0);
  expect(tatSteps.reduce((sum, step) => sum + step, 0)).toBeGreaterThan(0);
});

// TC-E2E-VIEW-007
test("an early decode failure is localized and the filmstrip remains usable", async ({ page }) => {
  await openLibrary(page);
  await page.getByRole("gridcell").last().dblclick();
  await expect(page.getByRole("alert")).toContainText(vi.common.error.decode_corrupt);
  await expect(page.locator("#module-edit canvas")).toHaveCount(0);
  await strip(page).getByRole("button", { name: "first.DNG" }).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => window.developMock.closed)).toEqual(["broken"]);
});
