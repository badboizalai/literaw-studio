// TC-UNIT-DEVUI-018: Crop/Straighten tools and the Crop panel (REQ-U03-27, AC-U03-18, REQ-P10-09, -13, -18).
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import type * as ImageCanvasModule from "../../src/lib/canvas/ImageCanvas.svelte";
import { CanvasToolHost } from "../../src/lib/canvas/tools/CanvasToolHost";
import { fitView } from "../../src/lib/canvas/zoom";
import DevelopWorkspace from "../../src/lib/develop/canvas/DevelopWorkspace.svelte";
import CropPanel from "../../src/lib/develop/panels/CropPanel.svelte";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import {
  createCropTool,
  createStraightenTool,
  dragCrop,
  fitCommitter,
  lockedRatio,
  setCropField,
  straightenAngle,
  type CropControls,
  type CropRect,
} from "../../src/lib/develop/tools/CropTool";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { tTool } from "../../src/lib/i18n";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { mockInvoke } from "../../src/lib/ipc/mock";
import type { ShortcutAction } from "../../src/lib/shell/registry/shortcuts";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const frame = { width: 6000, height: 4000 };
const FIT = { x: 0.1, y: 0.1, w: 0.8, h: 0.8, angleDeg: 0 };

type Args = Record<string, unknown>;
type SetParams = { patch: { geometry: { crop: Args } }; coalesceKey: string | null };

/** A real store and committer on a mocked core. */
function session(initial: Args = {}) {
  const calls: [string, Args][] = [];
  let version = 0;
  const record = (cmd: string, reply: () => unknown) => (args?: Args) => {
    calls.push([cmd, args!]);
    return reply();
  };
  mockInvoke({
    dev_set_params: record("dev_set_params", () => ({ paramsVersion: ++version })),
    geom_fit_crop: record("geom_fit_crop", () => FIT),
    geom_rotate: record("geom_rotate", () => ({ paramsVersion: ++version })),
  });
  const store = new DevelopParamStore("s1", catalog);
  store.edit(new Map(Object.entries(initial)));
  const committer = new ParamCommitter(store, (cb) => queueMicrotask(cb));
  const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);
  const patches = () => sent("dev_set_params") as unknown as SetParams[];
  const crop = (): CropRect => ({
    x: store.get("/geometry/crop/x") as number,
    y: store.get("/geometry/crop/y") as number,
    w: store.get("/geometry/crop/w") as number,
    h: store.get("/geometry/crop/h") as number,
  });
  return { store, committer, calls, sent, patches, crop };
}

const at = (x: number, y: number, w: number, h: number) => ({
  "/geometry/crop/x": x,
  "/geometry/crop/y": y,
  "/geometry/crop/w": w,
  "/geometry/crop/h": h,
});

function canvas() {
  const host = new CanvasToolHost();
  const el = document.body.appendChild(document.createElement("canvas"));
  let view = fitView({ imageW: 6000, imageH: 4000, canvasCssW: 1200, canvasCssH: 800, dpr: 1 });
  host.attach(el, { view: () => view, setView: (v) => (view = v), redraw: () => {} });
  const pointer = (type: string, u: number, v: number) => {
    const [clientX, clientY] = host.toCss(u, v);
    el.dispatchEvent(new PointerEvent(type, { clientX, clientY, button: 0, pointerId: 1, bubbles: true }));
  };
  const key = (code: string) => el.dispatchEvent(new KeyboardEvent("keydown", { code, key: code, bubbles: true }));
  return { host, pointer, key };
}

/** Corners of the crop in frame P pixels, from the top left, clockwise. */
function corners(c: CropRect, angle: number) {
  const r = (angle * Math.PI) / 180;
  const cx = (c.x + c.w / 2) * frame.width;
  const cy = (c.y + c.h / 2) * frame.height;
  const signs = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
  return signs.map(([sx, sy]) => {
    const x = (sx * c.w * frame.width) / 2;
    const y = (sy * c.h * frame.height) / 2;
    return [cx + x * Math.cos(r) - y * Math.sin(r), cy + x * Math.sin(r) + y * Math.cos(r)];
  });
}

const settle = () => new Promise((r) => setTimeout(r, 5));

afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

// TC-UNIT-DEVUI-018
describe("crop geometry", () => {
  const start = { x: 0.25, y: 0.25, w: 0.5, h: 0.5 };
  const free = { frame, angle: 0, ratio: null, constrain: true };

  it("TC-UNIT-DEVUI-018 reads the locked ratio from the aspect enum", () => {
    expect(lockedRatio("4:5", frame)).toBe(0.8);
    expect(lockedRatio("original", frame)).toBe(1.5);
    expect(lockedRatio("free", frame)).toBeNull();
    expect(lockedRatio("custom", frame)).toBeNull();
  });

  it("TC-UNIT-DEVUI-018 every handle keeps 4:5 within 1 image px, inside the frame", () => {
    const moves = [[300, 200], [-700, 450], [5000, 5000], [-5000, -5000]];
    for (const hx of [-1, 0, 1]) {
      for (const hy of [-1, 0, 1]) {
        for (const [dx, dy] of moves) {
          const c = dragCrop(start, [hx, hy], dx, dy, { ...free, ratio: 0.8 });
          expect(Math.abs(c.w * frame.width - c.h * frame.height * 0.8)).toBeLessThan(1);
          expect(Math.min(c.x, c.y)).toBeGreaterThanOrEqual(0);
          expect(Math.min(c.w, c.h)).toBeGreaterThanOrEqual(0.001);
          expect(Math.max(c.x + c.w, c.y + c.h)).toBeLessThanOrEqual(1);
        }
      }
    }
  });

  it("TC-UNIT-DEVUI-018 resizes from the opposite side and slides along the border of the frame", () => {
    const right = dragCrop(start, [1, 0], 600, 999, free);
    expect(right.x).toBeCloseTo(0.25);
    expect(right.w).toBeCloseTo(0.6);
    expect(right.h).toBeCloseTo(0.5);
    const moved = dragCrop(start, [0, 0], 9000, 400, free);
    expect(moved.x).toBeCloseTo(0.5);
    expect(moved.y).toBeCloseTo(0.35);
    expect(moved.w).toBeCloseTo(0.5);
  });

  it("TC-UNIT-DEVUI-018 a rotated crop keeps its anchor corner and stays in the photo while constrained", () => {
    const opts = { ...free, angle: 10 };
    const c = dragCrop(start, [1, 1], 300, 100, opts);
    const before = corners(start, 10)[0];
    const after = corners(c, 10)[0];
    expect(after[0]).toBeCloseTo(before[0], 3);
    expect(after[1]).toBeCloseTo(before[1], 3);
    expect(c.w).toBeGreaterThan(start.w);
    const outside = (r: CropRect) =>
      corners(r, 10).some(([x, y]) => x < -1e-6 || y < -1e-6 || x > frame.width + 1e-6 || y > frame.height + 1e-6);
    expect(outside(dragCrop(start, [1, 1], 5000, 5000, opts))).toBe(false);
    expect(outside(dragCrop(start, [1, 1], 5000, 5000, { ...opts, constrain: false }))).toBe(true);
  });

  it("TC-UNIT-DEVUI-018 a number field changes one side, or both when the ratio is locked", () => {
    const narrow = setCropField(start, "w", 0.4, free);
    expect(narrow.x).toBeCloseTo(0.25);
    expect(narrow.w).toBeCloseTo(0.4);
    expect(narrow.h).toBeCloseTo(0.5);
    const locked = setCropField(start, "h", 0.6, { ...free, ratio: 1.5 });
    expect(locked.h).toBeCloseTo(0.6);
    expect(locked.w).toBeCloseTo(0.6);
    expect(setCropField(start, "x", 0.9, free).x).toBeCloseTo(0.5);
  });

  it("TC-UNIT-DEVUI-018 straighten makes the line level or plumb within 0.1°", () => {
    const p = { u: 0.5, v: 0.5 };
    const from = (degrees: number) => {
      const r = (degrees * Math.PI) / 180;
      return { u: 0.5 + (2000 * Math.cos(r)) / frame.width, v: 0.5 + (2000 * Math.sin(r)) / frame.height };
    };
    for (const tilt of [-44.9, -3.2, -0.05, 0.05, 3.2, 20, 44.9]) {
      for (const angle of [
        straightenAngle(p, from(tilt), frame),
        straightenAngle(from(tilt), p, frame),
        straightenAngle(p, from(tilt + 90), frame),
      ]) {
        expect(Math.abs(angle - tilt)).toBeLessThanOrEqual(0.1);
      }
    }
  });
});

// TC-UNIT-DEVUI-018
describe("canvas tools", () => {
  function tools(initial: Args = {}) {
    const s = session(initial);
    const c = canvas();
    const onpreview = vi.fn();
    const options = {
      sessionId: "s1",
      committer: s.committer,
      host: c.host,
      frame: () => frame,
      crop: s.crop,
      angle: () => s.store.get("/geometry/crop/angle") as number,
      aspect: () => s.store.get("/geometry/crop/aspect"),
      constrain: () => true,
      grid: () => true,
      onpreview,
    };
    return { ...s, ...c, onpreview, options };
  }

  it("TC-UNIT-DEVUI-018 dragging a 4:5 corner previews without a patch and sends one on release", async () => {
    const s = tools({ ...at(0.2, 0.1, 0.4, 0.75), "/geometry/crop/aspect": "4:5" });
    const tool = createCropTool(s.options);
    expect(tool).toMatchObject({ id: "crop", toolKey: "edit.crop.tool", wantsUncropped: true });
    s.host.activate(tool);
    s.pointer("pointerdown", 0.6, 0.85);
    s.pointer("pointermove", 0.55, 0.8);
    s.pointer("pointermove", 0.5, 0.7);
    await settle();
    expect(s.patches()).toEqual([]);
    expect(s.onpreview).toHaveBeenCalledTimes(2);

    s.pointer("pointerup", 0.5, 0.7);
    await waitFor(() => expect(s.patches()).toHaveLength(1));
    const { patch, coalesceKey } = s.patches()[0];
    const { x, y, w, h } = patch.geometry.crop as unknown as CropRect;
    expect(Math.abs(w * 6000 - h * 4000 * 0.8)).toBeLessThan(1);
    expect(x).toBeCloseTo(0.2);
    expect(y).toBeCloseTo(0.1);
    expect(w).toBeLessThan(0.4);
    expect(s.onpreview).toHaveBeenLastCalledWith(null);

    // Its own key: a second quick drag must not merge into the same undo step.
    s.pointer("pointerdown", 0.3, 0.3);
    s.pointer("pointerup", 0.35, 0.35);
    await waitFor(() => expect(s.patches()).toHaveLength(2));
    expect(s.patches()[1].coalesceKey).not.toBe(coalesceKey);
  });

  it("TC-UNIT-DEVUI-018 a click changes nothing and Esc during a drag cancels it", async () => {
    const s = tools(at(0.2, 0.2, 0.5, 0.5));
    s.host.activate(createCropTool(s.options));
    s.pointer("pointerdown", 0.4, 0.4);
    s.pointer("pointerup", 0.4, 0.4);
    s.pointer("pointerdown", 0.4, 0.4);
    s.pointer("pointermove", 0.5, 0.5);
    s.key("Escape");
    s.pointer("pointerup", 0.5, 0.5);
    await settle();
    expect(s.host.active).toBeNull();
    expect(s.onpreview).toHaveBeenLastCalledWith(null);
    expect(s.patches()).toEqual([]);
  });

  it("TC-UNIT-DEVUI-018 draws the frame, 8 handles and the thirds, which can be hidden", () => {
    const s = tools(at(0.2, 0.2, 0.5, 0.5));
    function draw(grid: boolean) {
      const names = ["save", "restore", "beginPath", "closePath", "stroke", "moveTo", "lineTo", "fillRect", "strokeRect"];
      const ctx = Object.fromEntries(names.map((name) => [name, vi.fn()]));
      createCropTool({ ...s.options, grid: () => grid }).draw(
        ctx as unknown as CanvasRenderingContext2D,
        (u, v) => s.host.toCss(u, v),
      );
      return ctx;
    }
    expect(draw(true).fillRect).toHaveBeenCalledTimes(8);
    expect(draw(true).moveTo).toHaveBeenCalledTimes(5); // frame + 4 thirds
    expect(draw(false).moveTo).toHaveBeenCalledTimes(1);
  });

  it("TC-UNIT-DEVUI-018 a horizon tilted 3.2° sets angle −3.2° and the fitted crop in one undo step", async () => {
    const s = tools();
    const tool = createStraightenTool(s.options);
    expect(tool).toMatchObject({ id: "straighten", toolKey: "edit.crop.straighten_tool", wantsUncropped: true });
    s.host.activate(tool);
    const rise = (Math.tan((3.2 * Math.PI) / 180) * 0.6 * 6000) / 4000;
    s.pointer("pointerdown", 0.2, 0.5);
    s.pointer("pointermove", 0.5, 0.45);
    s.pointer("pointerup", 0.8, 0.5 - rise);
    await waitFor(() => expect(s.patches()).toHaveLength(2));
    const [angle, fitted] = s.patches();
    expect(Math.abs((angle.patch.geometry.crop.angle as number) + 3.2)).toBeLessThanOrEqual(0.1);
    expect(s.calls.map(([c]) => c)).toEqual(["dev_set_params", "geom_fit_crop", "dev_set_params"]);
    expect(fitted.patch).toEqual({ geometry: { crop: { x: 0.1, y: 0.1, w: 0.8, h: 0.8 } } });
    expect(angle.coalesceKey).toBeTruthy();
    expect(fitted.coalesceKey).toBe(angle.coalesceKey);
  });

  it("TC-UNIT-DEVUI-018 straighten ignores a click and keeps the crop when not constrained", async () => {
    const s = tools();
    s.host.activate(createStraightenTool({ ...s.options, constrain: () => false }));
    s.pointer("pointerdown", 0.2, 0.5);
    s.pointer("pointerup", 0.202, 0.5);
    await settle();
    expect(s.patches()).toEqual([]);
    s.pointer("pointerdown", 0.2, 0.5);
    s.pointer("pointerup", 0.8, 0.55);
    await waitFor(() => expect(s.patches()).toHaveLength(1));
    expect(s.sent("geom_fit_crop")).toEqual([]);
  });

  it("TC-UNIT-DEVUI-018 fits again when the angle changed during a fit", async () => {
    const s = session();
    const fit = fitCommitter("s1", s.committer, () => true);
    const id = fit.begin("/geometry/crop/angle");
    fit.push("/geometry/crop/angle", 1, id);
    await waitFor(() => expect(s.sent("geom_fit_crop")).toHaveLength(1));
    fit.push("/geometry/crop/angle", 2, id);
    await waitFor(() => expect(s.sent("geom_fit_crop")).toHaveLength(2));
    await fit.end(id);
    expect(s.store.get("/geometry/crop/angle")).toBe(2);
    expect(new Set(s.patches().map((p) => p.coalesceKey))).toEqual(new Set([id]));
  });
});

// TC-UNIT-DEVUI-018
describe("CropPanel", () => {
  function panel(initial: Args = {}, withCanvas = true) {
    const s = session(initial);
    const controls = { active: null, frame, options: { grid: true, constrain: true }, setOption: vi.fn(), toggle: vi.fn() };
    const crop = withCanvas ? controls : undefined;
    const view = render(CropPanel, { catalog, store: s.store, committer: s.committer, crop });
    const button = (key: Parameters<typeof tTool>[0]) => view.getByRole("button", { name: tTool(key, "label") });
    return { ...s, view, controls, button };
  }

  it("TC-UNIT-DEVUI-018 switches the canvas tools", async () => {
    const p = panel();
    await fireEvent.click(p.button("edit.crop.tool"));
    await fireEvent.click(p.button("edit.crop.straighten_tool"));
    expect(p.controls.toggle.mock.calls).toEqual([["crop"], ["straighten"]]);
    await fireEvent.click(p.view.getByRole("checkbox", { name: tTool("edit.crop.grid_overlay", "label") }));
    expect(p.controls.setOption).toHaveBeenCalledWith("grid", false);
  });

  it("TC-UNIT-DEVUI-018 a ratio goes out with its fitted crop as one patch", async () => {
    const p = panel();
    const select = p.view.getByRole("combobox");
    await fireEvent.change(select, { target: { value: "4:5" } });
    await waitFor(() => expect(p.patches()).toHaveLength(1));
    expect(p.sent("geom_fit_crop")).toEqual([{ sessionId: "s1", aspect: 0.8 }]);
    expect(p.patches()[0].patch).toEqual({
      geometry: { crop: { aspect: "4:5", x: 0.1, y: 0.1, w: 0.8, h: 0.8 } },
    });
    await fireEvent.change(select, { target: { value: "free" } });
    await waitFor(() => expect(p.patches()).toHaveLength(2));
    expect(p.patches()[1].patch).toEqual({ geometry: { crop: { aspect: "free" } } });
  });

  it("TC-UNIT-DEVUI-018 number fields crop from the keyboard and keep the locked ratio", async () => {
    const p = panel({ ...at(0.1, 0.1, 0.4, 0.75), "/geometry/crop/aspect": "4:5" });
    const label = tTool("edit.crop.w", "label");
    const value = p.view.getAllByRole("button").find((b) => b.getAttribute("aria-label")?.startsWith(`${label}: `))!;
    await fireEvent.click(value);
    const input = p.view.getByRole("textbox", { name: label });
    await fireEvent.input(input, { target: { value: "32" } });
    await fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(p.patches()).toHaveLength(1));
    const c = p.crop();
    expect(c.w).toBeCloseTo(0.32);
    expect(Math.abs(c.w * 6000 - c.h * 4000 * 0.8)).toBeLessThan(1);
  });

  it("TC-UNIT-DEVUI-018 the angle slider refits the crop under the same undo key", async () => {
    const p = panel();
    const slider = p.view.getByRole("slider", { name: tTool("edit.crop.straighten", "label") });
    await fireEvent.keyDown(slider, { key: "End" });
    await waitFor(() => expect(p.patches()).toHaveLength(2));
    const [first, second] = p.patches();
    expect(first.coalesceKey).toBeTruthy();
    expect(second.coalesceKey).toBe(first.coalesceKey);
  });

  it("TC-UNIT-DEVUI-018 rotates and flips through geom_rotate, after the pending edits", async () => {
    const p = panel();
    p.committer.push("/geometry/crop/w", 0.5);
    for (const key of ["rotate_left", "rotate_right", "flip_h", "flip_v"] as const) {
      await fireEvent.click(p.button(`edit.crop.${key}`));
    }
    await waitFor(() => expect(p.sent("geom_rotate")).toHaveLength(4));
    expect(p.sent("geom_rotate")).toEqual([
      { sessionId: "s1", delta: 270, flipH: false, flipV: false },
      { sessionId: "s1", delta: 90, flipH: false, flipV: false },
      { sessionId: "s1", delta: 0, flipH: true, flipV: false },
      { sessionId: "s1", delta: 0, flipH: false, flipV: true },
    ]);
    expect(p.calls[0][0]).toBe("dev_set_params");
    expect(p.patches()).toHaveLength(1);
  });

  it("TC-UNIT-DEVUI-018 without a canvas the controls that need the frame are off", () => {
    const p = panel({}, false);
    expect((p.button("edit.crop.tool") as HTMLButtonElement).disabled).toBe(true);
    expect((p.view.getByRole("combobox") as HTMLSelectElement).disabled).toBe(true);
  });

  it("TC-UNIT-DEVUI-018 every control has help in vi and en and axe finds nothing serious", async () => {
    const p = panel();
    expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
    expect([...helpRegistry.missing("vi"), ...helpRegistry.missing("en")]).toEqual([]);
    const { violations } = await axe.run(p.view.container, { rules: { region: { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
});

// TC-UNIT-DEVUI-018
describe("in the Develop canvas", () => {
  it("TC-UNIT-DEVUI-018 Shift+C shows frame P with the crop until the tool is left", async () => {
    const framing: unknown[] = [];
    const params = { geometry: { rotate: 90, crop: { x: 0.25, y: 0.25, w: 0.5, h: 0.5, angle: 5 } } };
    mockInvoke({
      dev_open_image: () => ({
        sessionId: "s1", params, paramsVersion: 1, sourceKind: "raw", readonly: false,
        meta: { width: 6000, height: 4000 }, previewInit: { embeddedJpegUrl: "literaw://preview/a/256" },
      }),
      dev_close_image: () => null,
      dev_param_catalog: () => catalog,
      dev_get_params: () => ({ params, paramsVersion: 1, sourceKind: "raw" }),
      geom_set_uncropped: (args) => (framing.push(args!.uncropped), null),
      "plugin:event|listen": () => 1,
      "plugin:event|unlisten": () => null,
    });
    const tauri = window as unknown as { __TAURI_INTERNALS__: object; __TAURI_EVENT_PLUGIN_INTERNALS__: object };
    Object.assign(tauri.__TAURI_INTERNALS__, {
      transformCallback: () => 1, unregisterCallback: () => {}, convertFileSrc: (path: string) => path,
    });
    tauri.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
    // jsdom has no WebGL2: stands in for the canvas and presents one cropped frame.
    let props!: { uncropped: object; tools: CanvasToolHost; onpresent: (frame: object) => void };
    const ImageCanvas = (_anchor: unknown, given: typeof props) => {
      props = given;
      return {};
    };
    const actions: ShortcutAction[] = [];
    let panel: { crop: CropControls } | undefined;
    const view = render(DevelopWorkspace, {
      canvasModule: { default: ImageCanvas, compareShortcuts: () => [] } as unknown as typeof ImageCanvasModule,
      request: { imageId: "a" },
      visible: true,
      register: (next: ShortcutAction[]) => actions.push(...next),
      ondevelop: (next: typeof panel) => (panel = next),
    });
    await waitFor(() => expect(props).toBeDefined());
    props.onpresent({ sessionId: "s1", gen: 1, version: 1, w: 500, h: 750, level: 2, final: true });
    await waitFor(() => expect(panel).toBeDefined());
    const shortcut = actions.find((a) => a.actionId === "edit.crop.tool")!;
    expect(shortcut).toMatchObject({ keys: ["Shift+KeyC"], scope: "edit" });
    expect(shortcut.enabledWhen!()).toBe(true);

    shortcut.run();
    await waitFor(() => expect(framing).toEqual([true]));
    expect(props.tools.active?.id).toBe("crop");
    expect(panel!.crop.active).toBe("crop");
    // As displayed after the quarter turn.
    expect(panel!.crop.frame).toEqual({ width: 4000, height: 6000 });
    expect(props.uncropped).toEqual({
      width: 4000, height: 6000, crop: { x: 0.25, y: 0.25, w: 0.5, h: 0.5 }, angle: 5,
    });

    panel!.crop.toggle("straighten"); // both tools use frame P: no extra render
    await settle();
    expect(panel!.crop.active).toBe("straighten");
    expect(framing).toEqual([true]);
    panel!.crop.toggle("straighten");
    await waitFor(() => expect(framing).toEqual([true, false]));
    expect(panel!.crop.active).toBeNull();
    view.unmount();
  });
});
