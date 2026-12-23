// TC-UNIT-UI-001, TC-UNIT-DEVUI-005/006/008/020: Slider, Toggle, Segmented, Select (control-mapping.md §3).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import Segmented from "../../src/lib/develop/controls/Segmented.svelte";
import Select from "../../src/lib/develop/controls/Select.svelte";
import Slider from "../../src/lib/develop/controls/Slider.svelte";
import Toggle from "../../src/lib/develop/controls/Toggle.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { tTool } from "../../src/lib/i18n";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as FactoryMeta[];
const meta = (path: string) => catalog.find((m) => m.path === path)!;
const EV = controlFactory.describe(meta("/exposure/ev"));
const SHADOWS = controlFactory.describe(meta("/tone/shadows"));

/** Records patches and feeds the value back, like the store does. History = one step per dragId or loose push. */
function mountSlider(d = SHADOWS, value = d.default as number, extra: Record<string, unknown> = {}) {
  const pushes: [unknown, string | undefined][] = [];
  let drags = 0;
  const committer = {
    begin: (path: string) => `${path}#${++drags}`,
    push: (_path: string, v: unknown, dragId?: string) => {
      pushes.push([v, dragId]);
      void view.rerender({ value: (v ?? d.default) as number });
    },
    end: vi.fn(async () => {}),
  };
  const view = render(Slider, { d, value, committer, ...extra });
  const slider = view.getByRole("slider");
  slider.getBoundingClientRect = () => ({ left: 0, width: 200 }) as DOMRect;
  const history = () => new Set(pushes.map(([, id], i) => id ?? i)).size;
  const now = () => Number(slider.getAttribute("aria-valuenow"));
  const dot = () => view.container.querySelector("[data-modified]");
  return { view, slider, pushes, committer, history, now, dot };
}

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

describe("Slider", () => {
  it("TC-UNIT-UI-001 / TC-UNIT-DEVUI-005 double-click and Delete reset to default; the dot follows", async () => {
    for (const reset of [
      (s: HTMLElement) => fireEvent.dblClick(s.querySelector("[data-thumb]")!),
      (s: HTMLElement) => fireEvent.keyDown(s, { key: "Delete" }),
      (s: HTMLElement) => fireEvent.keyDown(s, { key: "Backspace" }),
      (s: HTMLElement) => fireEvent.dblClick(s.parentElement!.querySelector("[data-label]")!),
    ]) {
      const { slider, pushes, now, dot } = mountSlider(EV, 1.25);
      expect(dot()).not.toBeNull();
      await reset(slider);
      expect(pushes).toEqual([[null, undefined]]);
      expect(now()).toBe(0);
      expect(dot()).toBeNull();
      cleanup();
    }
  });

  it("TC-UNIT-DEVUI-005 a press on the thumb alone patches nothing", async () => {
    const { slider, pushes } = mountSlider(EV, 1.25);
    const thumb = slider.querySelector("[data-thumb]")!;
    await fireEvent.pointerDown(thumb, { button: 0, clientX: 125 });
    await fireEvent.pointerUp(thumb, { clientX: 125 });
    expect(pushes).toEqual([]);
  });

  it("TC-UNIT-DEVUI-006 keys step ±1, ±10 and jump; arrows < 600 ms apart are one History step", async () => {
    const { slider, pushes, history, now } = mountSlider();
    const seen: number[] = [];
    const press = async (key: string, wait: number, shiftKey = false) => {
      await fireEvent.keyDown(slider, { key, shiftKey });
      seen.push(now());
      vi.advanceTimersByTime(wait);
    };
    await press("ArrowRight", 100);
    await press("ArrowRight", 100);
    await press("ArrowRight", 700);
    await press("ArrowRight", 700, true);
    await press("End", 100);
    expect(seen).toEqual([1, 2, 3, 13, 100]);
    expect(history()).toBe(3);
    expect(new Set(pushes.slice(0, 3).map(([, id]) => id)).size).toBe(1);
    for (const key of ["Home", "PageUp", "ArrowDown", "PageDown", "ArrowLeft", "ArrowUp"]) await press(key, 0);
    expect(seen.slice(5)).toEqual([-100, -90, -91, -100, -100, -99]);
  });

  it("TC-UNIT-DEVUI-008 the wheel changes the value only with focus or Alt", async () => {
    const { slider, pushes, history, now } = mountSlider();
    for (let i = 0; i < 3; i++) expect(await fireEvent.wheel(slider, { deltaY: -100 })).toBe(true);
    expect(pushes).toEqual([]);
    slider.focus();
    for (let i = 0; i < 3; i++) expect(await fireEvent.wheel(slider, { deltaY: -100 })).toBe(false);
    expect(now()).toBe(3);
    expect(history()).toBe(1);
    slider.blur();
    await fireEvent.wheel(slider, { deltaY: 100, altKey: true, shiftKey: true });
    expect(now()).toBe(-7);
  });

  it("drag: click jumps, Shift slows ×0.1, the whole drag is one coalesceKey", async () => {
    const { slider, pushes, committer, history, now } = mountSlider();
    await fireEvent.pointerDown(slider, { button: 0, clientX: 150 });
    expect(now()).toBe(50);
    await fireEvent.pointerMove(slider, { clientX: 170 });
    expect(now()).toBe(70);
    await fireEvent.pointerMove(slider, { clientX: 190, shiftKey: true });
    expect(now()).toBe(72);
    await fireEvent.pointerUp(slider, { clientX: 190 });
    await fireEvent.pointerMove(slider, { clientX: 0 });
    expect(now()).toBe(72);
    expect(history()).toBe(1);
    expect(committer.end).toHaveBeenCalledWith(pushes[0][1]);
  });

  it("label scrub: 2 px per step", async () => {
    const { view, pushes, history, now } = mountSlider();
    const label = view.container.querySelector("[data-label]")!;
    await fireEvent.pointerDown(label, { button: 0, clientX: 10 });
    await fireEvent.pointerMove(label, { clientX: 20 });
    await fireEvent.pointerMove(label, { clientX: 30 });
    await fireEvent.pointerUp(label, { clientX: 30 });
    expect(now()).toBe(10);
    expect(history()).toBe(1);
    expect(pushes.length).toBe(2);
  });

  it("TC-UNIT-DEVUI-020 no tooltip while dragging; the value is enlarged", async () => {
    const { view, slider } = mountSlider();
    await fireEvent.pointerEnter(slider);
    vi.advanceTimersByTime(300);
    await fireEvent.pointerDown(slider, { button: 0, clientX: 100 });
    vi.advanceTimersByTime(2000);
    expect(document.querySelector('[role="tooltip"]')).toBeNull();
    expect(view.container.querySelector(".dragging")).not.toBeNull();
    await fireEvent.pointerUp(slider, { clientX: 100 });
    expect(view.container.querySelector(".dragging")).toBeNull();
  });

  it("ARIA, neutral mark, gradient and tooltip default", async () => {
    const { view, slider } = mountSlider(EV, 1.25);
    expect(slider.getAttribute("aria-label")).toBe(tTool("edit.basic.exposure", "label"));
    expect(slider.getAttribute("aria-valuemin")).toBe("-5");
    expect(slider.getAttribute("aria-valuemax")).toBe("5");
    expect(slider.getAttribute("aria-valuetext")).toBe("1,25 EV");
    expect(view.container.querySelector("[data-neutral]")).not.toBeNull();
    slider.focus();
    await fireEvent.keyDown(slider, { key: "F1" });
    expect(document.querySelector('[role="tooltip"]')!.textContent).toContain("0,00 EV");
    cleanup();
    const temp = mountSlider(controlFactory.describe(meta("/wb/temp_k"), { scale: "mired" }), 5500);
    expect(temp.slider.getAttribute("data-gradient")).toBe("temp");
  });

  it("disabled: nothing patches", async () => {
    const { slider, pushes } = mountSlider(SHADOWS, 5, { disabled: true });
    expect(slider.getAttribute("aria-disabled")).toBe("true");
    for (const key of ["ArrowRight", "Delete", "Enter"]) await fireEvent.keyDown(slider, { key });
    await fireEvent.wheel(slider, { deltaY: -100, altKey: true });
    await fireEvent.pointerDown(slider, { button: 0, clientX: 150 });
    await fireEvent.dblClick(slider);
    expect(pushes).toEqual([]);
  });

  it("axe: default, modified and disabled have no violation", async () => {
    vi.useRealTimers();
    // jsdom has no layout, so contrast cannot be measured here.
    const rules = { "color-contrast": { enabled: false }, region: { enabled: false } };
    for (const [value, disabled] of [[0, false], [1, false], [0, true]] as const) {
      const { view } = mountSlider(EV, value, { disabled });
      const { violations } = await axe.run(view.container, { rules });
      expect(violations.map((v) => v.id)).toEqual([]);
      cleanup();
    }
  });
});

describe("Toggle, Segmented, Select", () => {
  const committer = () => ({ push: vi.fn() });
  const bool = controlFactory.describe(meta("/presence/skin_protect"));
  const keyed = { i18n: "edit.basic.exposure" };
  const choice = (options: string[], kind: "segmented" | "select") =>
    controlFactory.describe({ ...meta("/wb/mode"), ...keyed, default: options[0], options }, { kind });

  it("toggle is a switch; Delete resets", async () => {
    const c = committer();
    const view = render(Toggle, { d: bool, value: bool.default, committer: c });
    const sw = view.getByRole("switch");
    expect(sw.getAttribute("aria-checked")).toBe(String(bool.default));
    await fireEvent.click(sw);
    expect(c.push).toHaveBeenLastCalledWith(bool.path, !bool.default);
    await view.rerender({ value: !bool.default });
    await fireEvent.keyDown(sw, { key: "Delete" });
    expect(c.push).toHaveBeenLastCalledWith(bool.path, null);
  });

  it("toggle over a 2-value enum: first is off, second on", async () => {
    const c = committer();
    const d = controlFactory.describe(
      { ...meta("/denoise/mode"), ...keyed, options: ["classic", "ai"] },
      { kind: "toggle" },
    );
    const view = render(Toggle, { d, value: "ai", committer: c });
    expect(view.getByRole("switch").getAttribute("aria-checked")).toBe("true");
    await fireEvent.click(view.getByRole("switch"));
    expect(c.push).toHaveBeenCalledWith(d.path, "classic");
  });

  it("segmented is a radiogroup with roving focus", async () => {
    const c = committer();
    const view = render(Segmented, { d: choice(["a", "b", "c"], "segmented"), value: "a", committer: c });
    const radios = view.getAllByRole("radio");
    expect(radios.map((r) => r.getAttribute("aria-checked"))).toEqual(["true", "false", "false"]);
    expect(radios.map((r) => r.tabIndex)).toEqual([0, -1, -1]);
    await fireEvent.keyDown(radios[0], { key: "ArrowLeft" });
    expect(c.push).toHaveBeenLastCalledWith("/wb/mode", "c");
    await fireEvent.click(radios[1]);
    expect(c.push).toHaveBeenLastCalledWith("/wb/mode", "b");
  });

  it("select patches the option itself, not its text", async () => {
    const c = committer();
    const view = render(Select, { d: choice(["1", "2", "3", "4", "5"], "select"), value: "1", committer: c });
    const select = view.getByRole("combobox") as HTMLSelectElement;
    select.selectedIndex = 2;
    await fireEvent.change(select);
    expect(c.push).toHaveBeenCalledWith("/wb/mode", "3");
  });

  it("disabled choices patch nothing", async () => {
    const c = committer();
    const toggle = render(Toggle, { d: bool, value: true, committer: c, disabled: true });
    await fireEvent.click(toggle.getByRole("switch"));
    cleanup();
    const seg = render(Segmented, { d: choice(["a", "b"], "segmented"), value: "a", committer: c, disabled: true });
    await fireEvent.click(seg.getAllByRole("radio")[1]);
    expect(c.push).not.toHaveBeenCalled();
  });
});
