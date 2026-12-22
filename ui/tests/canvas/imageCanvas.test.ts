import { cleanup, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../locales/vi.json";
import ImageCanvas from "../../src/lib/canvas/ImageCanvas.svelte";
import type { FrameMeta, FrameSource } from "../../src/lib/canvas/frames";
import { cssToImage, type ViewTransform } from "../../src/lib/canvas/transform";
import { zoomPreset } from "../../src/lib/canvas/zoom";
import { setLocale } from "../../src/lib/i18n";

type Listener = (e: { payload: unknown }) => void;
const tauri = vi.hoisted(() => ({ listeners: new Map<string, Set<unknown>>() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: unknown) => {
    const set = tauri.listeners.get(name) ?? new Set();
    tauri.listeners.set(name, set.add(cb));
    return () => set.delete(cb);
  },
}));
const emit = (name: string, payload: unknown) =>
  tauri.listeners.get(name)?.forEach((cb) => (cb as Listener)({ payload }));

/** Records what reaches the GPU; jsdom has no WebGL. */
function fakeGl() {
  const log = { uploads: [] as number[], draws: 0, clears: 0, rects: [] as number[][], mag: [] as number[] };
  const special: Record<string, unknown> = {
    TEXTURE_MAG_FILTER: "mag",
    NEAREST: "nearest",
    LINEAR: "linear",
    getShaderParameter: () => true,
    getProgramParameter: () => true,
    getUniformLocation: (_p: unknown, name: string) => name,
    texParameteri: (_t: unknown, name: unknown, v: number) => name === "mag" && log.mag.push(v),
    texImage2D: (...a: unknown[]) => log.uploads.push((a.at(-1) as Uint8Array)[0]),
    texSubImage2D: (...a: unknown[]) => log.uploads.push((a.at(-1) as Uint8Array)[0]),
    uniform4f: (_l: unknown, ...rect: number[]) => log.rects.push(rect),
    clear: () => log.clears++,
    drawArrays: () => log.draws++,
  };
  const gl = new Proxy(special, { get: (o, k: string) => o[k] ?? (/^[A-Z0-9_]+$/.test(k) ? k : () => ({})) });
  return { gl, log };
}

class FakeSource implements FrameSource {
  #cb: ((meta: FrameMeta, px: Uint8Array) => void) | null = null;
  async start(cb: (meta: FrameMeta, px: Uint8Array) => void) {
    this.#cb = cb;
  }
  stop() {
    this.#cb = null;
  }
  get running() {
    return this.#cb !== null;
  }
  send(gen: number, over: Partial<FrameMeta> = {}) {
    this.#cb?.({ sessionId: "s1", gen, version: 1, w: 2, h: 1, level: 0, ...over }, new Uint8Array(8).fill(gen));
  }
}

let fake: ReturnType<typeof fakeGl>;
let resize: (w: number, h: number) => void;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] });
  tauri.listeners.clear();
  fake = fakeGl();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((() => fake.gl) as never);
  vi.stubGlobal("devicePixelRatio", 1.5);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(cb: (entries: unknown[]) => void) {
        resize = (w, h) => cb([{ devicePixelContentBoxSize: [{ inlineSize: w, blockSize: h }] }]);
      }
      observe() {}
      disconnect() {}
    },
  );
});
afterEach(async () => {
  cleanup();
  await setLocale("vi");
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function mount() {
  const source = new FakeSource();
  const bound = fromStore(writable<ViewTransform | undefined>()); // reactive, like a parent's bind:view
  const props = {
    sessionId: "s1",
    source,
    imageW: 6000,
    imageH: 4000,
    get view() {
      return bound.current;
    },
    set view(v) {
      bound.current = v;
    },
  };
  const { container, rerender, unmount } = render(ImageCanvas, { props });
  await tick();
  resize(1800, 1200);
  await frame();
  const canvas = container.querySelector("canvas")!;
  return {
    source,
    canvas,
    container,
    rerender,
    unmount,
    status: () => container.querySelector('[aria-live="polite"]')!.textContent!.trim(),
    view: () => bound.current!,
    setView: (v: ViewTransform) => ((bound.current = v), tick()),
  };
}
const frame = () => vi.advanceTimersByTimeAsync(20);

describe("ImageCanvas", () => {
  // TC-UNIT-VIEW-001
  it("shows only gen 12 out of 10, 12, 11 and another session", async () => {
    const { source } = await mount();
    source.send(10);
    source.send(12);
    await frame();
    source.send(11);
    await frame();
    source.send(99, { sessionId: "s2" });
    await frame();
    expect(fake.log.uploads).toEqual([12]);
  });

  it("switching session drops the old image and stops the old source", async () => {
    const { source, rerender } = await mount();
    source.send(12);
    await frame();
    const next = new FakeSource();
    const draws = fake.log.draws;
    await rerender({ sessionId: "s2", source: next });
    await frame();
    expect(source.running).toBe(false);
    expect(fake.log.draws).toBe(draws); // cleared, nothing drawn
    next.send(1, { sessionId: "s2" }); // a new session restarts its gen
    await frame();
    expect(fake.log.uploads).toEqual([12, 1]);
  });

  // REQ-U04-02, REQ-U04-03
  it("sizes the backing store in device pixels and redraws a new view without a new frame", async () => {
    const { source, canvas, view, setView } = await mount();
    expect([canvas.width, canvas.height]).toEqual([1800, 1200]);
    expect(view()).toMatchObject({ canvasCssW: 1200, canvasCssH: 800, dpr: 1.5, scale: 0.2 });
    source.send(1);
    await frame();
    expect(fake.log.rects.at(-1)).toEqual([0, 0, 1, 1]);
    expect(fake.log.mag.at(-1)).toBe("linear");

    await setView(zoomPreset(view(), "actual"));
    await frame();
    expect(fake.log.uploads).toEqual([1]);
    expect(fake.log.mag.at(-1)).toBe("nearest");
    const [x0, , x1] = fake.log.rects.at(-1)!;
    expect((x1 - x0) * 1800).toBeCloseTo(6000, 6); // 1 image px = 1 device px
  });

  it("aligns to whole device pixels at 100 % so NEAREST never samples between texels", async () => {
    const { source, view, setView } = await mount();
    resize(1801, 1201);
    source.send(1);
    await setView(zoomPreset(view(), "actual"));
    await frame();
    const [x0, y0] = fake.log.rects.at(-1)!;
    expect(Math.abs(x0 * 1801 - Math.round(x0 * 1801))).toBeLessThan(1e-6);
    expect(Math.abs(y0 * 1201 - Math.round(y0 * 1201))).toBeLessThan(1e-6);
  });

  it("draws a roi frame over the full image, at its place in the image", async () => {
    const { source } = await mount();
    source.send(1);
    source.send(2, { roi: { x: 3000, y: 2000, w: 1500, h: 1000 } });
    await frame();
    const [full, detail] = fake.log.rects.slice(-2);
    expect(full).toEqual([0, 0, 1, 1]);
    [0.5, 0.5, 0.75, 0.75].forEach((v, i) => expect(detail[i]).toBeCloseTo(v, 9));
  });

  it("refits on resize at Fit, and keeps the zoom and centre otherwise", async () => {
    const { view, setView } = await mount();
    resize(900, 600);
    await tick();
    expect(view().scale).toBeCloseTo(0.1, 9);
    await setView(zoomPreset(view(), "actual"));
    resize(1800, 1200);
    await tick();
    expect(view().scale).toBeCloseTo(1 / 1.5, 9);
    const [u, v] = cssToImage(view(), 600, 400);
    expect(u).toBeCloseTo(3000, 6);
    expect(v).toBeCloseTo(2000, 6);
  });

  // TC-UNIT-VIEW-014
  it("keeps the last frame and announces loading after gpu_lost, until a new frame", async () => {
    const { source, status } = await mount();
    source.send(1);
    await frame();
    const { clears, draws } = fake.log;
    emit("dev://degraded", { sessionId: "s2", reason: "gpu_lost" });
    emit("dev://degraded", { sessionId: "s1", reason: "low_memory" });
    await vi.advanceTimersByTimeAsync(3000);
    expect(status()).toBe("");
    emit("dev://degraded", { sessionId: "s1", reason: "gpu_lost" });
    await vi.advanceTimersByTimeAsync(3000);
    expect(status()).toBe(viJson.common.canvas.loading);
    expect(fake.log.clears - clears).toBe(fake.log.draws - draws); // no clear without the image
    source.send(2);
    await frame();
    expect(status()).toBe("");
    expect(fake.log.uploads).toEqual([1, 2]);
  });

  it("announces loading when a render brings no frame for more than 1 s", async () => {
    const { source, status } = await mount();
    source.send(1);
    await frame();
    const rendering = () => emit("dev://render-state", { sessionId: "s1", state: "rendering" });
    rendering();
    await vi.advanceTimersByTimeAsync(900);
    source.send(2);
    rendering();
    await vi.advanceTimersByTimeAsync(600);
    rendering(); // later requests do not postpone the deadline
    expect(status()).toBe("");
    await vi.advanceTimersByTimeAsync(500);
    expect(status()).toBe(viJson.common.canvas.loading);
  });

  it("restores the last frame after the WebGL context is lost", async () => {
    const { source, canvas, status } = await mount();
    source.send(7);
    await frame();
    const lost = new Event("webglcontextlost", { cancelable: true });
    canvas.dispatchEvent(lost);
    expect(lost.defaultPrevented).toBe(true); // otherwise the browser never restores it
    await tick();
    expect(status()).toBe(viJson.common.canvas.loading);
    const { draws } = fake.log;
    canvas.dispatchEvent(new Event("webglcontextrestored"));
    await frame();
    expect(fake.log.uploads).toEqual([7, 7]);
    expect(fake.log.draws).toBe(draws + 1);
    expect(status()).toBe("");
  });

  // TC-UNIT-VIEW-015 (phần canvas; separator, focus phím và help-key ở T-U04-04/-07)
  it("is an image whose label follows zoom and locale", async () => {
    const { canvas, container, view, setView } = await mount();
    expect(canvas.getAttribute("role")).toBe("img");
    expect(canvas.getAttribute("aria-label")).toBe("Ảnh đang chỉnh, 30 %");
    await setView(zoomPreset(view(), "actual"));
    expect(canvas.getAttribute("aria-label")).toBe("Ảnh đang chỉnh, 100 %");
    await setLocale("en");
    await tick();
    expect(canvas.getAttribute("aria-label")).toBe("Photo being edited, 100%");
    vi.useRealTimers();
    const { violations } = await axe.run(container, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });

  it("releases listeners and the source on unmount", async () => {
    const { source, unmount } = await mount();
    unmount();
    await vi.advanceTimersByTimeAsync(0);
    expect(source.running).toBe(false);
    expect([...tauri.listeners.values()].every((s) => s.size === 0)).toBe(true);
  });
});
