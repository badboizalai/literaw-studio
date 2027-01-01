// H/C/R, keyboard and pointer handles, Before = pre_retouch and undo against a stand-in core.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const load = (locale: string) =>
  JSON.parse(readFileSync(new URL(`../../../locales/${locale}.json`, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(new URL("../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Call { cmd: string; args: Record<string, never> }
declare global {
  interface Window { healMock: { calls: Call[]; frame(): void; state(opId: string, state: string): void } }
}

async function openRetouch(page: Page, locale: string) {
  await page.route(/\/(thumb|preview)\//, (route) => route.fulfill({
    contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
  }));
  await page.addInitScript(({ catalog, locale }) => {
    type Op = { op: Record<string, unknown>; target: number[]; source: number[] | null; state: string };
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    const emit = (name: string, payload: unknown) => {
      for (const [id, entry] of listeners) if (entry.event === name) callbacks.get(entry.handler)?.({ id, payload });
    };
    let next = 0, handler = 0, index = 0, gen = 0, version = 0, made = 0;
    let ops: Op[] = [];
    const calls: Call[] = [];
    const frame = () => {
      const w = 16, h = 12;
      const buffer = new ArrayBuffer(32 + w * h * 4);
      const header = new DataView(buffer);
      [0x4c525046, w, h, w * 4].forEach((v, i) => header.setUint32(i * 4, v, true));
      header.setUint16(16, 1, true);
      header.setUint16(18, 1, true);
      header.setUint32(20, ++gen, true);
      emit("dev://preview-frame", { sessionId: "s", gen, w, h, version: 0, level: 2, final: true, variant: "after" });
      callbacks.get(handler)?.({ index: index++, message: buffer });
    };
    const changed = () => emit("dev://history-changed", { sessionId: "s", head: ++version, count: version, canUndo: true, canRedo: false });
    window.healMock = { calls, frame, state: (opId, state) =>
      emit("dev://heal-state", { sessionId: "s", opId, paramsVersion: version, gen: ++gen, state }) };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: (callback: (value: unknown) => void) => { callbacks.set(++next, callback); return next; },
        unregisterCallback: (id: number) => callbacks.delete(id),
        convertFileSrc: (path: string) => "/" + path,
        invoke: async (cmd: string, args: Record<string, never> = {}) => {
          calls.push({ cmd, args });
          const a = args as Record<string, never>;
          switch (cmd) {
            case "settings_get":
            case "settings_set": return { locale, theme: "dark", ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
              tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" } };
            case "onboarding_get_state": return { setupVersion: 1 };
            case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
            case "app_crash_list": return [];
            case "lib_pick_folder": return { folderId: "folder", path: "/photos" };
            case "lib_list_images": return { items: [{ imageId: "first", filename: "first.DNG", kind: "raw", w: 64, h: 48, rating: 0 }], total: 1 };
            case "dev_open_image": {
              const channel = a.channel as string | { toJSON(): string };
              handler = Number((typeof channel === "string" ? channel : channel.toJSON()).split("__CHANNEL__:")[1]);
              return { sessionId: "s", params: {}, paramsVersion: 0, sourceKind: "raw", readonly: false,
                meta: { width: 64, height: 48 }, previewInit: { embeddedJpegUrl: "literaw://preview/first/256" } };
            }
            case "dev_param_catalog": return catalog;
            case "dev_get_params": return { params: {}, paramsVersion: 0, sourceKind: "raw" };
            case "heal_list": return { ops, paramsVersion: version };
            case "heal_add": {
              const id = `op${++made}`;
              const manual = a.sourceViewPt as number[] | null;
              const view = a.viewPt as number[];
              ops = [...ops, { op: { id, mode: a.mode, feather: a.feather, opacity: a.opacity, enabled: true,
                shape: { kind: "spot", c: [0.5, 0.5], r: a.r } }, target: view,
                source: a.mode === "remove" ? null : manual ?? [view[0] - 8, view[1]], state: "settled" }];
              changed();
              return { opId: id, source: null, roi: { x: 0, y: 0, w: 1, h: 1 }, state: "computing", paramsVersion: version };
            }
            case "heal_stroke_begin": return { strokeId: "stroke" };
            case "heal_update": {
              const patch = a.patch as { viewPt?: number[]; sourceViewPt?: number[] };
              ops = ops.map((o) => o.op.id !== a.opId ? o
                : { ...o, target: patch.viewPt ?? o.target, source: patch.sourceViewPt ?? o.source });
              changed();
              return { roi: { x: 0, y: 0, w: 1, h: 1 }, state: "settled", paramsVersion: version };
            }
            case "heal_remove_op": ops = ops.filter((o) => o.op.id !== a.opId); changed(); return { paramsVersion: version };
            case "dev_undo": ops = ops.slice(0, -1); changed();
              return { labelKey: "common.history.retouch_apply", paramsVersion: version, params: {}, changedPaths: [], canUndo: true, canRedo: true };
            case "dev_list_profiles":
            case "look_list":
            case "preset_list": return [];
            case "plugin:event|listen": listeners.set(++next, { event: a.event, handler: a.handler }); return next;
            case "plugin:event|unlisten": listeners.delete(a.eventId); return null;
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
  await expect.poll(() => page.evaluate(() => window.healMock.calls.some((c) => c.cmd === "dev_open_image"))).toBe(true);
  await page.keyboard.press("Control+Alt+Digit3");
  await expect(page.locator("#tab-retouch")).toHaveAttribute("aria-selected", "true");
  await page.evaluate(() => window.healMock.frame());
  await expect(page.locator('[data-panel="retouch.heal"]')).toBeVisible();
}

const sent = (page: Page, cmd: string) =>
  page.evaluate((name) => window.healMock.calls.filter((c) => c.cmd === name).map((c) => c.args), cmd) as Promise<any[]>; // eslint-disable-line @typescript-eslint/no-explicit-any

// TC-E2E-HEAL-001
for (const locale of ["vi", "en"]) {
  test(`keyboard Heal/Clone/Remove, handles, before/after and undo (${locale})`, async ({ page }) => {
    const text = load(locale);
    await openRetouch(page, locale);
    const panel = page.locator('[data-panel="retouch.heal"]');
    const spot = panel.getByRole("button", { name: text.retouch.heal.spot.label });
    const overlay = page.locator("#module-retouch canvas.tools");

    await page.keyboard.press("h");
    await expect(spot).toHaveAttribute("aria-pressed", "true");
    await expect(overlay).toBeFocused();
    await page.keyboard.press("Enter");
    await expect.poll(() => sent(page, "heal_add")).toHaveLength(1);
    expect((await sent(page, "heal_add"))[0]).toMatchObject({ mode: "heal", viewPt: [32, 24], sourceViewPt: null });

    // Manual source from the keyboard, then a bigger brush.
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Alt+Enter");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("]");
    await page.keyboard.press("Enter");
    await expect.poll(() => sent(page, "heal_add")).toHaveLength(2);
    const second = (await sent(page, "heal_add"))[1];
    expect(second.sourceViewPt[0]).toBeGreaterThan(32);
    expect(second.r).toBeGreaterThan((await sent(page, "heal_add"))[0].r);

    await page.keyboard.press("c");
    await expect(panel.getByRole("button", { name: text.retouch.heal.clone.label })).toHaveAttribute("aria-pressed", "true");
    await page.keyboard.press("Enter");
    await page.keyboard.press("r");
    await page.keyboard.press("Enter");
    await expect.poll(() => sent(page, "heal_add")).toHaveLength(4);
    expect((await sent(page, "heal_add")).map((c) => c.mode)).toEqual(["heal", "heal", "clone", "remove"]);

    // Handles: named for screen readers, reached with Tab, moved with arrows, removed with Delete.
    const handles = page.locator("#module-retouch [data-handle]");
    await expect(handles).toHaveCount(4);
    await page.keyboard.press("Tab");
    await expect(handles.first()).toBeFocused();
    await expect(handles.first()).toHaveAccessibleName(/50 ?%.*50 ?%/);
    await expect(page.locator('#module-retouch [data-handle="source"]')).toHaveCount(1);
    await page.keyboard.press("ArrowDown");
    await expect.poll(() => sent(page, "heal_update")).toHaveLength(1);
    expect((await sent(page, "heal_update"))[0]).toMatchObject({ opId: "op1", patch: { viewPt: [32, 25] } });
    await page.keyboard.press("Tab");
    await expect(page.locator('#module-retouch [data-handle="source"]')).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect.poll(async () => (await sent(page, "heal_update")).at(-1)?.patch.sourceViewPt).toEqual([25, 24]);

    // Before is the image without retouching.
    await page.keyboard.down("\\");
    await expect.poll(() => sent(page, "dev_compare_set")).toEqual(expect.arrayContaining([
      expect.objectContaining({ mode: "show", base: "pre_retouch" }),
    ]));
    await page.keyboard.up("\\");

    await page.keyboard.press("Control+z");
    await expect(page.locator('#module-retouch [data-handle="target"]')).toHaveCount(3);

    // Running patch: status text with a cancel button.
    await page.evaluate(() => window.healMock.state("op1", "computing"));
    await expect(panel.getByRole("status")).toContainText(text.retouch.heal.finishing.label);
    for (const control of await panel.locator("button, input").all()) {
      await expect(control).toHaveAttribute("data-help-key", /^retouch\.heal\./);
      const key = (await control.getAttribute("data-help-key"))!.split(".").at(-1)!;
      const { tooltip_short: tip } = text.retouch.heal[key];
      expect(tip.length).toBeGreaterThan(0);
      expect(tip.length).toBeLessThanOrEqual(80);
    }
    await panel.getByRole("button", { name: text.retouch.heal.cancel.label }).click();
    await expect.poll(() => sent(page, "heal_cancel")).toEqual([{ sessionId: "s", opId: "op1" }]);
    await spot.hover();
    await expect(page.getByRole("tooltip")).toContainText(text.retouch.heal.spot.tooltip_short);
  });
}

test("pointer spot, Alt+click source and a brush stroke", async ({ page }) => {
  await openRetouch(page, "vi");
  await page.keyboard.press("h");
  const box = (await page.locator("#module-retouch canvas.tools").boundingBox())!;
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.keyboard.down("Alt");
  await page.mouse.click(cx + 40, cy);
  await page.keyboard.up("Alt");
  await page.mouse.click(cx - 40, cy);
  await expect.poll(() => sent(page, "heal_add")).toHaveLength(1);
  const [spot] = await sent(page, "heal_add");
  expect(spot.sourceViewPt[0]).toBeGreaterThan(spot.viewPt[0]);

  await page.mouse.move(cx - 60, cy + 60);
  await page.mouse.down();
  await page.mouse.move(cx + 60, cy + 60, { steps: 8 });
  await page.mouse.up();
  await expect.poll(() => sent(page, "heal_stroke_end")).toHaveLength(1);
  expect((await sent(page, "heal_stroke_append"))[0].viewPts.length).toBeGreaterThan(1);
});
