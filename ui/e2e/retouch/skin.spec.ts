import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: string) =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Call { cmd: string; args: Record<string, unknown> }
declare global {
  interface Window { skinMock: { calls: Call[]; frame(): void; history(): number; version(): number } }
}

async function openSkin(page: Page, locale: string) {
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
    const face = { faceId: "f000000000000001", bbox: { x: 0.1, y: 0.1, w: 0.5, h: 0.5 }, quality: {}, landmarksCount: 0 };
    type Layer = { id: string; type: string; params: unknown; auto?: boolean; face_ref?: unknown; ai?: unknown };
    const auto: Layer = { id: "skin", type: "skin_smooth", auto: true,
      face_ref: { faceId: face.faceId, bboxNorm: [0.1, 0.1, 0.5, 0.5] },
      ai: { task: "face_parts", classes: ["face_skin"], model: "fixture@1", capability: "cpu" },
      params: { mode: "highpass", amount: 35, texture: 70 } };
    let next = 0, handler = 0, gen = 0, version = 0;
    let layers = [auto];
    const undo: Layer[][] = [];
    const params = () => ({ retouch: { layers } });
    const changed = (source: "ui" | "undo") => {
      ++version;
      emit("dev://params-changed", { sessionId: "s", version, source, paths: ["/retouch/layers"] });
      emit("dev://history-changed", { sessionId: "s", head: undo.length, count: undo.length, canUndo: !!undo.length, canRedo: false });
    };
    const replace = (value: Layer[]) => {
      undo.push(layers);
      layers = value;
      changed("ui");
    };
    window.skinMock = { calls, history: () => undo.length, version: () => version, frame: () => {
      const w = 16, h = 12;
      const buffer = new ArrayBuffer(32 + w * h * 4);
      const header = new DataView(buffer);
      [0x4c525046, w, h, w * 4].forEach((v, i) => header.setUint32(i * 4, v, true));
      header.setUint16(16, 1, true);
      header.setUint16(18, 1, true);
      header.setUint32(20, ++gen, true);
      emit("dev://preview-frame", { sessionId: "s", gen, w, h, version, level: 2, final: true, variant: "after" });
      callbacks.get(handler)?.({ index: gen - 1, message: buffer });
    } };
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
            case "ret_layer_upsert": {
              const input = args.layer as { id?: string; type: string; params: unknown; faceRef?: unknown; ai?: unknown };
              const id = input.id ?? "manual";
              const old = layers.find((layer) => layer.id === id);
              replace([...layers.filter((layer) => layer.id !== id), {
                ...old, id, type: input.type, params: input.params, face_ref: input.faceRef, ai: input.ai,
              }]);
              return { layerId: id, paramsVersion: version, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [] };
            }
            case "dev_undo":
              layers = undo.pop() ?? layers;
              changed("undo");
              return { labelKey: "common.history.retouch_apply", paramsVersion: version, params: params(),
                changedPaths: ["/retouch/layers"], canUndo: !!undo.length, canRedo: true };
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
  await expect.poll(() => page.evaluate(() => window.skinMock.calls.some((c) => c.cmd === "dev_open_image"))).toBe(true);
  await page.keyboard.press("Control+Alt+Digit3");
  await page.evaluate(() => window.skinMock.frame());
  const panel = page.locator('[data-panel="retouch.skin"]');
  await expect(panel).toBeVisible();
  return panel;
}

const sent = (page: Page, cmd: string) =>
  page.evaluate((cmd) => window.skinMock.calls.filter((call) => call.cmd === cmd).map((call) => call.args), cmd);

// TC-E2E-SKIN-002
for (const locale of ["vi", "en"]) {
  test(`skin controls have four-field help and work from the keyboard (${locale})`, async ({ page }) => {
    const messages = load(locale);
    const panel = await openSkin(page, locale);
    const mode = panel.getByRole("combobox", { name: messages.retouch.skin.smooth_mode.label });
    const amount = panel.getByRole("slider", { name: messages.retouch.skin.smooth_amount.label });
    await mode.focus();
    await page.keyboard.press("Tab");
    await expect(amount).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(amount).toHaveValue("36");
    await page.keyboard.press("Shift+ArrowRight");
    await expect(amount).toHaveValue("46");
    for (const control of await panel.locator('[data-help-key^="retouch.skin."]').all()) {
      await expect(control).toHaveAccessibleName(/\S/);
      const key = (await control.getAttribute("data-help-key"))!.split(".").at(-1)!;
      const leaf = messages.retouch.skin[key];
      expect(Object.keys(leaf).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
      expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
    }
  });
}

// TC-E2E-DB-001
test("two pointer strokes each make one undoable edit", async ({ page }) => {
  const panel = await openSkin(page, "vi");
  await panel.locator('button[data-help-key="retouch.face.analyze"]').first().click();
  await panel.locator('button[data-help-key="retouch.face.face_picker"]').click();
  const tool = page.locator("#module-retouch canvas.tools");
  const box = (await tool.boundingBox())!;
  for (const [key, dy] of [["dodge", -20], ["burn", 20]] as const) {
    await panel.locator(`button[data-help-key="retouch.skin.dnb_manual_${key}"]`).click();
    const y = box.y + box.height / 2 + dy;
    await page.mouse.move(box.x + box.width / 2 - 20, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + 20, y, { steps: 4 });
    await page.mouse.up();
    await expect.poll(() => page.evaluate(() => window.skinMock.history())).toBe(key === "dodge" ? 1 : 2);
  }
  expect(await sent(page, "ret_layer_upsert")).toEqual([
    expect.objectContaining({ layer: expect.objectContaining({ type: "dnb_manual",
      faceRef: { faceId: "f000000000000001", bboxNorm: [0.1, 0.1, 0.5, 0.5] }, params: {
      skin_only: true, strokes: [expect.objectContaining({ sign: "dodge", flow_pct: 2, pts: expect.stringMatching(/^lrs1:/) })],
    } }) }),
    expect.objectContaining({ layer: expect.objectContaining({ id: "manual", params: {
      skin_only: true, strokes: [expect.objectContaining({ sign: "dodge" }), expect.objectContaining({ sign: "burn" })],
    } }) }),
  ]);
  await page.keyboard.press("Control+z");
  await expect.poll(() => page.evaluate(() => window.skinMock.history())).toBe(1);
  await page.keyboard.press("Control+z");
  await expect.poll(() => page.evaluate(() => window.skinMock.history())).toBe(0);
});

// TC-E2E-DB-002
test("the same keyboard control turns observation on and off with no History or version change", async ({ page }) => {
  const panel = await openSkin(page, "en");
  const compare = panel.locator('button[data-help-key="retouch.skin.compare"]');
  await compare.click();
  await expect(compare).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => sent(page, "dev_compare_set")).toContainEqual({ sessionId: "s", mode: "show", base: "pre_retouch" });
  await compare.click();
  const toggle = panel.locator('button[data-help-key="retouch.skin.obs_view"]');
  await toggle.focus();
  await page.keyboard.press("Space");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Space");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  expect(await sent(page, "ret_set_overlay")).toEqual([
    { sessionId: "s", overlay: "dnb_observe" }, { sessionId: "s", overlay: "none" },
  ]);
  expect(await page.evaluate(() => [window.skinMock.history(), window.skinMock.version()])).toEqual([0, 0]);
});
