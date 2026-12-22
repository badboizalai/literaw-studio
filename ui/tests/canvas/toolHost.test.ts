import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ImageCanvas from "../../src/lib/canvas/ImageCanvas.svelte";
import { CanvasToolHost, type CanvasPointer, type CanvasTool } from "../../src/lib/canvas/tools/CanvasToolHost";
import type { ViewTransform } from "../../src/lib/canvas/transform";
import { fitView, panBy, zoomPreset } from "../../src/lib/canvas/zoom";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

function fakeTool(over: Partial<CanvasTool> = {}) {
  const log: [string, CanvasPointer?][] = [];
  const tool: CanvasTool = {
    id: "wb_picker",
    toolKey: "common.canvas" as CanvasTool["toolKey"],
    cursor: "crosshair",
    onPointerDown: (p) => log.push(["down", p]),
    onPointerMove: (p) => log.push(["move", p]),
    onPointerUp: (p) => log.push(["up", p]),
    onKey: () => false,
    draw: () => {},
    deactivate: () => log.push(["deactivate"]),
    ...over,
  };
  return { tool, log };
}

const pointer = (el: Element, type: string, x: number, y: number) =>
  el.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y, button: 0, pointerId: 1, bubbles: true }));
const key = (el: Element, type: "keydown" | "keyup", code: string) =>
  el.dispatchEvent(new KeyboardEvent(type, { code, key: code, bubbles: true, cancelable: true }));

/** Seeded PRNG (mulberry32), so no fast-check. */
function prng(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function attached(dpr = 1) {
  const host = new CanvasToolHost();
  const el = document.body.appendChild(document.createElement("canvas")); // pointer capture cần đã nối
  let view = fitView({ imageW: 6000, imageH: 4000, canvasCssW: 1200, canvasCssH: 700, dpr });
  const detach = host.attach(el, { view: () => view, setView: (v) => (view = v), redraw: () => {} });
  return { host, el, detach, view: () => view, setView: (v: ViewTransform) => (view = v) };
}

// TC-UNIT-VIEW-012
describe("CanvasToolHost", () => {
  it("maps 50 seeded points within 0.5 image px at Fit/100 %/200 % × DPR 1/1.5/2, panned too", () => {
    const random = prng(12);
    for (const dpr of [1, 1.5, 2]) {
      for (const preset of ["fit", "actual", "double"] as const) {
        const { host, el, view, setView } = attached(dpr);
        setView(panBy(zoomPreset(view(), preset), -137.3, 88.9));
        const { tool, log } = fakeTool();
        host.activate(tool);
        for (let i = 0; i < 50; i++) {
          const [u, v] = [random(), random()];
          const [x, y] = host.toCss(u, v);
          const back = host.toImage(x, y);
          expect(Math.abs(back.u - u) * 6000).toBeLessThanOrEqual(0.5);
          expect(Math.abs(back.v - v) * 4000).toBeLessThanOrEqual(0.5);
          pointer(el, "pointerdown", x, y);
          pointer(el, "pointerup", x, y);
          const [type, p] = log.at(-2)!;
          expect(type).toBe("down");
          expect(Math.abs(p!.u - u) * 6000 * view().scale).toBeLessThanOrEqual(1e-6);
          expect(Math.abs(p!.v - v) * 4000 * view().scale).toBeLessThanOrEqual(1e-6);
        }
      }
    }
  });

  it("pans, and gives the tool nothing, while Space is held", () => {
    const { host, el, view, setView } = attached();
    setView(zoomPreset(view(), "actual"));
    const { tool, log } = fakeTool();
    host.activate(tool);
    const { tx, ty } = view();
    key(el, "keydown", "Space");
    pointer(el, "pointermove", 10, 10);
    pointer(el, "pointerdown", 100, 100);
    pointer(el, "pointermove", 130, 90);
    key(el, "keyup", "Space"); // the drag stays a pan until the button is released
    pointer(el, "pointermove", 140, 80);
    pointer(el, "pointerup", 140, 80);
    expect([view().tx - tx, view().ty - ty]).toEqual([40, -20]);
    expect(log).toEqual([]);
    pointer(el, "pointerdown", 600, 350);
    expect(log.map(([t]) => t)).toEqual(["down"]);
  });

  it("forgets Space on blur", () => {
    const { host, el } = attached();
    const { tool, log } = fakeTool();
    host.activate(tool);
    key(el, "keydown", "Space");
    el.dispatchEvent(new FocusEvent("blur"));
    pointer(el, "pointerdown", 600, 350);
    expect(log.map(([t]) => t)).toEqual(["down"]);
  });

  it("ignores a press outside the image and clamps a drag that leaves it", () => {
    const { host, el } = attached();
    const { tool, log } = fakeTool();
    host.activate(tool);
    pointer(el, "pointerdown", 5, 350); // letterbox
    expect(log).toEqual([]);
    pointer(el, "pointerdown", 600, 350);
    pointer(el, "pointermove", 5000, -50);
    expect(log.at(-1)![1]).toMatchObject({ u: 1, v: 0 });
  });

  it("keeps one active tool: the previous one is deactivated", () => {
    const { host } = attached();
    const first = fakeTool();
    const second = fakeTool();
    const seen: (CanvasTool | null)[] = [];
    host.subscribe((t) => seen.push(t));
    host.activate(first.tool);
    host.activate(first.tool);
    host.activate(second.tool);
    expect(first.log).toEqual([["deactivate"]]);
    expect(host.active).toBe(second.tool);
    host.deactivate();
    expect(second.log).toEqual([["deactivate"]]);
    expect(seen).toEqual([first.tool, second.tool, null]);
  });

  it("exits on Esc unless the tool consumes the key", () => {
    const { host, el } = attached();
    let consume = true;
    host.activate(fakeTool({ onKey: () => consume }).tool);
    key(el, "keydown", "Escape");
    expect(host.active).not.toBeNull();
    consume = false;
    key(el, "keydown", "Escape");
    expect(host.active).toBeNull();
  });
});

// TC-UNIT-VIEW-013
describe("ImageCanvas wantsUncropped", () => {
  let resize: () => void;
  let calls: unknown[][];

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    calls = [];
    const ctx = new Proxy({} as Record<string, unknown>, {
      get: (o, k: string) => o[k] ?? ((...a: unknown[]) => calls.push([k, ...a])),
      set: (o, k: string, v) => (calls.push([k, v]), true),
    });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(((type: string) =>
      type === "2d" ? ctx : null) as never);
    vi.spyOn(console, "error").mockImplementation(() => {}); // no WebGL2 here
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(cb: (entries: unknown[]) => void) {
          resize = () => cb([{ devicePixelContentBoxSize: [{ inlineSize: 1200, blockSize: 800 }] }]);
        }
        observe() {}
        disconnect() {}
      },
    );
  });
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("shows the whole P frame with 60 % dimming outside the crop until the tool exits", async () => {
    const tools = new CanvasToolHost();
    const bound = fromStore(writable<ViewTransform | undefined>());
    const props = {
      sessionId: "s1",
      source: { start: async () => {}, stop: () => {} },
      imageW: 3000,
      imageH: 2000,
      tools,
      uncropped: { width: 6000, height: 4000, crop: { x: 0.25, y: 0.25, w: 0.5, h: 0.5 } },
      get view() {
        return bound.current;
      },
      set view(v) {
        bound.current = v;
      },
    };
    render(ImageCanvas, { props });
    await tick();
    resize();
    const frame = async () => {
      await tick();
      await vi.advanceTimersByTimeAsync(20);
    };
    await frame();
    expect(bound.current).toMatchObject({ imageW: 3000, imageH: 2000 });

    const draw = vi.fn();
    tools.activate(fakeTool({ id: "crop", wantsUncropped: true, draw }).tool);
    calls.length = 0;
    await frame();
    expect(bound.current).toMatchObject({ imageW: 6000, imageH: 4000, scale: 0.2 });
    expect(calls).toContainEqual(["fillStyle", "rgba(0, 0, 0, 0.6)"]);
    expect(calls).toContainEqual(["translate", 600, 400]); // crop centre, CSS px
    expect(calls).toContainEqual(["rect", -300, -200, 600, 400]);
    expect(calls).toContainEqual(["fill", "evenodd"]);
    expect(draw).toHaveBeenCalled();

    tools.deactivate();
    calls.length = 0;
    await frame();
    expect(bound.current).toMatchObject({ imageW: 3000, imageH: 2000 });
    expect(calls.map(([k]) => k)).not.toContain("fill");
  });
});
