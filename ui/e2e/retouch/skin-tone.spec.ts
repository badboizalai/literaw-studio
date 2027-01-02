import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: string) =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Call { cmd: string; args: Record<string, unknown> }
declare global {
  interface Window { skinToneMock: { calls: Call[]; frame(): void; history(): number } }
}

async function openSkinTone(page: Page, locale: string, initialLayers: unknown[] = []) {
  await page.route(/\/(thumb|preview)\//, (route) => route.fulfill({
    contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
  }));
  await page.addInitScript(({ catalog, locale, initialLayers }) => {
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const calls: Call[] = [];
    const emit = (event: string, payload: unknown) => {
      for (const [id, entry] of listeners) if (entry.event === event) callbacks.get(entry.handler)?.({ id, payload });
    };
    const face = {
      faceId: "f000000000000001", bbox: { x: 0.1, y: 0.1, w: 0.5, h: 0.5 },
      quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
      landmarksCount: 0, confidence: 0.98, sizeClass: "large",
    };
    type Layer = { id: string; type: string; params: unknown; auto?: boolean; face_ref?: unknown; opacity?: number; enabled?: boolean };
    let next = 0, handler = 0, gen = 0, version = 0;
    let layers = structuredClone(initialLayers) as Layer[];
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
    window.skinToneMock = {
      calls,
      history: () => undo.length,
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
            case "settings_set": return {
              locale, theme: "dark", ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
              tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
            };
            case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
            case "app_crash_list": return [];
            case "onboarding_get_state": return { setupVersion: 1 };
            case "lib_pick_folder": return { folderId: "folder", path: "/photos" };
            case "lib_list_images": return { items: [{ imageId: "first", filename: "first.DNG", kind: "raw", w: 64, h: 48, rating: 0 }], total: 1 };
            case "dev_open_image": {
              const channel = args.channel as string | { toJSON(): string };
              handler = Number((typeof channel === "string" ? channel : channel.toJSON()).split("__CHANNEL__:")[1]);
              return {
                sessionId: "s", params: params(), paramsVersion: version, sourceKind: "raw", readonly: false,
                meta: { width: 64, height: 48 }, previewInit: { embeddedJpegUrl: "literaw://preview/first/256" },
              };
            }
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return { params: params(), paramsVersion: version, sourceKind: "raw" };
            case "ret_analyze_faces": return { faces: [face], rejectedCount: 0, fromCache: true, ms: null };
            case "ret_layer_upsert": {
              const input = args.layer as { id?: string; type: string; params: unknown; faceRef?: unknown; opacity?: number; enabled?: boolean };
              const id = input.id ?? input.type;
              const old = layers.find((layer) => layer.id === id);
              replace([...layers.filter((layer) => layer.id !== id), {
                ...old, id, type: input.type, params: input.params, face_ref: input.faceRef, opacity: input.opacity, enabled: input.enabled,
              }]);
              return {
                layerId: id, paramsVersion: version, metrics: [], scaleFallback: false,
                featureNotices: [], liquifyNotices: [], toneNotices: [{ faceId: face.faceId, reason: "body_mask_unavailable" }],
              };
            }
            case "dev_undo":
              layers = undo.pop() ?? layers;
              changed("undo");
              return {
                labelKey: "common.history.retouch_apply", paramsVersion: version, params: params(),
                changedPaths: ["/retouch/layers"], canUndo: !!undo.length, canRedo: true,
              };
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
  }, { catalog, locale, initialLayers });
  await page.goto("/");
  await page.locator("[data-open-folder]").click();
  await page.getByRole("gridcell").first().dblclick();
  await expect.poll(() => page.evaluate(() => window.skinToneMock.calls.some((c) => c.cmd === "dev_open_image"))).toBe(true);
  await page.keyboard.press("Control+Alt+Digit3");
  await page.evaluate(() => window.skinToneMock.frame());
  const panel = page.locator('[data-panel="retouch.skin"]');
  await expect(panel).toBeVisible();
  await panel.locator('button[data-help-key="retouch.face.analyze"]').first().click();
  await panel.locator('button[data-help-key="retouch.face.face_picker"]').click();
  return panel;
}

// TC-E2E-SKIN-071
for (const locale of ["vi", "en"]) {
  test(`skin color controls are keyboard accessible, neutral, and hide unreleased presets (${locale})`, async ({ page }) => {
    const messages = load(locale);
    const skin = messages.retouch.skin;
    const panel = await openSkinTone(page, locale);

    const group = panel.getByRole("radiogroup", { name: skin.tone_preset.label });
    await expect(group.getByRole("radio")).toHaveCount(1);
    await expect(group.getByRole("radio", { name: skin.tone_keep.label })).toBeChecked();

    const evenAmount = panel.getByRole("slider", { name: skin.even_amount.label });
    await evenAmount.focus();
    await page.keyboard.press("Shift+ArrowRight");
    await expect(evenAmount).toHaveValue("10");

    await page.keyboard.press("Control+z");
    await expect(evenAmount).toHaveValue("0");

    const toneKeys = [
      "even_tone", "even_amount", "even_keep_flush", "even_body_match",
      "redness", "redness_amount", "redness_keep_flush",
      "tone_preset", "tone_keep", "cool_white", "warm_white", "tone_cream", "tone_honey", "tone_amount", "tone_apply_to",
    ];
    for (const key of toneKeys) {
      const leaf = skin[key];
      expect(Object.keys(leaf).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
      expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
      expect(leaf.guide_anchor).toMatch(/^06-retouch-da#(deu-mau-da|khu-do|tong-da)$/);
      expect(`${leaf.label} ${leaf.tooltip_short} ${leaf.tooltip_long}`).not.toMatch(/chuẩn|đẹp hơn|da xấu|douyin/i);
    }
  });
}

// TC-E2E-SKIN-071
test("saved unreleased preset stays editable by keyboard and shows body-mask fallback info", async ({ page }) => {
  const messages = load("en");
  const panel = await openSkinTone(page, "en", [{
    id: "tone", type: "skin_tone",
    face_ref: { faceId: "f000000000000001", bboxNorm: [0.1, 0.1, 0.5, 0.5] },
    params: { preset: "warm_white", amount: 40, apply_to: "all_skin" },
  }]);
  const group = panel.getByRole("radiogroup", { name: messages.retouch.skin.tone_preset.label });
  await expect(group.getByRole("radio")).toHaveCount(1);
  await expect(group.getByRole("radio", { name: messages.retouch.skin.tone_keep.label })).not.toBeChecked();
  await expect(panel.getByText(messages.retouch.skin.warm_white.label)).toBeVisible();

  const amount = panel.getByRole("slider", { name: messages.retouch.skin.tone_amount.label, exact: true });
  await amount.focus();
  await page.keyboard.press("Shift+ArrowRight");
  await expect(amount).toHaveValue("50");
  await expect(panel.getByText(messages.common.retouch.info_body_mask_unavailable)).toBeVisible();
});
