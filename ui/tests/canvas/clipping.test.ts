import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ImageCanvas from "../../src/lib/canvas/ImageCanvas.svelte";
import type { FrameMeta, FrameSource } from "../../src/lib/canvas/frames";
import type { ViewTransform } from "../../src/lib/canvas/transform";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

/** Counts GPU calls; jsdom has no WebGL. */
function fakeGl() {
  const log = { draws: 0, clears: 0 };
  const special: Record<string, unknown> = {
    getShaderParameter: () => true,
    getProgramParameter: () => true,
    getUniformLocation: (_p: unknown, name: string) => name,
    drawArrays: () => log.draws++,
    clear: () => log.clears++,
  };
  const gl = new Proxy(special, {
    get: (o, k: string) => o[k] ?? (/^[A-Z0-9_]+$/.test(k) ? k : () => ({})),
  });
  return { gl, log };
}

class FakeSource implements FrameSource {
  async start(cb: (meta: FrameMeta, px: Uint8Array) => void) {
    this.send = (gen: number) => cb({ sessionId: "s1", gen, version: 1, w: 2, h: 1, level: 0 }, new Uint8Array(8).fill(gen));
  }
  stop() {}
  declare send: (gen: number) => void;
}

let fake: ReturnType<typeof fakeGl>;
let resize: (w: number, h: number) => void;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] });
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

const frame = () => vi.advanceTimersByTimeAsync(20);

async function mount() {
  const source = new FakeSource();
  const bound = fromStore(writable<ViewTransform | undefined>());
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
  const { component } = render(ImageCanvas, { props });
  await tick();
  resize(200, 100);
  await frame();
  source.send(1);
  await frame();
  return component as unknown as { toggleClipping: () => void };
}

describe("clipping warning layer", () => {
  // TC-UNIT-VIEW-010
  it("draws the clipping pass only while on, within one frame of toggling", async () => {
    const ui = await mount();
    const base = fake.log.draws; // image layer only
    expect(base).toBeGreaterThan(0);

    ui.toggleClipping();
    await frame();
    expect(fake.log.draws - base).toBe(2); // image + clipping pass

    const afterOn = fake.log.draws;
    ui.toggleClipping();
    await frame();
    expect(fake.log.draws - afterOn).toBe(1); // clipping off: image only, overlay cleared
    expect(fake.log.clears).toBeGreaterThan(0);
  });
});
