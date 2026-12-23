// TC-UNIT-DEVUI-015: colour wheel (CMP-05, AC-U03-15).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ColorWheel from "../../src/lib/develop/controls/ColorWheel.svelte";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import { keyStep, type Wheel } from "../../src/lib/develop/controls/wheel/keyboard";
import { fromPolar, toPolar } from "../../src/lib/develop/controls/wheel/polar";
import { helpController } from "../../src/lib/help/help.action";
import { tTool } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as FactoryMeta[];
const PATH = "/grading/shadows";
const metas = ["h", "s", "l"].map((a) => catalog.find((m) => m.path === `${PATH}/${a}`)!);
const d = controlFactory.describeWheel(PATH, metas, "edit.grading.shadows");
const [h, s, l] = metas.map((m) => controlFactory.describe(m));
const axes = { h, s, l };
const ZERO: Wheel = { h: 0, s: 0, l: 0 };
const name = (key: ToolKey) => tTool(key, "label");

/** Records patches and feeds them back, like the store does. */
function mount(start: Wheel = ZERO, extra: Record<string, unknown> = {}) {
  let value = start;
  let drags = 0;
  const pushes: [string, unknown, string | undefined][] = [];
  const committer = {
    begin: (path: string) => `${path}#${++drags}`,
    push: (path: string, v: unknown, dragId?: string) => {
      pushes.push([path, v, dragId]);
      if (path === PATH) value = v === null ? ZERO : { ...value, ...(v as Partial<Wheel>) };
      else value = { ...value, l: (v ?? 0) as number };
      void view.rerender({ value });
    },
    end: vi.fn(async () => {}),
  };
  const view = render(ColorWheel, { d, axes, value, committer, ...extra });
  const wheel = view.container.querySelector<HTMLElement>("[data-wheel]")!;
  wheel.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 200 }) as DOMRect;
  const slider = (axis: "hue" | "saturation" | "luminance") =>
    view.getByRole("slider", { name: name(`edit.grading.axis_${axis}`) });
  const history = () => new Set(pushes.map(([, , id], i) => id ?? i)).size;
  const reset = () => view.getByRole("button", { name: name("edit.grading.wheel_reset") });
  return { view, wheel, slider, reset, pushes, committer, history, value: () => value };
}

/** Pointer position of hue `deg` at `radius` % on the 200 px wheel. */
const at = (deg: number, radius: number) => ({
  clientX: 100 + radius * Math.cos((deg * Math.PI) / 180),
  clientY: 100 - radius * Math.sin((deg * Math.PI) / 180),
});

beforeEach(() => {
  vi.useFakeTimers();
  Element.prototype.setPointerCapture = () => {}; // jsdom: no active pointer to capture
});
afterEach(() => {
  cleanup();
  helpController.close();
  helpController.setDragging(false);
  vi.useRealTimers();
});

describe("wheel maths", () => {
  it("TC-UNIT-DEVUI-015 polar: 0° at 3 o'clock, counter-clockwise, radius clamped", () => {
    expect(toPolar(1, 0)).toEqual({ h: 0, s: 100 });
    expect(toPolar(0, -0.5)).toEqual({ h: 90, s: 50 });
    expect(toPolar(0, 2)).toEqual({ h: 270, s: 100 });
    expect(toPolar(1, 0.001)).toEqual({ h: 0, s: 100 });
    for (const deg of [0, 45, 210, 359]) {
      const { x, y } = fromPolar(deg, 40);
      expect(toPolar(x, y)).toEqual({ h: deg, s: 40 });
    }
  });

  it("TC-UNIT-DEVUI-015 keys: arrows, Shift ×10, Alt for luminance, clamped, hue wraps", () => {
    const v = { h: 0, s: 95, l: 100 };
    expect(keyStep(v, "ArrowRight", false, false)).toEqual({ h: 1 });
    expect(keyStep(v, "ArrowLeft", true, false)).toEqual({ h: 350 });
    expect(keyStep(v, "ArrowUp", true, false)).toEqual({ s: 100 });
    expect(keyStep(v, "ArrowDown", false, false)).toEqual({ s: 94 });
    expect(keyStep(v, "ArrowUp", false, true)).toEqual({ l: 100 });
    expect(keyStep(v, "ArrowDown", true, true)).toEqual({ l: 90 });
    expect(keyStep(v, "ArrowLeft", false, true)).toBeNull();
    expect(keyStep(v, "a", false, false)).toBeNull();
  });
});

describe("ColorWheel", () => {
  it("TC-UNIT-DEVUI-015 a drag patches h and s together as one History step", async () => {
    const { wheel, pushes, committer, history } = mount();
    await fireEvent.pointerDown(wheel, { button: 0, ...at(210, 40) });
    expect(pushes.map(([p, v]) => [p, v])).toEqual([[PATH, { h: 210, s: 40 }]]);
    await fireEvent.pointerMove(wheel, at(90, 60));
    await fireEvent.pointerUp(wheel, at(90, 60));
    await fireEvent.pointerMove(wheel, at(0, 10));
    expect(pushes.map(([, v]) => v)).toEqual([
      { h: 210, s: 40 },
      { h: 90, s: 60 },
    ]);
    expect(history()).toBe(1);
    expect(committer.end).toHaveBeenCalledWith(pushes[0][2]);
  });

  it("TC-UNIT-DEVUI-015 Shift keeps the hue", async () => {
    const { wheel, value } = mount({ h: 210, s: 40, l: 0 });
    await fireEvent.pointerDown(wheel, { button: 0, ...at(210, 40) });
    await fireEvent.pointerMove(wheel, { ...at(30, 75), shiftKey: true });
    expect(value()).toEqual({ h: 210, s: 75, l: 0 });
  });

  it("TC-UNIT-DEVUI-015 double-click on the centre resets; the presses add no patch", async () => {
    const { wheel, pushes, value } = mount({ h: 210, s: 40, l: 5 });
    for (let i = 0; i < 2; i++) {
      await fireEvent.pointerDown(wheel, { button: 0, ...at(0, 2) });
      await fireEvent.pointerUp(wheel, at(0, 2));
    }
    expect(pushes).toEqual([]);
    await fireEvent.dblClick(wheel, at(0, 2));
    expect(pushes).toEqual([[PATH, null, undefined]]);
    expect(value()).toEqual(ZERO);
  });

  it("TC-UNIT-DEVUI-015 double-click off the centre does not reset", async () => {
    const { wheel, pushes } = mount({ h: 210, s: 40, l: 0 });
    await fireEvent.dblClick(wheel, at(210, 40));
    expect(pushes).toEqual([]);
  });

  it("TC-UNIT-DEVUI-015 → ×5, ↑ ×3, Alt+↑ give h 215, s 43, l 1", async () => {
    const { slider, value, history } = mount({ h: 210, s: 40, l: 0 });
    for (let i = 0; i < 5; i++) await fireEvent.keyDown(slider("hue"), { key: "ArrowRight" });
    for (let i = 0; i < 3; i++) await fireEvent.keyDown(slider("saturation"), { key: "ArrowUp" });
    await fireEvent.keyDown(slider("saturation"), { key: "ArrowUp", altKey: true });
    expect(value()).toEqual({ h: 215, s: 43, l: 1 });
    expect(history()).toBe(1);
  });

  it("TC-UNIT-DEVUI-015 a group with three labelled sliders and a reset button", async () => {
    const { view, slider, reset, pushes } = mount({ h: 210, s: 40, l: -3 });
    expect(view.getByRole("group").getAttribute("aria-label")).toBe(name("edit.grading.shadows"));
    expect(view.getAllByRole("slider")).toHaveLength(3);
    expect((["hue", "saturation", "luminance"] as const).map((a) => slider(a).getAttribute("aria-valuenow"))).toEqual([
      "210",
      "40",
      "-3",
    ]);
    await fireEvent.click(reset());
    expect(pushes).toEqual([[PATH, null, undefined]]);
  });

  it("numeric entry patches one leaf; the luminance slider patches l", async () => {
    const { view, slider, pushes } = mount();
    await fireEvent.click(view.getByRole("button", { name: new RegExp(`^${name("edit.grading.axis_hue")}:`) }));
    const input = view.getByRole("textbox");
    await fireEvent.input(input, { target: { value: "120" } });
    await fireEvent.keyDown(input, { key: "Enter" });
    await fireEvent.keyDown(slider("luminance"), { key: "ArrowUp" });
    expect(pushes.map(([p, v]) => [p, v])).toEqual([
      [PATH, { h: 120 }],
      [`${PATH}/l`, 1],
    ]);
  });

  it("disabled: nothing patches", async () => {
    const { wheel, slider, reset, pushes } = mount({ h: 210, s: 40, l: 0 }, { disabled: true });
    await fireEvent.pointerDown(wheel, { button: 0, ...at(0, 90) });
    await fireEvent.dblClick(wheel, at(0, 0));
    for (const axis of ["hue", "saturation", "luminance"] as const)
      await fireEvent.keyDown(slider(axis), { key: "ArrowUp" });
    await fireEvent.click(reset());
    expect(pushes).toEqual([]);
  });

  it("axe: no violation", async () => {
    vi.useRealTimers();
    const { view } = mount({ h: 210, s: 40, l: 0 });
    // jsdom has no layout, so contrast cannot be measured here.
    const rules = { "color-contrast": { enabled: false }, region: { enabled: false } };
    expect((await axe.run(view.container, { rules })).violations.map((v) => v.id)).toEqual([]);
  });
});
