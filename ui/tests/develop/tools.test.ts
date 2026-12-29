// TC-UNIT-DEVUI-016: On-image tools — WB eyedropper and HSL TAT (REQ-U03-23, -24, AC-U03-16).
import { cleanup, render, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CanvasToolHost } from "../../src/lib/canvas/tools/CanvasToolHost";
import type { ViewTransform } from "../../src/lib/canvas/transform";
import { fitView, zoomPreset } from "../../src/lib/canvas/zoom";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import { createHslTat } from "../../src/lib/develop/tools/HslTat";
import { createWbPicker, registerWbPickerShortcut } from "../../src/lib/develop/tools/WbPicker";
import { t, tTool } from "../../src/lib/i18n";
import type { ColorSample, HslChannel, ParamMeta } from "../../src/lib/ipc/bindings";
import { mockInvoke } from "../../src/lib/ipc/mock";
import ToastHost, { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";
import { createShortcutRegistry, DEFAULT_SHORTCUTS } from "../../src/lib/shell/registry/shortcuts";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const IMAGE_W = 6000;
const IMAGE_H = 4000;

type Call = [string, Record<string, unknown> | undefined];

const pointer = (el: Element, type: string, x: number, y: number, shiftKey = false) =>
  el.dispatchEvent(
    new PointerEvent(type, { clientX: x, clientY: y, button: 0, pointerId: 1, shiftKey, bubbles: true }),
  );
const key = (el: Element, type: "keydown" | "keyup", code: string) =>
  el.dispatchEvent(new KeyboardEvent(type, { code, key: code, bubbles: true, cancelable: true }));

function setupHost(preset: "fit" | "actual" = "fit") {
  const host = new CanvasToolHost();
  const el = document.body.appendChild(document.createElement("canvas"));
  let view: ViewTransform = zoomPreset(
    fitView({ imageW: IMAGE_W, imageH: IMAGE_H, canvasCssW: 1200, canvasCssH: 800, dpr: 1 }),
    preset,
  );
  const redraw = vi.fn();
  const detach = host.attach(el, { view: () => view, setView: (v) => (view = v), redraw });
  return {
    host,
    el,
    redraw,
    detach,
    view: () => view,
    imageSize: () => ({ width: view.imageW, height: view.imageH }),
  };
}

function setupSession(handlers: Record<string, (args?: Record<string, unknown>) => unknown> = {}) {
  const calls: Call[] = [];
  let version = 0;
  mockInvoke({
    dev_set_params: (args) => {
      calls.push(["dev_set_params", args]);
      return { paramsVersion: ++version };
    },
    ...Object.fromEntries(
      Object.entries(handlers).map(([cmd, fn]) => [
        cmd,
        (args?: Record<string, unknown>) => {
          calls.push([cmd, args]);
          return fn(args);
        },
      ]),
    ),
  });
  const store = new DevelopParamStore("s1", catalog);
  const committer = new ParamCommitter(store, (cb) => queueMicrotask(cb));
  const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);
  return { store, committer, calls, sent };
}

afterEach(() => {
  cleanup();
  toasts.clear();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

// TC-UNIT-DEVUI-016
describe("WbPicker", () => {
  it("TC-UNIT-DEVUI-016 picks within ±1 image px at fit and 100% zoom and applies one WB patch", async () => {
    for (const preset of ["fit", "actual"] as const) {
      const { host, el, imageSize, detach } = setupHost(preset);
      const { store, committer, sent } = setupSession({
        dev_wb_pick: () => ({
          patch: { wb: { mode: "picker", temp_k: 5200, tint: 6 } },
          clamped: false,
          validFraction: 1,
        }),
      });
      const picker = createWbPicker({ sessionId: "s1", committer, imageSize, host });
      expect(picker.id).toBe("wb_picker");
      expect(picker.toolKey).toBe("edit.wb.picker");
      expect(picker.cursor).toBe("crosshair");
      host.activate(picker);

      const targetX = 3120;
      const targetY = 1840;
      const [cssX, cssY] = host.toCss(targetX / IMAGE_W, targetY / IMAGE_H);
      pointer(el, "pointerdown", cssX, cssY);
      pointer(el, "pointerup", cssX, cssY);

      await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
      const pick = sent("dev_wb_pick")[0]!;
      expect(pick.sessionId).toBe("s1");
      expect(pick.radius).toBe(2);
      expect(Math.abs((pick.x as number) - targetX)).toBeLessThanOrEqual(1);
      expect(Math.abs((pick.y as number) - targetY)).toBeLessThanOrEqual(1);

      expect(sent("dev_set_params")[0]).toMatchObject({
        coalesceKey: null,
        patch: { wb: { mode: "picker", temp_k: 5200, tint: 6 } },
      });
      expect(store.get("/wb/mode")).toBe("picker");
      expect(store.get("/wb/temp_k")).toBe(5200);
      expect(store.get("/wb/tint")).toBe(6);
      detach();
    }
  });

  it("TC-UNIT-DEVUI-016 applies clamped patch and shows out-of-range warning toast", async () => {
    const view = render(ToastHost);
    const { host, el, imageSize } = setupHost("fit");
    const { store, committer, sent } = setupSession({
      dev_wb_pick: () => ({
        patch: { wb: { mode: "picker", temp_k: 50000, tint: 150 } },
        clamped: true,
        validFraction: 0.8,
      }),
    });
    host.activate(createWbPicker({ sessionId: "s1", committer, imageSize, host }));
    const [cssX, cssY] = host.toCss(0.5, 0.5);
    pointer(el, "pointerdown", cssX, cssY);
    pointer(el, "pointerup", cssX, cssY);

    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(store.get("/wb/temp_k")).toBe(50000);
    await waitFor(() => expect(view.container.querySelectorAll("[data-toast]")).toHaveLength(1));
    expect(view.container.textContent).toContain(t("edit.wb.picker_out_of_range.tooltip_short"));
  });

  it("TC-UNIT-DEVUI-016 clipped/dark E_INVALID_ARG{path:'wb_pick'} shows toast and leaves params unchanged", async () => {
    const view = render(ToastHost);
    const { host, el, imageSize } = setupHost("fit");
    const { store, committer, sent } = setupSession({
      dev_wb_pick: () => {
        throw {
          code: "E_INVALID_ARG",
          messageKey: "common.error.invalid_arg",
          params: { path: "wb_pick", reason: "clipped_or_dark" },
          severity: "warning",
        };
      },
    });
    const beforeTemp = store.get("/wb/temp_k");
    host.activate(createWbPicker({ sessionId: "s1", committer, imageSize, host }));
    const [cssX, cssY] = host.toCss(0.25, 0.25);
    pointer(el, "pointerdown", cssX, cssY);
    pointer(el, "pointerup", cssX, cssY);

    await waitFor(() => expect(view.container.querySelectorAll("[data-toast]")).toHaveLength(1));
    expect(view.container.textContent).toContain(t("edit.wb.picker_out_of_range.tooltip_short"));
    expect(sent("dev_set_params")).toEqual([]);
    expect(store.get("/wb/temp_k")).toBe(beforeTemp);
  });

  it("TC-UNIT-DEVUI-016 Esc exits picker and shortcut W toggles it in edit scope without conflict", () => {
    const { host, el, imageSize } = setupHost("fit");
    const { committer } = setupSession();
    const registry = createShortcutRegistry((k) => tTool(k as Parameters<typeof tTool>[0], "label"));
    for (const spec of DEFAULT_SHORTCUTS) registry.register({ ...spec, run: () => {} });
    registerWbPickerShortcut(registry, host, () => createWbPicker({ sessionId: "s1", committer, imageSize, host }));
    expect(registry.conflicts()).toEqual([]);

    const wKey = new KeyboardEvent("keydown", { code: "KeyW", key: "w", cancelable: true });
    expect(registry.dispatch(wKey, { module: "edit", inTextInput: false, composing: false })).toBe(true);
    expect(host.active?.id).toBe("wb_picker");

    key(el, "keydown", "Escape");
    expect(host.active).toBeNull();
  });

  it("TC-UNIT-DEVUI-016 ignores late dev_wb_pick reply after deactivation", async () => {
    const { host, el, imageSize } = setupHost("fit");
    let resolvePick!: (v: unknown) => void;
    const { committer, sent } = setupSession({
      dev_wb_pick: () => new Promise((r) => (resolvePick = r)),
    });
    host.activate(createWbPicker({ sessionId: "s1", committer, imageSize, host }));
    const [cssX, cssY] = host.toCss(0.5, 0.5);
    pointer(el, "pointerdown", cssX, cssY);
    host.deactivate();
    resolvePick({ patch: { wb: { mode: "picker", temp_k: 4500, tint: 0 } }, clamped: false, validFraction: 1 });
    await new Promise((r) => setTimeout(r, 10));
    expect(sent("dev_set_params")).toEqual([]);
  });
});

// TC-UNIT-DEVUI-016
describe("HslTat", () => {
  const cheekSample: ColorSample = {
    oklch: [0.68, 0.09, 45],
    bandWeights: [0.3, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    zoneWeights: [0.1, 0.8, 0.1],
    sourceXy: [3000, 2000],
  };

  it("TC-UNIT-DEVUI-016 dragging up 20 units on channel S samples, calls hsl_tat_patch, and commits with coalesceKey 'tat'", async () => {
    const { host, el, imageSize } = setupHost("fit");
    let curOrange = 0;
    let curRed = 0;
    const { store, committer, sent } = setupSession({
      dev_color_sample: () => cheekSample,
      hsl_tat_patch: (args) => {
        const delta = args!.delta as number;
        curOrange = Math.max(-100, Math.min(100, curOrange + delta));
        curRed = Math.max(-100, Math.min(100, curRed + Math.round(delta * 0.3)));
        return { hsl: { orange: { s: curOrange }, red: { s: curRed } } };
      },
    });
    const channel: HslChannel = "s";
    const tat = createHslTat({
      sessionId: "s1",
      committer,
      imageSize,
      channel: () => channel,
      host,
      pxPerUnit: 2,
    });
    expect(tat.id).toBe("hsl_tat");
    expect(tat.toolKey).toBe("edit.hsl.tat");
    expect(tat.cursor).toBe("ns-resize");
    host.activate(tat);

    const [cssX, cssY] = host.toCss(0.5, 0.5);
    pointer(el, "pointerdown", cssX, cssY);
    // Drag up 40 CSS px -> +20 units at pxPerUnit=2
    pointer(el, "pointermove", cssX, cssY - 40);
    pointer(el, "pointerup", cssX, cssY - 40);

    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(sent("dev_color_sample")).toHaveLength(1);
    expect(sent("dev_color_sample")[0]).toMatchObject({ sessionId: "s1", radius: 2 });
    expect(sent("hsl_tat_patch")).toEqual([
      { sessionId: "s1", sample: cheekSample, channel: "s", delta: 20 },
    ]);
    expect(sent("dev_set_params")[0]).toMatchObject({
      patch: { hsl: { orange: { s: 20 }, red: { s: 6 } } },
    });
    expect(String(sent("dev_set_params")[0]!.coalesceKey)).toMatch(/^tat#/);
    expect(store.get("/hsl/orange/s")).toBe(20);
    expect(store.get("/hsl/red/s")).toBe(6);
  });

  it("TC-UNIT-DEVUI-016 multi-step drag sends incremental deltas with one shared coalesceKey, and next drag gets a new key", async () => {
    const { host, el, imageSize } = setupHost("fit");
    let cur = 0;
    const { committer, sent } = setupSession({
      dev_color_sample: () => cheekSample,
      hsl_tat_patch: (args) => {
        cur += args!.delta as number;
        return { hsl: { orange: { l: cur } } };
      },
    });
    host.activate(
      createHslTat({ sessionId: "s1", committer, imageSize, channel: () => "l", host, pxPerUnit: 2 }),
    );

    const [cssX, cssY] = host.toCss(0.5, 0.5);
    pointer(el, "pointerdown", cssX, cssY);
    pointer(el, "pointermove", cssX, cssY - 20); // +10
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    pointer(el, "pointermove", cssX, cssY - 50); // +25 total -> +15 incremental
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(2));
    pointer(el, "pointerup", cssX, cssY - 50);

    expect(sent("hsl_tat_patch").map((a) => a!.delta)).toEqual([10, 15]);
    const key1 = sent("dev_set_params")[0]!.coalesceKey;
    expect(sent("dev_set_params")[1]!.coalesceKey).toBe(key1);
    expect(cur).toBe(25);

    // Second drag gets a distinct coalesceKey
    pointer(el, "pointerdown", cssX, cssY);
    pointer(el, "pointermove", cssX, cssY + 10); // down 10px -> -5
    pointer(el, "pointerup", cssX, cssY + 10);
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(3));
    expect(sent("hsl_tat_patch")[2]!.delta).toBe(-5);
    expect(sent("dev_set_params")[2]!.coalesceKey).not.toBe(key1);
  });

  it("TC-UNIT-DEVUI-016 Shift scales delta by 0.1x, empty patch skips dev_set_params, Esc exits", async () => {
    const { host, el, imageSize } = setupHost("fit");
    const { committer, sent } = setupSession({
      dev_color_sample: () => cheekSample,
      hsl_tat_patch: () => ({}),
    });
    host.activate(
      createHslTat({ sessionId: "s1", committer, imageSize, channel: () => "h", host, pxPerUnit: 2 }),
    );
    const [cssX, cssY] = host.toCss(0.5, 0.5);
    pointer(el, "pointerdown", cssX, cssY);
    pointer(el, "pointermove", cssX, cssY - 40, true); // 40px / 2 * 0.1 = +2
    pointer(el, "pointerup", cssX, cssY - 40, true);

    await waitFor(() => expect(sent("hsl_tat_patch")).toHaveLength(1));
    expect(sent("hsl_tat_patch")[0]!.delta).toBe(2);
    expect(sent("dev_set_params")).toEqual([]);

    key(el, "keydown", "Escape");
    expect(host.active).toBeNull();
  });
});
