import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../locales/vi.json";
import { compareStore } from "../../src/lib/canvas/compare/compareStore.svelte";
import type { FrameMeta, FrameSource } from "../../src/lib/canvas/frames";
import ImageCanvas, { compareShortcuts } from "../../src/lib/canvas/ImageCanvas.svelte";
import { cssToImage, type ViewTransform } from "../../src/lib/canvas/transform";
import { panBy, zoomPreset } from "../../src/lib/canvas/zoom";
import { createShortcutRegistry } from "../../src/lib/shell/registry/shortcuts";

const ipc = vi.hoisted(() => ({ calls: [] as [string, Record<string, unknown>][] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (cmd: string, args: Record<string, unknown>) => void ipc.calls.push([cmd, args]),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

/** jsdom has no WebGL: record which texture is drawn under which viewport and scissor. */
function fakeGl() {
  const log = { draws: [] as { px: number; box: number[]; clip: number[] }[] };
  let bound: { px?: number } = {};
  let box: number[] = [];
  let clip: number[] = [];
  const upload = (...a: unknown[]) => (bound.px = (a.at(-1) as Uint8Array)[0]);
  const special: Record<string, unknown> = {
    getShaderParameter: () => true,
    getProgramParameter: () => true,
    createTexture: () => ({}),
    bindTexture: (_t: unknown, tex: { px?: number }) => (bound = tex),
    texImage2D: upload,
    texSubImage2D: upload,
    viewport: (...a: number[]) => (box = a),
    scissor: (...a: number[]) => (clip = a),
    drawArrays: () => log.draws.push({ px: bound.px!, box, clip }),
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
  send(gen: number, variant: "after" | "before", value = gen) {
    this.#cb?.({ sessionId: "s1", gen, version: 1, w: 2, h: 1, level: 0, variant }, new Uint8Array(8).fill(value));
  }
}

let fake: ReturnType<typeof fakeGl>;
let resize: (w: number, h: number) => void;
let images = 0;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] });
  ipc.calls.length = 0;
  fake = fakeGl();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((() => fake.gl) as never);
  vi.stubGlobal("devicePixelRatio", 1);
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
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const BEFORE = 100;
const AFTER = 200;
const frame = () => vi.advanceTimersByTimeAsync(20);

async function mount(extra: Record<string, unknown> = {}) {
  const source = new FakeSource();
  const bound = fromStore(writable<ViewTransform | undefined>());
  const imageId = `img-${++images}`;
  const inRetouch = fromStore(writable(false)); // reactive, như module đổi ở component cha
  const props = {
    sessionId: "s1",
    imageId,
    source,
    imageW: 6000,
    imageH: 4000,
    ...extra,
    get retouch() {
      return inRetouch.current;
    },
    get view() {
      return bound.current;
    },
    set view(v) {
      bound.current = v;
    },
  };
  const { container, component, rerender } = render(ImageCanvas, { props });
  await tick();
  resize(1200, 800);
  await frame();
  source.send(1, "after", AFTER);
  await frame();
  const $ = <T extends Element = HTMLElement>(sel: string) => container.querySelector<T>(sel);
  return {
    source,
    component,
    container,
    rerender,
    imageId,
    inRetouch,
    $,
    view: () => bound.current!,
    setView: (v: ViewTransform) => ((bound.current = v), tick()),
    labels: () => [...container.querySelectorAll(".compare-label")].map((e) => e.textContent),
    /** Lớp ảnh của khung hình gần nhất (một lần vẽ lại). */
    async drawn() {
      fake.log.draws.length = 0;
      bound.current = { ...bound.current! };
      await tick();
      await frame();
      return [...fake.log.draws];
    },
  };
}

const sent = (cmd: string) => ipc.calls.filter(([c]) => c === cmd).map(([, a]) => a);
const modes = () => sent("dev_compare_set").map((a) => a.mode);
const FULL = [0, 0, 1200, 800];

describe("compare: hold \\", () => {
  function registry(component: { act(a: "peek" | "split" | "orientation"): void }) {
    const r = createShortcutRegistry((k) => k);
    compareShortcuts(
      () => component,
      () => "edit",
    ).forEach((a) => r.register(a));
    const press = (code: string, inTextInput = false, shiftKey = false) => {
      const e = new KeyboardEvent("keydown", { code, shiftKey, bubbles: true, cancelable: true });
      window.dispatchEvent(e); // canvas ghi nhớ phím đang giữ trước khi shell dispatch
      return r.dispatch(e, { module: "edit", inTextInput, composing: false });
    };
    return press;
  }
  const release = (code: string) => fireEvent.keyUp(window, { code });

  // TC-UNIT-VIEW-006
  it("shows the prepared before frame while held, then the edit again, with no param change", async () => {
    const c = await mount();
    await vi.advanceTimersByTimeAsync(499);
    c.source.send(2, "before", BEFORE);
    expect(modes()).not.toContain("show");
    await vi.advanceTimersByTimeAsync(600);
    expect(modes()).toEqual(["prepare"]);
    expect((await c.drawn()).map((d) => d.px)).toEqual([AFTER]);
    expect(c.labels()).toEqual([]);

    const press = registry(c.component);
    expect(press("Backslash")).toBe(true);
    await tick();
    await frame();
    expect((await c.drawn()).map((d) => d.px)).toEqual([BEFORE]);
    expect(c.labels()).toEqual([viJson.common.compare.label.before]);
    expect(modes()).toEqual(["prepare", "show"]);

    release("Backslash");
    await tick();
    await frame();
    expect((await c.drawn()).map((d) => d.px)).toEqual([AFTER]);
    expect(c.labels()).toEqual([]);
    expect(modes()).toEqual(["prepare", "show", "prepare"]);
    expect(sent("dev_set_params")).toEqual([]);
  });

  it("ends the peek when the window loses focus, and ignores \\ in a text input", async () => {
    const c = await mount();
    const press = registry(c.component);
    expect(press("Backslash", true)).toBe(false);
    expect(compareStore.get(c.imageId).peek).toBe(false);
    press("Backslash");
    expect(compareStore.get(c.imageId).peek).toBe(true);
    await fireEvent.blur(window);
    expect(compareStore.get(c.imageId).peek).toBe(false);
  });

  it("does not prepare by itself on tier C", async () => {
    await mount({ tierC: true });
    await vi.advanceTimersByTimeAsync(2000);
    expect(modes()).toEqual([]);
  });

  it("toggles split with Y and the orientation with Shift+Y", async () => {
    const c = await mount();
    const press = registry(c.component);
    press("KeyY");
    expect(compareStore.get(c.imageId)).toMatchObject({ mode: "split", orientation: "vertical" });
    press("KeyY", false, true);
    expect(compareStore.get(c.imageId).orientation).toBe("horizontal");
    press("KeyY");
    expect(compareStore.get(c.imageId).mode).toBe("off");
  });
});

describe("compare: split", () => {
  async function split() {
    const c = await mount();
    c.source.send(2, "before", BEFORE);
    c.component.act("split");
    await tick();
    await frame();
    return c;
  }

  // TC-UNIT-VIEW-007
  it("clips the before frame to one side of the divider over the same viewport", async () => {
    const c = await split();
    expect(await c.drawn()).toEqual([
      { px: AFTER, box: FULL, clip: [600, 0, 600, 800] },
      { px: BEFORE, box: FULL, clip: [0, 0, 600, 800] },
    ]);
    expect(c.labels()).toEqual([viJson.common.compare.label.before, viJson.common.compare.label.after]);
    c.component.act("orientation");
    await tick();
    await frame();
    expect((await c.drawn())[1].clip).toEqual([0, 400, 1200, 400]); // trên = Gốc (GL tính y từ dưới)
  });

  it("moves the divider by keyboard and drag without asking the core for a render", async () => {
    const c = await split();
    const bar = c.$('[role="separator"]')!;
    (bar as HTMLElement).setPointerCapture = () => {};
    expect(bar.getAttribute("tabindex")).toBe("0");
    expect(bar.getAttribute("aria-orientation")).toBe("vertical");
    expect(bar.getAttribute("aria-valuenow")).toBe("50");
    const calls = ipc.calls.length;
    const key = async (k: string, shiftKey = false) => {
      const e = new KeyboardEvent("keydown", { key: k, shiftKey, bubbles: true, cancelable: true });
      bar.dispatchEvent(e);
      await tick();
      return e.defaultPrevented; // nên canvas không pan theo
    };
    expect(await key("ArrowRight")).toBe(true);
    expect(bar.getAttribute("aria-valuenow")).toBe("51");
    await key("ArrowLeft", true);
    expect(bar.getAttribute("aria-valuenow")).toBe("41");
    for (let i = 0; i < 9; i++) await key("ArrowLeft", true);
    expect(bar.getAttribute("aria-valuenow")).toBe("0");

    bar.parentElement!.getBoundingClientRect = () => ({ left: 100, top: 0, width: 1000, height: 800 }) as DOMRect;
    await fireEvent(bar, new MouseEvent("pointerdown", { button: 0, clientX: 100, bubbles: true }));
    await fireEvent(bar, new MouseEvent("pointermove", { clientX: 400, bubbles: true }));
    await fireEvent(bar, new MouseEvent("pointerup", { bubbles: true }));
    await fireEvent(bar, new MouseEvent("pointermove", { clientX: 900, bubbles: true }));
    expect(bar.getAttribute("aria-valuenow")).toBe("30");
    await frame();
    expect((await c.drawn())[1].clip).toEqual([0, 0, 360, 800]);
    expect(ipc.calls.length).toBe(calls);
  });

  it("applies the clipping overlay to both frames", async () => {
    const c = await split();
    c.component.toggleClipping();
    await tick();
    await frame();
    const drawn = await c.drawn();
    expect(drawn.map((d) => d.px)).toEqual([AFTER, BEFORE, AFTER, BEFORE]);
    expect(drawn[3].clip).toEqual([0, 0, 600, 800]);
  });

  it("offers the before-retouch base only in Retouch, and drops the frame of the old base", async () => {
    const c = await split();
    expect(c.$("select")).toBeNull();
    c.inRetouch.current = true;
    await tick();
    const select = c.$<HTMLSelectElement>("select")!;
    await fireEvent.change(select, { target: { value: "pre_retouch" } });
    await frame();
    expect(sent("dev_compare_set").at(-1)).toMatchObject({ mode: "show", base: "pre_retouch" });
    expect((await c.drawn()).map((d) => d.px)).toEqual([AFTER]);
    expect(c.labels()).toEqual([viJson.common.compare.label.after]);
    c.source.send(3, "before", BEFORE);
    await tick();
    await frame();
    expect(c.labels()).toEqual([viJson.common.compare.label.before_retouch, viJson.common.compare.label.after]);
  });

  it("labels the canvas with the mode and has no serious axe violation", async () => {
    const c = await split();
    expect(c.$('canvas[role="img"]')!.getAttribute("aria-label")).toContain("chia đôi");
    vi.useRealTimers();
    const { violations } = await axe.run(c.container, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
});

// TC-UNIT-VIEW-008
describe("compare: side by side", () => {
  it("draws two equal panes from one view, so zoom and centre stay in sync", async () => {
    const c = await mount();
    c.source.send(2, "before", BEFORE);
    await fireEvent.click(c.$('[data-compare="side_by_side"]')!);
    await frame();
    expect(c.view()).toMatchObject({ canvasCssW: 600, canvasCssH: 800 });
    await c.setView(panBy(zoomPreset(c.view(), "actual"), -120, 40));
    const drawn = await c.drawn();
    expect(drawn.map(({ px, box }) => ({ px, box }))).toEqual([
      { px: BEFORE, box: [0, 0, 600, 800] },
      { px: AFTER, box: [600, 0, 600, 800] },
    ]);
    drawn.forEach((d) => expect(d.clip).toEqual(d.box));
    const [u, v] = cssToImage(c.view(), 300, 400);
    expect([u, v]).toEqual([3120, 1960]);

    c.component.act("orientation");
    await tick();
    await frame();
    expect(c.view()).toMatchObject({ canvasCssW: 1200, canvasCssH: 400 });
    expect((await c.drawn()).map((d) => d.box)).toEqual([
      [0, 400, 1200, 400],
      [0, 0, 1200, 400],
    ]);
  });

  it("can be turned off by flag, keeping split", async () => {
    const c = await mount({ sideBySide: false });
    expect(c.$('[data-compare="side_by_side"]')).toBeNull();
    expect(c.$('[data-compare="split"]')).not.toBeNull();
  });
});

// TC-UNIT-VIEW-009
describe("compare: remembered per image", () => {
  it("restores split 30 % horizontal after visiting another image, without any param write", async () => {
    const c = await mount();
    c.component.act("split");
    c.component.act("orientation");
    compareStore.set(c.imageId, { divider: 0.3 });
    await c.rerender({ imageId: "other", sessionId: "s2" });
    expect(compareStore.get("other")).toMatchObject({ mode: "off", divider: 0.5, orientation: "vertical" });
    await c.rerender({ imageId: c.imageId, sessionId: "s1" });
    await frame();
    expect(compareStore.get(c.imageId)).toMatchObject({ mode: "split", divider: 0.3, orientation: "horizontal" });
    expect(c.$('[role="separator"]')!.getAttribute("aria-valuenow")).toBe("30");
    expect(ipc.calls.map(([cmd]) => cmd).filter((cmd) => cmd !== "dev_compare_set")).toEqual([]);
  });
});
