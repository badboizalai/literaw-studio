// TC-UNIT-CRV-001, TC-UNIT-DEVUI-013, TC-UNIT-DEVUI-014: curve editor (CMP-04, AC-U03-13, AC-U03-14).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { SvelteMap } from "svelte/reactivity";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import CurveEditor from "../../src/lib/develop/controls/CurveEditor.svelte";
import {
  addPoint,
  histogramPath,
  linePath,
  MAX_POINTS,
  movePoint,
  moveSplit,
  removePoint,
  UNIT,
  type Point,
} from "../../src/lib/develop/controls/curve/geometry";
import { curveKey } from "../../src/lib/develop/controls/curve/keyboard";
import { helpController } from "../../src/lib/help/help.action";
import { setLocale, tTool } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import { mockInvoke } from "../../src/lib/ipc/mock";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = (rawJson as unknown as FactoryMeta[]).filter((m) => m.path.startsWith("/curve/"));
const name = (key: ToolKey) => tTool(key, "label");
const v = (n: number) => n / 255;
const FOUR: Point[] = [
  [0, 0],
  [v(64), v(64)],
  [v(128), v(140)],
  [1, 1],
];
const SPLITS = "/curve/parametric/splits";

/** Stands in for the engine: a shape no interpolation of the points would give. */
const engine = Array.from({ length: 257 }, (_, i) => (i / 256) ** 2);

/** A store that keeps what is pushed; `null` = default. */
function mount(start: Record<string, unknown> = {}, extra: Record<string, unknown> = {}) {
  const defaults = new Map(catalog.map((m) => [m.path, m.default]));
  const store = new SvelteMap<string, unknown>([...defaults, ...Object.entries(start)]);
  let drags = 0;
  const pushes: [string, unknown, string | undefined][] = [];
  const committer = {
    begin: (path: string) => `${path}#${++drags}`,
    push: (path: string, value: unknown, dragId?: string) => {
      pushes.push([path, value, dragId]);
      store.set(path, value ?? defaults.get(path));
    },
    end: vi.fn(async () => {}),
  };
  const view = render(CurveEditor, { catalog, store, committer, ...extra });
  const graph = view.container.querySelector<HTMLElement>("[data-graph]")!;
  graph.getBoundingClientRect = () => ({ left: 0, top: 0, width: 255, height: 255 }) as DOMRect;
  const dots = () => [...graph.querySelectorAll<HTMLElement>("[data-point]")];
  const history = () => new Set(pushes.map(([, , id], i) => id ?? i)).size;
  const channel = (c: "rgb" | "r" | "g" | "b") =>
    fireEvent.click(view.getByRole("radio", { name: name(`edit.curve.channel_${c}`) }));
  const points = (c = "rgb") => (store.get(`/curve/${c}`) ?? []) as Point[];
  return { view, store, graph, dots, pushes, committer, history, channel, points };
}

/** Pointer position of the point (x, y), both 0–255. */
const at = (x: number, y: number) => ({ clientX: x, clientY: 255 - y });
async function click(target: Element, x: number, y: number) {
  await fireEvent.pointerDown(target, { button: 0, ...at(x, y) });
  await fireEvent.pointerUp(target, at(x, y));
}

let sampled: Record<string, unknown>[];
beforeEach(() => {
  vi.useFakeTimers();
  Element.prototype.setPointerCapture = () => {}; // jsdom: no active pointer to capture
  sampled = [];
  mockInvoke({
    curve_sample: (args) => {
      sampled.push(args!.curve as Record<string, unknown>);
      return { rgb: engine, r: engine, g: engine, b: engine };
    },
  });
});
afterEach(async () => {
  cleanup();
  helpController.close();
  helpController.setDragging(false);
  vi.useRealTimers();
  await setLocale("vi");
});

describe("curve geometry", () => {
  it("TC-UNIT-CRV-001 adds in x order, refuses a crowded x and a 17th point", () => {
    const added = addPoint(FOUR, [v(100), v(90)], true)!;
    expect(added.index).toBe(2);
    expect(added.points.map((p) => Math.round(p[0] * 255))).toEqual([0, 64, 100, 128, 255]);
    expect(addPoint(FOUR, [v(64.5), v(90)], true)).toBeNull();
    const full = Array.from({ length: MAX_POINTS }, (_, i): Point => [i / 15, i / 15]);
    expect(addPoint(full, [0.5, 0.5], true)).toBeNull();
  });

  it("TC-UNIT-CRV-001 the end points cannot be removed", () => {
    expect(removePoint(FOUR, 1)).toHaveLength(3);
    expect(removePoint(FOUR, 0)).toBe(FOUR);
    expect(removePoint(FOUR, 3)).toBe(FOUR);
  });

  it("TC-UNIT-DEVUI-013 a point stops 1/255 before its neighbour, lock on or off", () => {
    for (const lock of [true, false]) {
      expect(movePoint(FOUR, 1, [0.9, 0.3], lock)[1][0]).toBeCloseTo(v(127), 9);
      expect(movePoint(FOUR, 2, [0, 0.3], lock)[2][0]).toBeCloseTo(v(65), 9);
    }
    const tight: Point[] = [[0, 0], [UNIT / 2, 0.5], [UNIT, 1]];
    expect(movePoint(tight, 1, [0.9, 0.5], true)[1][0]).toBe(UNIT / 2);
  });

  it("TC-UNIT-DEVUI-013 the lock keeps y between the neighbours; off, y is free", () => {
    expect(movePoint(FOUR, 1, [v(64), 1], true)[1][1]).toBeCloseTo(v(140), 9);
    expect(movePoint(FOUR, 1, [v(64), 1], false)[1][1]).toBe(1);
    expect(movePoint(FOUR, 1, [v(64), -3], false)[1][1]).toBe(0);
    expect(addPoint(FOUR, [v(100), 1], true)!.points[2][1]).toBeCloseTo(v(140), 9);
  });

  it("TC-UNIT-DEVUI-013 splits stay in the core's ranges and strictly increasing", () => {
    expect(moveSplit([0.25, 0.5, 0.75], 0, 0.9)).toEqual([0.45, 0.5, 0.75]);
    expect(moveSplit([0.25, 0.32, 0.75], 0, 0.9)).toEqual([0.31, 0.32, 0.75]);
    expect(moveSplit([0.45, 0.5, 0.75], 1, 0)).toEqual([0.45, 0.46, 0.75]);
    expect(moveSplit([0.25, 0.5, 0.75], 2, 1)).toEqual([0.25, 0.5, 0.95]);
  });

  it("the histogram is scaled without its end bins", () => {
    const bins = new Uint32Array(256);
    bins[0] = 1000;
    bins[10] = 4;
    const path = histogramPath(bins);
    expect(path).toContain("L10.5 0L");
    expect(path).toContain("L0.5 0L");
  });

  it("TC-UNIT-DEVUI-014 key table", () => {
    expect(curveKey("ArrowUp", false)).toEqual({ dx: 0, dy: 1 });
    expect(curveKey("ArrowLeft", true)).toEqual({ dx: -10, dy: 0 });
    expect(["Insert", "+", "Delete", "Backspace", "a"].map((k) => curveKey(k, false))).toEqual([
      "insert",
      "insert",
      "remove",
      "remove",
      null,
    ]);
  });
});

describe("CurveEditor", () => {
  it("TC-UNIT-CRV-001 14 clicks on R make 16 points, the 15th shows the hint, a double-click removes one", async () => {
    const { view, graph, dots, channel, points, history } = mount();
    await channel("r");
    expect(dots()).toHaveLength(2);
    for (let i = 1; i <= 14; i++) await click(graph, i * 16, i * 16);
    expect(points("r")).toHaveLength(16);
    expect(history()).toBe(14);
    expect(view.queryByText(name("edit.curve.max_points"))).toBeNull();
    await click(graph, 250, 250);
    expect(points("r")).toHaveLength(16);
    expect(view.getByText(name("edit.curve.max_points"))).toBeTruthy();
    expect(points("rgb")).toEqual([]);

    for (let i = 0; i < 2; i++) await click(dots()[5], 80, 80);
    // Pointer capture makes the graph, not the point, the target of the double-click.
    await fireEvent.dblClick(graph);
    expect(points("r")).toHaveLength(15);
    expect(points("r").some(([x]) => Math.round(x * 255) === 80)).toBe(false);
    expect(view.queryByText(name("edit.curve.max_points"))).toBeNull();
  });

  it("TC-UNIT-CRV-001 a double-click on the background resets the channel; the button does too", async () => {
    const { view, graph, dots, pushes, points } = mount({ "/curve/rgb": FOUR, "/curve/g": FOUR });
    await click(graph, 200, 220);
    await click(dots()[3], 200, 220); // the first click left a point under the pointer
    await fireEvent.dblClick(graph);
    expect(pushes.at(-1)).toEqual(["/curve/rgb", null, undefined]);
    expect(points("g")).toEqual(FOUR);
    pushes.length = 0;
    await fireEvent.click(view.getByRole("button", { name: name("edit.curve.reset_channel") }));
    expect(pushes).toEqual([]);
  });

  it("TC-UNIT-CRV-001 dragging out of the frame removes, coming back restores; an end point stays", async () => {
    const { graph, dots, points, history } = mount({ "/curve/rgb": FOUR });
    await fireEvent.pointerDown(dots()[1], { button: 0, ...at(64, 64) });
    await fireEvent.pointerMove(graph, at(64, -60));
    expect(points()).toHaveLength(3);
    await fireEvent.pointerMove(graph, at(70, 70));
    expect(points()).toHaveLength(4);
    await fireEvent.pointerMove(graph, at(64, -60));
    await fireEvent.pointerUp(graph, at(64, -60));
    expect(points()).toHaveLength(3);
    expect(history()).toBe(1);

    await fireEvent.pointerDown(dots()[0], { button: 0, ...at(0, 0) });
    await fireEvent.pointerMove(graph, at(-90, 40));
    await fireEvent.pointerUp(graph, at(-90, 40));
    expect(points()).toHaveLength(3);
    expect(points()[0][0]).toBe(0);
    expect(points()[0][1]).toBeCloseTo(v(40), 9);
  });

  it("TC-UNIT-DEVUI-013 the lock is on by default and can be turned off; it is not a parameter", async () => {
    const { graph, dots, points, pushes, committer } = mount({ "/curve/rgb": FOUR });
    const drag = async (x: number, y: number) => {
      await fireEvent.pointerDown(dots()[2], { button: 0, ...at(128, 140) });
      await fireEvent.pointerMove(graph, at(x, y));
      await fireEvent.pointerUp(graph, at(x, y));
    };
    await drag(262, 20);
    expect(points()[2][0]).toBeCloseTo(v(254), 9);
    expect(points()[2][1]).toBeCloseTo(v(64), 9);
    expect(committer.end).toHaveBeenCalledWith(pushes[0][2]);

    cleanup();
    const free = mount({ "/curve/rgb": FOUR });
    await fireEvent.click(free.view.getByRole("switch", { name: name("edit.curve.monotone_lock") }));
    expect(free.pushes).toEqual([]);
    await fireEvent.pointerDown(free.dots()[2], { button: 0, ...at(128, 140) });
    await fireEvent.pointerMove(free.graph, at(128, 20));
    expect(free.points()[2][1]).toBeCloseTo(v(20), 9);
  });

  it("TC-UNIT-DEVUI-013 draws the samples of curve_sample within 0.5 px, at most once a frame", async () => {
    const { view, graph, dots, channel } = mount({ "/curve/rgb": FOUR, "/curve/lift_blacks": 20 });
    await vi.advanceTimersByTimeAsync(20);
    expect(sampled).toHaveLength(1);
    expect(sampled[0]).toMatchObject({
      rgb: FOUR,
      lift_blacks: 20,
      parametric: { highlights: 0, lights: 0, darks: 0, shadows: 0, splits: [0.25, 0.5, 0.75] },
    });
    const drawn = () =>
      [...view.container.querySelector("[data-line]")!.getAttribute("d")!.matchAll(/[ML]([\d.]+) ([\d.]+)/g)].map(
        ([, x, y]) => [Number(x), Number(y)],
      );
    expect(drawn()).toHaveLength(257);
    drawn().forEach(([x, y], i) => {
      expect(x).toBe(i);
      expect(Math.abs(y - (256 - engine[i] * 256))).toBeLessThanOrEqual(0.5);
    });

    await fireEvent.pointerDown(dots()[1], { button: 0, ...at(64, 64) });
    for (let i = 1; i <= 5; i++) await fireEvent.pointerMove(graph, at(64 + i, 64));
    await vi.advanceTimersByTimeAsync(20);
    expect(sampled).toHaveLength(2);
    expect((sampled[1].rgb as Point[])[1][0]).toBeCloseTo(v(69), 9);
    await fireEvent.pointerUp(graph, at(69, 64));

    // A channel is drawn alone, so its points lie on the line.
    await channel("b");
    await vi.advanceTimersByTimeAsync(20);
    expect(sampled.at(-1)).toEqual({ b: [[0, 0], [1, 1]] });
    expect(linePath([])).toBe("");
  });

  it("TC-UNIT-DEVUI-014 keyboard only: ↑ ×5, Shift+→, Delete; the end points stay", async () => {
    const { dots, points, history } = mount({ "/curve/rgb": FOUR });
    dots()[1].focus();
    for (let i = 0; i < 5; i++) await fireEvent.keyDown(dots()[1], { key: "ArrowUp" });
    expect(points()[1][1]).toBeCloseTo(v(69), 9);
    expect(dots()[1].getAttribute("aria-valuetext")).toBe("Điểm 2: vào 64, ra 69");
    expect(history()).toBe(1);
    await fireEvent.keyDown(dots()[1], { key: "ArrowRight", shiftKey: true });
    expect(points()[1][0]).toBeCloseTo(v(74), 9);
    dots()[2].focus();
    await fireEvent.keyDown(dots()[2], { key: "Delete" });
    expect(points()).toHaveLength(3);
    for (const i of [0, 2]) await fireEvent.keyDown(dots()[i], { key: "Delete" });
    expect(points()).toHaveLength(3);
  });

  it("TC-UNIT-DEVUI-014 valuetext follows the locale", async () => {
    await setLocale("en");
    const { dots } = mount({ "/curve/rgb": [[0, 0], [v(64), v(69)], [1, 1]] });
    expect(dots()[1].getAttribute("aria-valuetext")).toBe("Point 2: in 64, out 69");
  });

  it("TC-UNIT-DEVUI-014 Insert, + and the button add between the point and the next one, and focus it", async () => {
    const { view, dots, points } = mount({ "/curve/rgb": FOUR });
    dots()[1].focus();
    await fireEvent.keyDown(dots()[1], { key: "Insert" });
    await vi.advanceTimersByTimeAsync(0);
    expect(points()[2]).toEqual([(FOUR[1][0] + FOUR[2][0]) / 2, (FOUR[1][1] + FOUR[2][1]) / 2]);
    expect(document.activeElement).toBe(dots()[2]);
    await fireEvent.keyDown(dots()[2], { key: "+" });
    expect(points()).toHaveLength(6);
    await fireEvent.click(view.getByRole("button", { name: name("edit.curve.add_point") }));
    expect(points()).toHaveLength(7);
    // The last point has no next one: the segment before it is split.
    await vi.advanceTimersByTimeAsync(0);
    dots()[6].focus();
    await fireEvent.keyDown(dots()[6], { key: "Insert" });
    expect(points()).toHaveLength(8);
    expect(points()[7]).toEqual([1, 1]);
  });

  it("back on the diagonal the channel is stored as default, so the node is skipped", async () => {
    const { dots, pushes } = mount();
    await fireEvent.keyDown(dots()[0], { key: "ArrowUp" });
    await fireEvent.keyDown(dots()[0], { key: "ArrowDown" });
    expect(pushes.map(([, p]) => p)).toEqual([[[0, UNIT], [1, 1]], null]);
  });

  it("split handles: drag, keys and reset", async () => {
    const { view, store, pushes, history } = mount();
    const label = name("edit.curve.param_splits");
    const handle = (i: number) => view.getByRole("slider", { name: `${label} ${i}` });
    const strip = view.container.querySelector<HTMLElement>("[data-splits]")!;
    strip.getBoundingClientRect = () => ({ left: 0, width: 200 }) as DOMRect;
    await fireEvent.pointerDown(handle(1), { button: 0, clientX: 50 });
    await fireEvent.pointerMove(handle(1), { clientX: 60 });
    await fireEvent.pointerUp(handle(1), { clientX: 60 });
    expect(store.get(SPLITS)).toEqual([0.3, 0.5, 0.75]);
    await fireEvent.keyDown(handle(3), { key: "ArrowRight" });
    await fireEvent.keyDown(handle(3), { key: "ArrowRight", shiftKey: true });
    expect(store.get(SPLITS)).toEqual([0.3, 0.5, 0.86]);
    expect(history()).toBe(2);
    await fireEvent.keyDown(handle(2), { key: "Delete" });
    expect(pushes.at(-1)).toEqual([SPLITS, null, undefined]);
  });

  it("the parametric and Fade sliders come from the catalog", async () => {
    const { view, pushes } = mount();
    for (const key of ["param_highlights", "param_lights", "param_darks", "param_shadows", "lift_blacks"] as const) {
      await fireEvent.keyDown(view.getByRole("slider", { name: name(`edit.curve.${key}`) }), { key: "ArrowUp" });
    }
    expect(pushes.map(([p, value]) => [p, value])).toEqual([
      ["/curve/parametric/highlights", 1],
      ["/curve/parametric/lights", 1],
      ["/curve/parametric/darks", 1],
      ["/curve/parametric/shadows", 1],
      ["/curve/lift_blacks", 1],
    ]);
  });

  it("no tooltip while dragging; the readout is enlarged", async () => {
    const { view, graph } = mount();
    await fireEvent.pointerEnter(graph);
    await fireEvent.pointerDown(graph, { button: 0, ...at(100, 100) });
    vi.advanceTimersByTime(2000);
    expect(document.querySelector('[role="tooltip"]')).toBeNull();
    expect(view.container.querySelector(".dragging")).not.toBeNull();
    await fireEvent.pointerUp(graph, at(100, 100));
    expect(view.container.querySelector(".dragging")).toBeNull();
  });

  it("disabled: nothing patches", async () => {
    const { view, graph, dots, pushes } = mount({ "/curve/rgb": FOUR }, { disabled: true });
    await click(graph, 200, 220);
    await click(dots()[1], 64, 64);
    await fireEvent.dblClick(graph);
    for (const key of ["ArrowUp", "Insert", "Delete"]) await fireEvent.keyDown(dots()[1], { key });
    for (const key of ["edit.curve.add_point", "edit.curve.reset_channel"] as const)
      await fireEvent.click(view.getByRole("button", { name: name(key) }));
    await fireEvent.keyDown(view.getByRole("slider", { name: `${name("edit.curve.param_splits")} 1` }), {
      key: "ArrowUp",
    });
    expect(pushes).toEqual([]);
  });

  it("axe: no violation", async () => {
    vi.useRealTimers();
    const { view } = mount({ "/curve/rgb": FOUR });
    // jsdom has no layout, so contrast cannot be measured here.
    const rules = { "color-contrast": { enabled: false }, region: { enabled: false } };
    expect((await axe.run(view.container, { rules })).violations.map((x) => x.id)).toEqual([]);
  });
});
