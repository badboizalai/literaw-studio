import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: "vi" | "en") =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

async function openFeatures(page: Page, locale: "vi" | "en") {
  await page.route("**/preview/**", (route) => route.fulfill({ status: 404 }));
  await page.addInitScript(({ catalog, locale }) => {
    type Layer = {
      id?: string; type: string; params: Record<string, number>;
      faceRef: { faceId: string; bboxNorm: number[] }; enabled?: boolean; opacity?: number;
    };
    const bbox = { x: 0.1, y: 0.1, w: 0.4, h: 0.4 };
    const face = { faceId: "f000000000000001", bbox, quality: {}, landmarksCount: 0 };
    const faces = [face, { ...face, faceId: "f000000000000002", bbox: { ...bbox, x: 0.55 } }];
    let layers: Array<Layer & { face_ref: Layer["faceRef"] }> = [];
    let version = 0;
    let next = 0;
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const preview = { embeddedJpegUrl: "literaw://preview/first/256" };
    const params = () => ({ params: { retouch: { layers } }, paramsVersion: version, sourceKind: "raw" });
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: (fn: (value: unknown) => void) => { callbacks.set(++next, fn); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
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
              Object.assign(window, { deliverFeatureFrame: () => {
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
            case "ret_analyze_faces": return { faces, rejectedCount: 0, fromCache: true };
            case "ret_layer_upsert": {
              const layer = args.layer as Layer;
              const id = layer.id ?? `${layer.faceRef.faceId}-${layer.type}`;
              layers = [...layers.filter((old) => old.id !== id), { ...layer, id, face_ref: layer.faceRef }];
              return { layerId: id, paramsVersion: ++version, metrics: [], scaleFallback: false, featureNotices: [] };
            }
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
  await page.waitForFunction(() => "deliverFeatureFrame" in window);
  await page.keyboard.press("Control+Alt+Digit3");
  await page.evaluate(() => (window as Window & { deliverFeatureFrame(): void }).deliverFeatureFrame());
  const panel = page.locator('[data-panel="retouch.skin"]');
  await panel.locator('button[data-help-key="retouch.face.analyze"]').first().click();
  const faces = panel.locator('button[data-help-key="retouch.face.face_picker"]');
  await faces.first().click();
  return { panel, faces };
}

// TC-E2E-FEAT-002
for (const locale of ["vi", "en"] as const) {
  test(`feature sliders expose localized names and values and edit from the keyboard (${locale})`, async ({ page }) => {
    const { panel, faces } = await openFeatures(page, locale);
    const labels = load(locale).retouch.face;
    const saturation = panel.getByRole("slider", { name: labels.lips_saturation.label });
    const hue = panel.getByRole("slider", { name: labels.lips_hue.label });
    await saturation.focus();
    await page.keyboard.press("ArrowLeft");
    await expect(saturation).toHaveValue("-1");
    await page.keyboard.press("Tab");
    await expect(hue).toBeFocused();
    await page.keyboard.press("Shift+ArrowRight");
    await expect(hue).toHaveValue("10");
    await expect(hue).toHaveAttribute("aria-valuetext", "10");

    await faces.nth(1).click();
    await expect(saturation).toHaveValue("0");
    await expect(hue).toHaveValue("0");
    await faces.first().click();
    await expect(saturation).toHaveValue("-1");
    await expect(hue).toHaveValue("10");
  });
}
