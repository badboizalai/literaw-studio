import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createShortcutRegistry } from "../../../shell/registry/shortcuts";
import BrushLayer from "../BrushLayer.svelte";
import { brushShortcuts } from "../brush";

afterEach(cleanup);

const settings = { r: 0.05, feather: 0.5, flow: 1, density: 1, pressure: "size" as const };

describe("brush tool", () => {
  // TC-E2E-MASK-002 — [ ] resize and Shift+[ ] feather, Edit scope only.
  it("steps size and feather within the schema range", () => {
    let current: typeof settings = { ...settings };
    const registry = createShortcutRegistry((key) => key);
    brushShortcuts(() => true, () => current, (next) => (current = next as typeof settings)).forEach(registry.register);
    const press = (code: string, shiftKey = false, module: "edit" | "library" = "edit") =>
      registry.dispatch(new KeyboardEvent("keydown", { code, shiftKey }), { module, inTextInput: false, composing: false });
    expect(press("BracketRight", false, "library")).toBe(false);
    press("BracketRight");
    expect(current.r).toBeCloseTo(0.055);
    press("BracketLeft");
    expect(current.r).toBeCloseTo(0.05);
    press("BracketRight", true);
    expect(current.feather).toBeCloseTo(0.6);
    for (let i = 0; i < 40; i++) press("BracketRight");
    for (let i = 0; i < 12; i++) press("BracketRight", true);
    expect([current.r, current.feather]).toEqual([0.25, 1]);
  });

  // TC-E2E-MASK-002 — two rings at r and r·(1−f); Alt at pointer-down erases.
  it("draws the cursor rings and begins an erase stroke with Alt", async () => {
    const stroke = { add: vi.fn(), finish: vi.fn(async () => {}), cancel: vi.fn(async () => {}) };
    const begin = vi.fn(() => stroke);
    const { container } = render(BrushLayer, {
      sessionId: "s",
      maskId: "m",
      cid: null,
      settings,
      orientedSize: [2000, 1000],
      view: { imageW: 2000, imageH: 1000, canvasCssW: 1000, canvasCssH: 500, scale: 0.5, tx: 0, ty: 0, dpr: 1 },
      reportError: vi.fn(),
      begin,
    });
    const layer = container.querySelector<HTMLElement>(".brush-layer")!;
    layer.setPointerCapture = () => {};
    const at = { pointerId: 1, button: 0, clientX: 500, clientY: 250, pointerType: "mouse" };
    await fireEvent.pointerMove(layer, at);
    expect([...container.querySelectorAll("circle")].map((c) => c.getAttribute("r"))).toEqual(["50", "50", "25", "25"]);
    await fireEvent.pointerDown(layer, { ...at, altKey: true });
    expect(begin).toHaveBeenCalledWith("s", "m", null, settings, true, expect.any(Function));
    expect(stroke.add).toHaveBeenCalledWith([1000, 500, 1, expect.any(Number)]);
    await fireEvent.pointerUp(layer, at);
    expect(stroke.finish).toHaveBeenCalledOnce();
    await fireEvent.pointerDown(layer, at);
    await fireEvent.pointerCancel(layer, at);
    expect(stroke.cancel).toHaveBeenCalledOnce();
  });
});
