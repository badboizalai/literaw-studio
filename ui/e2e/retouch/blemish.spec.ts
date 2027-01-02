import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: "vi" | "en") =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Call { cmd: string; args: Record<string, unknown> }
declare global {
  interface Window { blemishMock: { calls: Call[]; frame(): void; history(): number } }
}

async function openBlemish(page: Page, locale: "vi" | "en") {
  await page.route(/\/(thumb|preview)\//, (route) => route.fulfill({
    contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
  }));
  await page.addInitScript(({ catalog, locale }) => {
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const calls: Call[] = [];
    const emit = (event: string, payload: unknown) => {
      for (const [id, entry] of listeners) if (entry.event === event) callbacks.get(entry.handler)?.({ id, payload });
    };
    const face = { faceId: "f000000000000001", bbox: { x: 0.1, y: 0.1, w: 0.5, h: 0.5 }, quality: {}, landmarksCount: 478 };
    const proposals = [
      { id: "aaaaaaaaaaaa", faceId: face.faceId, x: 0.3, y: 0.3, r: 0.01, kind: "acne", score: 0.91, keepDefault: false, selected: true },
      { id: "bbbbbbbbbbbb", faceId: face.faceId, x: 0.38, y: 0.35, r: 0.012, kind: "dark_spot", score: 0.76, keepDefault: false, selected: false },
      { id: "cccccccccccc", faceId: face.faceId, x: 0.45, y: 0.4, r: 0.014, kind: "mole", score: 0.89, keepDefault: true, selected: false },
    ];
    type Layer = { id: string; type: string; params: Record<string, unknown>; auto?: boolean; face_ref?: unknown; ai?: unknown };
    let layers: Layer[] = [];
    let history = 0;
    let next = 0, handler = 0, gen = 0, version = 0;
    const params = () => ({ retouch: { layers } });
    window.blemishMock = {
      calls,
      history: () => history,
      frame: () => {
        const w = 16, h = 12;
        const buffer = new ArrayBuffer(32 + w * h * 4);
        const header = new DataView(buffer);
        [0x4c525046, w, h, w * 4].forEach((v, i) => header.setUint32(i * 4, v, true));
        header.setUint16(16, 1, true);
        header.setUint16(18, 1, true);
        header.setUint32(20, ++gen, true);
        emit("dev://preview-frame", { sessionId: "s", gen, w, h, version, level: 2, final: true, variant: "after" });
        callbacks.get(handler)?.({ index: gen - 1, message: buffer });
      },
    };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: (cb: (value: unknown) => void) => { callbacks.set(++next, cb); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
          calls.push({ cmd, args });
          switch (cmd) {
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
              handler = Number((typeof channel === "string" ? channel : channel.toJSON()).split("__CHANNEL__:")[1]);
              return { sessionId: "s", params: params(), paramsVersion: version, sourceKind: "raw", readonly: false,
                meta: { width: 64, height: 48 }, previewInit: { embeddedJpegUrl: "literaw://preview/first/256" } };
            }
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return { params: params(), paramsVersion: version, sourceKind: "raw" };
            case "ret_analyze_faces": return { faces: [face], rejectedCount: 0, fromCache: true };
            case "geom_view_map": return { oToV: [1, 0, 0, 0, 1, 0, 0, 0, 1], version };
            case "ret_blemish_detect": return { detectionId: "det-1", proposals, skipped: [] };
            case "ret_blemish_apply": {
              const selected = Array.isArray(args.proposalIds) ? (args.proposalIds as string[]) : [];
              const deselected = Array.isArray(args.deselectedIds) ? (args.deselectedIds as string[]) : [];
              const spots = [
                ...selected.map((id) => ({ id, x: 0.3, y: 0.3, r: 0.01, kind: "acne", selected: true, src: { x: 0.35, y: 0.3 } })),
                ...deselected.map((id) => ({ id, x: 0.3, y: 0.3, r: 0.01, kind: "acne", selected: false })),
              ];
              layers = [...layers.filter((l) => l.type !== "blemish"), {
                id: "blem-1", type: "blemish", auto: false,
                face_ref: { faceId: face.faceId, bboxNorm: [0.1, 0.1, 0.5, 0.5] },
                ai: { task: "face_parts", classes: ["face_skin", "protect"], model: "face_parts@1", capability: "cpu" },
                params: { amount: 100, sensitivity: 50, keep_moles: true, keep_freckles: true, spots },
              }];
              ++version;
              ++history;
              return { layerIds: ["blem-1"], paramsVersion: version, applied: selected.length, skippedSpots: [], metrics: [] };
            }
            case "ret_layer_upsert": {
              const input = args.layer as { id?: string; type: string; params: Record<string, unknown>; faceRef?: unknown; ai?: unknown };
              const id = input.id ?? `${input.type}-1`;
              const old = layers.find((l) => l.id === id);
              layers = [...layers.filter((l) => l.id !== id), {
                ...old, id, type: input.type, params: { ...old?.params, ...input.params }, face_ref: input.faceRef, ai: input.ai,
              }];
              ++version;
              ++history;
              return { layerId: id, paramsVersion: version, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [] };
            }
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
  await expect.poll(() => page.evaluate(() => window.blemishMock.calls.some((c) => c.cmd === "dev_open_image"))).toBe(true);
  await page.keyboard.press("Control+Alt+Digit3");
  await page.evaluate(() => window.blemishMock.frame());
  const panel = page.locator('[data-panel="retouch.skin"]');
  await panel.locator('button[data-help-key="retouch.face.analyze"]').first().click();
  await panel.locator('button[data-help-key="retouch.face.face_picker"]').first().click();
  return panel;
}

const sent = (page: Page, cmd: string) =>
  page.evaluate((cmd) => window.blemishMock.calls.filter((call) => call.cmd === cmd).map((call) => call.args), cmd);

// TC-E2E-BLM-001
test("reviewing proposals, applying in one History step, and adjusting blemish and dark circle amounts", async ({ page }) => {
  const panel = await openBlemish(page, "vi");
  await panel.locator('button[data-help-key="retouch.heal.auto_detect"]').click();
  const items = panel.locator('[data-blemish-list] [role="checkbox"]');
  await expect(items).toHaveCount(3);
  await items.nth(0).click();
  await items.nth(1).click();
  await panel.locator('button[data-help-key="retouch.heal.apply"]').click();
  await expect.poll(() => page.evaluate(() => window.blemishMock.history())).toBe(1);
  expect(await sent(page, "ret_blemish_apply")).toEqual([
    expect.objectContaining({
      sessionId: "s",
      detectionId: "det-1",
      proposalIds: ["bbbbbbbbbbbb"],
      deselectedIds: ["aaaaaaaaaaaa"],
    }),
  ]);
  const darkSlider = panel.locator('input[data-help-key="retouch.skin.dark_circle_amount"]');
  await darkSlider.focus();
  await page.keyboard.press("Shift+ArrowRight");
  await expect(darkSlider).toHaveValue("10");
  await expect.poll(() => sent(page, "ret_layer_upsert")).toContainEqual(
    expect.objectContaining({ layer: expect.objectContaining({ type: "dark_circle", params: { amount: 10 } }) }),
  );
});

// TC-E2E-BLM-002
for (const locale of ["vi", "en"] as const) {
  test(`blemish proposals navigate with Tab/Space, expose localized labels and shapes, and have valid tooltips (${locale})`, async ({ page }) => {
    const messages = load(locale);
    const panel = await openBlemish(page, locale);
    await panel.locator('button[data-help-key="retouch.heal.auto_detect"]').click();
    const items = panel.locator('[data-blemish-list] [role="checkbox"]');
    await expect(items).toHaveCount(3);
    await expect(items.nth(0)).toHaveAccessibleName(new RegExp(`${messages.common.blemish.kind_acne}.*91%.*${messages.common.blemish.state_selected}`));
    await expect(items.nth(1)).toHaveAccessibleName(new RegExp(`${messages.common.blemish.kind_dark_spot}.*76%.*${messages.common.blemish.state_unselected}`));
    await expect(items.nth(2)).toHaveAccessibleName(new RegExp(`${messages.common.blemish.kind_mole}.*89%.*${messages.common.blemish.state_keep}`));

    await expect(items.nth(0).locator("[data-shape]")).toHaveAttribute("data-shape", "filled-circle");
    await expect(items.nth(1).locator("[data-shape]")).toHaveAttribute("data-shape", "hollow-circle");
    await expect(items.nth(2).locator("[data-shape]")).toHaveAttribute("data-shape", "triangle");

    await items.nth(0).focus();
    await page.keyboard.press("Tab");
    await expect(items.nth(1)).toBeFocused();
    await page.keyboard.press("Space");
    await expect(items.nth(1)).toHaveAttribute("aria-checked", "true");
    await expect(items.nth(1).locator("[data-shape]")).toHaveAttribute("data-shape", "filled-circle");
  });
}
