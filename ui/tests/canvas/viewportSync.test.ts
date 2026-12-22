import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { zoomPercent, type ViewTransform } from "../../src/lib/canvas/transform";
import { attachNavigation, createViewportSync, viewportParams, type ViewportParams } from "../../src/lib/canvas/viewportSync";
import ZoomControls, { zoomShortcuts } from "../../src/lib/canvas/ZoomControls.svelte";
import { fitView, zoomPreset } from "../../src/lib/canvas/zoom";
import type { ModuleId } from "../../src/lib/shell/registry/panels";
import { createShortcutRegistry, DEFAULT_SHORTCUTS } from "../../src/lib/shell/registry/shortcuts";

const size = { imageW: 6000, imageH: 4000, canvasCssW: 1000, canvasCssH: 800, dpr: 1.5 };
const fit = fitView(size);
const actual = zoomPreset(fit, "actual");

// One fake frame = 16 ms.
beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] }));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("viewportSync", () => {
  it("sends the visible image region and the canvas in device pixels", () => {
    expect(viewportParams("s1", fit, "settled")).toEqual({
      sessionId: "s1",
      x: 0,
      y: 0,
      w: 6000,
      h: 4000,
      zoom: fit.scale * 1.5,
      canvasPx: { w: 1500, h: 1200 },
      quality: "settled",
    });
    // 100 %: 1500×1200 device px around the image centre.
    expect(viewportParams("s1", actual, "settled")).toMatchObject({ x: 2250, y: 1400, w: 1500, h: 1200, zoom: 1 });
  });

  // TC-UNIT-VIEW-004
  it("sends at most one call per frame, then 'settled' 120 ms after the last change", () => {
    const sent: ViewportParams[] = [];
    const sync = createViewportSync("s1", (p) => void sent.push(p));
    for (let frame = 0; frame < 10; frame++) {
      for (let i = 0; i < 5; i++) sync.push({ ...actual, tx: actual.tx - frame * 10 - i });
      vi.advanceTimersByTime(16);
      expect(sent).toHaveLength(frame + 1);
    }
    expect(sent.every((p) => p.quality === "interactive")).toBe(true);
    expect(sent[9].x).toBe(viewportParams("s1", { ...actual, tx: actual.tx - 94 }, "interactive").x);
    vi.advanceTimersByTime(103);
    expect(sent).toHaveLength(10);
    vi.advanceTimersByTime(20);
    expect(sent).toHaveLength(11);
    expect(sent[10]).toEqual({ ...sent[9], quality: "settled" });
    vi.advanceTimersByTime(1000);
    expect(sent).toHaveLength(11);
  });

  // TC-UNIT-VIEW-004
  it("sends nothing after dispose and survives a rejected call", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const send = vi.fn(() => Promise.reject(new Error("E_NOT_FOUND")));
    const sync = createViewportSync("s1", send);
    sync.push(actual);
    await vi.advanceTimersByTimeAsync(16);
    expect(warn).toHaveBeenCalled();
    sync.push(actual);
    sync.dispose();
    await vi.advanceTimersByTimeAsync(1000);
    expect(send).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});

describe("navigation", () => {
  function setup(toolActive = false) {
    const el = document.body.appendChild(document.createElement("div"));
    el.setPointerCapture = () => {}; // jsdom: no active pointer to capture
    let view: ViewTransform = actual;
    const nav = attachNavigation(el, { view: () => view, setView: (v) => (view = v), toolActive: () => toolActive });
    return { el, nav, view: () => view };
  }
  const pointer = (el: Element, type: string, x: number, y: number) =>
    el.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true }));

  it("drags, pans with arrows and wheel, zooms with Ctrl+wheel around the cursor", () => {
    const { el, view } = setup();
    pointer(el, "pointerdown", 100, 100);
    pointer(el, "pointermove", 130, 80);
    pointer(el, "pointerup", 130, 80);
    pointer(el, "pointermove", 500, 500);
    expect([view().tx - actual.tx, view().ty - actual.ty]).toEqual([30, -20]);

    let at = view();
    fireEvent.keyDown(el, { key: "ArrowRight", shiftKey: true });
    expect(view().tx).toBeCloseTo(at.tx - 500, 6);
    at = view();
    fireEvent.wheel(el, { deltaY: 40 });
    expect(view().ty).toBeCloseTo(at.ty - 40, 6);
    at = view();
    fireEvent.wheel(el, { deltaY: 40, shiftKey: true });
    expect([view().tx, view().ty]).toEqual([at.tx - 40, at.ty]);

    fireEvent.wheel(el, { deltaY: -100, ctrlKey: true });
    expect(zoomPercent(view())).toBeGreaterThan(100);
  });

  it("leaves dragging to an active tool and does not pan at Fit", () => {
    const tool = setup(true);
    pointer(tool.el, "pointerdown", 100, 100);
    pointer(tool.el, "pointermove", 130, 80);
    expect(tool.view()).toBe(actual);

    let view = fit;
    const el = document.createElement("div");
    attachNavigation(el, { view: () => view, setView: (v) => (view = v) });
    expect(el.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", cancelable: true }))).toBe(true); // not consumed
    expect(view).toBe(fit);
  });
});

describe("zoom controls and shortcuts", () => {
  const key = (code: string, ctrlKey = false) => new KeyboardEvent("keydown", { code, ctrlKey, cancelable: true });

  it("buttons, menu and registry actions drive the view and report the zoom", async () => {
    const send = vi.fn();
    const onzoom = vi.fn();
    const { component } = render(ZoomControls, { sessionId: "s1", view: fit, send, onzoom });
    flushSync();

    const registry = createShortcutRegistry((k) => k);
    // Must coexist with the whole U01 default table.
    const ours = zoomShortcuts(() => component, () => module);
    let module: ModuleId = "edit";
    ours.forEach((a) => registry.register(a));
    for (const spec of DEFAULT_SHORTCUTS.filter((s) => !ours.some((a) => a.actionId === s.actionId)))
      registry.register({ ...spec, run: () => {} });

    const press = (code: string, ctrl = false) => {
      const handled = registry.dispatch(key(code, ctrl), { module, inTextInput: false, composing: false });
      flushSync();
      return handled;
    };
    const zoom = () => Math.round(onzoom.mock.lastCall![0] * 10000) / 100;
    press("Digit1", true);
    expect(zoom()).toBe(100);
    press("Equal", true);
    expect(zoom()).toBe(200);
    press("Minus", true);
    expect(zoom()).toBe(100);
    press("Digit0", true);
    expect(zoom()).toBe(Math.round(zoomPercent(fit) * 100) / 100);
    press("KeyZ");
    expect(zoom()).toBe(100);
    module = "library";
    expect(press("KeyZ")).toBe(false);

    await fireEvent.change(screen.getByRole("combobox"), { target: { value: "double" } });
    expect(zoom()).toBe(200);
    await fireEvent.click(document.querySelector('[data-zoom="in"]')!);
    expect(zoom()).toBe(300);
    await fireEvent.click(document.querySelector('[data-zoom="out"]')!);
    expect(zoom()).toBe(200);

    vi.advanceTimersByTime(200);
    expect(send).toHaveBeenLastCalledWith(expect.objectContaining({ quality: "settled", zoom: 2 }));
  });
});
