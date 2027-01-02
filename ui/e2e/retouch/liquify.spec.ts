// The Tauri backend is mocked: this checks the shell wiring, not pixels, warp or frame rate.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: "vi" | "en") =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

async function openLiquify(page: Page, locale: "vi" | "en") {
  await page.route("**/preview/**", (route) => route.fulfill({ status: 404 }));
  await page.addInitScript(({ catalog, locale }) => {
    const face = { faceId: "f000000000000001", bbox: { x: 0.1, y: 0.1, w: 0.4, h: 0.4 }, quality: {}, landmarksCount: 478 };
    let layers: Array<{ id: string; face_ref?: unknown }> = [];
    let version = 0;
    let next = 0;
    const calls: string[] = [];
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const preview = { embeddedJpegUrl: "literaw://preview/first/256" };
    const params = () => ({ params: { retouch: { layers } }, paramsVersion: version, sourceKind: "raw" });
    Object.assign(window, {
      liquifyCalls: calls,
      __TAURI_INTERNALS__: {
        transformCallback: (fn: (value: unknown) => void) => { callbacks.set(++next, fn); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          if (command.startsWith("ret_liquify") || command === "ret_layer_upsert") calls.push(command);
          switch (command) {
            case "settings_get":
            case "settings_set": return { locale, theme: "dark", ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
              tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" } };
            case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
            case "app_crash_list": return [];
            case "onboarding_get_state": return { setupVersion: 1 };
            case "lib_pick_folder": return { folderId: "folder", path: "/photos" };
            case "lib_list_images": return { items: [{ imageId: "first", filename: "first.DNG", kind: "raw", w: 64, h: 48, rating: 0 }], total: 1 };
            case "dev_open_image": {
              const channel = args.channel as string | { toJSON(): string };
              const handler = Number((typeof channel === "string" ? channel : channel.toJSON()).split("__CHANNEL__:")[1]);
              Object.assign(window, { deliverFrame: () => {
                const w = 16, h = 12;
                const buffer = new ArrayBuffer(32 + w * h * 4);
                const header = new DataView(buffer);
                [0x4c525046, w, h, w * 4].forEach((value, i) => header.setUint32(i * 4, value, true));
                header.setUint16(16, 1, true);
                header.setUint16(18, 1, true);
                header.setUint32(20, 1, true);
                for (const [id, listener] of listeners) {
                  if (listener.event === "dev://preview-frame") callbacks.get(listener.handler)?.({
                    id, payload: { sessionId: "s", gen: 1, w, h, version, level: 2, final: true, variant: "after" },
                  });
                }
                callbacks.get(handler)?.({ index: 0, message: buffer });
              } });
              return { ...params(), sessionId: "s", readonly: false, meta: { width: 64, height: 48 }, previewInit: preview };
            }
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return params();
            case "ret_analyze_faces": return { faces: [face], rejectedCount: 0, fromCache: true };
            case "ret_layer_upsert": {
              const layer = args.layer as { faceRef: unknown };
              layers = [{ ...layer, id: "liq", face_ref: layer.faceRef }];
              return { layerId: "liq", paramsVersion: ++version, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [] };
            }
            case "ret_get_metrics": return { metrics: [], features: [], liquifyNotices: [],
              liquify: [{ faceId: face.faceId, lambdaEff: 0.5, limited: ["fold"] }] };
            case "ret_liquify_overlay": return { faceId: face.faceId, controlPoints: [[0.3, 0.3]], ellipsePoints: [[0.1, 0.1], [0.5, 0.1], [0.5, 0.5]] };
            case "ret_liquify_brush_begin": return { strokeId: "s/1" };
            case "ret_liquify_brush_append": return { foldLimited: false, clamped: false };
            case "ret_liquify_brush_end": return { layerId: "manual", paramsVersion: ++version, sizeWarning: false };
            case "geom_view_map": return { oToV: [1, 0, 0, 0, 1, 0, 0, 0, 1], version };
            case "heal_list": return { ops: [], paramsVersion: version };
            case "dev_list_profiles":
            case "look_list":
            case "preset_list": return [];
            case "plugin:event|listen":
              listeners.set(++next, { event: String(args.event), handler: Number(args.handler) });
              return next;
            case "plugin:event|unlisten": listeners.delete(Number(args.eventId)); return null;
            default: return null;
          }
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, { catalog, locale });
  await page.goto("/");
  await page.locator("[data-open-folder]").click();
  await page.getByRole("gridcell").first().dblclick();
  await page.waitForFunction(() => "deliverFrame" in window);
  await page.keyboard.press("Control+Alt+Digit3");
  await page.evaluate(() => (window as Window & { deliverFrame(): void }).deliverFrame());
  const panel = page.locator('[data-panel="retouch.skin"]');
  await panel.locator('button[data-help-key="retouch.face.analyze"]').first().click();
  await panel.locator('button[data-help-key="retouch.face.face_picker"]').first().click();
  return panel;
}

const calls = (page: Page) => page.evaluate(() => (window as Window & { liquifyCalls?: string[] }).liquifyCalls ?? []);

// TC-E2E-LIQ-006
for (const locale of ["vi", "en"] as const) {
  test(`liquify sliders have localized names, keyboard steps and a text limited state (${locale})`, async ({ page }) => {
    const panel = await openLiquify(page, locale);
    const messages = load(locale);
    const slider = panel.getByRole("slider", { name: messages.retouch.liquify.face_width.label });
    await slider.focus();
    await page.keyboard.press("Shift+ArrowLeft");
    await expect(slider).toHaveValue("-10");
    await expect(slider).toHaveAttribute("aria-valuetext", /-5/);
    await expect(panel.getByText(messages.common.liquify.limited_fold)).toBeVisible();
    await expect(panel.getByRole("slider", { name: messages.retouch.liquify.forehead.label })).toHaveCount(0);
  });
}

// TC-E2E-LIQ-003 / TC-E2E-LIQ-004
test("each brush drag is one stroke and the overlay toggles without writing params", async ({ page }) => {
  const panel = await openLiquify(page, "vi");
  const liquify = load("vi").retouch.liquify;
  await page.keyboard.press("Shift+KeyL");
  await expect(panel.getByText(load("vi").common.liquify.overlay_on)).toBeVisible();
  await expect.poll(() => calls(page)).toContain("ret_liquify_overlay");
  expect(await calls(page)).not.toContain("ret_layer_upsert");

  await page.keyboard.press("KeyL");
  await expect(panel.getByRole("button", { name: liquify.push_brush.label })).toHaveAttribute("aria-pressed", "true");
  const box = (await page.locator("canvas.tools").boundingBox())!;
  for (let stroke = 1; stroke <= 2; stroke++) {
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + 2, box.y + box.height / 2);
    await page.mouse.up();
    await expect.poll(async () => (await calls(page)).filter((c) => c === "ret_liquify_brush_end").length).toBe(stroke);
  }
  expect((await calls(page)).filter((c) => c === "ret_liquify_brush_begin")).toHaveLength(2);
});
