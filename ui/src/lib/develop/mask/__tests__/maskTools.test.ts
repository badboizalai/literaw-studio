import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createShortcutRegistry } from "../../../shell/registry/shortcuts";
import MaskHandle from "../MaskHandle.svelte";
import { overlayShortcuts } from "../overlay";
import MaskOverlayButton from "../MaskOverlayButton.svelte";
import { startBrushStroke, strokePoint } from "../brush";

afterEach(cleanup);

describe("mask tools", () => {
  // TC-E2E-MASK-002 — component portion of the keyboard scenario, at 2× zoom.
  it("moves a focused radial handle by 1 or 10 image pixels", async () => {
    const move = vi.fn();
    const { getByRole } = render(MaskHandle, {
      toolKey: "edit.mask.radial",
      point: [0.5, 0.5],
      view: { imageW: 1000, imageH: 500, canvasCssW: 800, canvasCssH: 600, scale: 2, tx: 0, ty: 0, dpr: 1 },
      move,
    });
    const handle = getByRole("button", { name: /Mask hình tròn/ });
    handle.focus();
    await fireEvent.keyDown(handle, { key: "ArrowRight" });
    await fireEvent.keyDown(handle, { key: "ArrowUp", shiftKey: true });
    expect(move.mock.calls).toEqual([[[0.501, 0.5]], [[0.5, 0.48]]]);
    expect(document.activeElement).toBe(handle);
  });

  // TC-E2E-MASK-001 — registry portion, without a live WebGL frame.
  it("dispatches O only in Edit and Retouch and yields while renaming", () => {
    const toggle = vi.fn();
    const registry = createShortcutRegistry((key) => key);
    overlayShortcuts("edit.mask.radial", () => true, toggle).forEach(registry.register);
    const press = (module: "edit" | "retouch" | "library", inTextInput = false) =>
      registry.dispatch(new KeyboardEvent("keydown", { code: "KeyO" }), { module, inTextInput, composing: false });
    expect(press("library")).toBe(false);
    expect(press("edit", true)).toBe(false);
    expect(press("edit")).toBe(true);
    expect(press("retouch")).toBe(true);
    expect(toggle).toHaveBeenCalledTimes(2);
  });

  // TC-E2E-MASK-001 — button portion, sharing the same toggle action as O.
  it("makes the overlay switch keyboard operable and exposes the current state", async () => {
    const toggle = vi.fn();
    const props = { toolKey: "edit.mask.radial" as const, mode: "off" as const, disabled: false, toggle };
    const { getByRole, rerender } = render(MaskOverlayButton, props);
    const button = getByRole("button");
    expect(button.getAttribute("aria-pressed")).toBe("false");
    await fireEvent.click(button);
    expect(toggle).toHaveBeenCalledOnce();
    await rerender({ ...props, mode: "bw" });
    expect(button.getAttribute("aria-pressed")).toBe("true");
  });

  // TC-E2E-MASK-002 — synthetic Pointer Events coverage for Q7.
  it("preserves pen pressure and maps mouse and unavailable pen pressure to 1", () => {
    const view = { imageW: 1000, imageH: 500 };
    expect(strokePoint(view, 0.25, 0.5, { pointerType: "pen", pressure: 0.3, timeStamp: 10 }))
      .toEqual([250, 250, 0.3, 10]);
    expect(strokePoint(view, 0.25, 0.5, { pointerType: "mouse", pressure: 0.5, timeStamp: 11 }))
      .toEqual([250, 250, 1, 11]);
    expect(strokePoint(view, 0.25, 0.5, { pointerType: "pen", pressure: 0, timeStamp: 12 }))
      .toEqual([250, 250, 1, 12]);
  });

  // TC-E2E-MASK-002 — synthetic stroke finishes after its final, bounded batches.
  it("sends at most 256 points per append and ends only after appending", async () => {
    const append = vi.fn(async () => {});
    const end = vi.fn(async () => {});
    const cancel = vi.fn(async () => {});
    const stroke = startBrushStroke(Promise.resolve("s1"), { append, end, cancel });
    for (let i = 0; i < 257; i++) stroke.add([i, 0, 1, i]);
    await stroke.finish();
    expect(append).toHaveBeenCalledTimes(2);
    expect(append).toHaveBeenNthCalledWith(1, "s1", expect.arrayContaining([[255, 0, 1, 255]]));
    expect(append).toHaveBeenNthCalledWith(2, "s1", [[256, 0, 1, 256]]);
    expect(append.mock.invocationCallOrder[1]).toBeLessThan(end.mock.invocationCallOrder[0]);
    expect(end).toHaveBeenCalledWith("s1");
    expect(cancel).not.toHaveBeenCalled();
  });
});
