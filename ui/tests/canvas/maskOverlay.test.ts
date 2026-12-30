import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ImageCanvas from "../../src/lib/canvas/ImageCanvas.svelte";
import type { FrameMeta, FrameSource } from "../../src/lib/canvas/frames";
import {
  IDENTITY_MAT3,
  MaskOverlayController,
  MaskOverlayRenderer,
  compositeMaskPixel,
  invertMat3,
  mapViewToMask,
  parseCssRgb,
  toColumnMajor,
  type LoadedMask,
  type Mat3,
} from "../../src/lib/canvas/maskOverlay";
import type { CanvasToolHost } from "../../src/lib/canvas/tools/CanvasToolHost";
import { cssToImage, imageToCss, type ViewTransform } from "../../src/lib/canvas/transform";
import type { DevMaskState, GeomViewMap, OverlayMode } from "../../src/lib/ipc/bindings";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

interface FakeGlLog {
  draws: number;
  clears: number;
  r8Uploads: Array<{ w: number; h: number; internalFormat: string; format: string }>;
  uniform1i: Record<string, number>;
  uniformMatrix3fv: Record<string, Float32Array>;
  uniform4f: Record<string, [number, number, number, number]>;
  texParams: Array<[string, string]>;
  pixelStore: Array<[string, number]>;
}

function fakeGl() {
  const log: FakeGlLog = {
    draws: 0,
    clears: 0,
    r8Uploads: [],
    uniform1i: {},
    uniformMatrix3fv: {},
    uniform4f: {},
    texParams: [],
    pixelStore: [],
  };
  const special: Record<string, unknown> = {
    getShaderParameter: () => true,
    getProgramParameter: () => true,
    getUniformLocation: (_p: unknown, name: string) => name,
    drawArrays: () => log.draws++,
    clear: () => log.clears++,
    pixelStorei: (pname: string, param: number) => log.pixelStore.push([pname, param]),
    texParameteri: (_t: string, pname: string, param: string) => log.texParams.push([pname, param]),
    texImage2D: (...args: unknown[]) => {
      if (args[2] === "R8") {
        log.r8Uploads.push({
          w: typeof args[3] === "number" ? args[3] : 0,
          h: typeof args[4] === "number" ? args[4] : 0,
          internalFormat: String(args[2]),
          format: String(args.length >= 9 ? args[6] : args[3]),
        });
      }
    },
    uniform1i: (loc: string, v: number) => {
      log.uniform1i[loc] = v;
    },
    uniformMatrix3fv: (loc: string, _transpose: boolean, v: Float32Array) => {
      log.uniformMatrix3fv[loc] = new Float32Array(v);
    },
    uniform4f: (loc: string, a: number, b: number, c: number, d: number) => {
      log.uniform4f[loc] = [a, b, c, d];
    },
  };
  const gl = new Proxy(special, {
    get: (o, k: string) => o[k] ?? (/^[A-Z0-9_]+$/.test(k) ? k : () => ({})),
  });
  return { gl: gl as unknown as WebGL2RenderingContext, log };
}

function mulMat3Vec(m: Mat3, u: number, v: number): [number, number] {
  const x = m[0] * u + m[1] * v + m[2];
  const y = m[3] * u + m[4] * v + m[5];
  const w = m[6] * u + m[7] * v + m[8];
  return [x / w, y / w];
}

// TC-UNIT-VIEW-011
describe("mask overlay math and compositing (TC-UNIT-VIEW-011)", () => {
  it("inverts o_to_v and aligns frame O masks to frame V within <= 1 CSS px across zooms and pan", () => {
    // Crop [0.25..0.75] x [0.1..0.9] plus mild perspective tilt.
    const oToV: Mat3 = [
      2.0, 0.08, -0.52,
      -0.05, 1.25, -0.11,
      0.04, -0.02, 1.0,
    ];
    const vToO = invertMat3(oToV);
    expect(vToO).not.toBeNull();

    const imageW = 4000;
    const imageH = 3000;
    const radialCenterO: [number, number] = [0.5, 0.5];
    const radialRadiusO = 0.12;
    const [edgeU_V, edgeV_V] = mulMat3Vec(oToV, radialCenterO[0] + radialRadiusO, radialCenterO[1]);

    for (const [zoom, tx, ty, dpr] of [
      [0.37, -120, 45, 1],
      [1.0, -850, -400, 1.5],
      [2.0, -1900, -1100, 2],
    ] as const) {
      const view: ViewTransform = {
        scale: zoom / dpr,
        tx,
        ty,
        imageW,
        imageH,
        canvasCssW: 1200,
        canvasCssH: 800,
        dpr,
      };
      const [cssX, cssY] = imageToCss(view, edgeU_V * imageW, edgeV_V * imageH);
      const [imgX, imgY] = cssToImage(view, cssX, cssY);
      const mappedO = mapViewToMask(vToO!, imgX / imageW, imgY / imageH);
      expect(mappedO).not.toBeNull();
      const [reU_V, reV_V] = mulMat3Vec(oToV, mappedO![0], mappedO![1]);
      const [reCssX, reCssY] = imageToCss(view, reU_V * imageW, reV_V * imageH);
      expect(Math.hypot(reCssX - cssX, reCssY - cssY)).toBeLessThanOrEqual(1);
    }

    // Outside [0, 1]^2 in frame O yields null (alpha = 0).
    const cropOut: Mat3 = [0.5, 0, 0.25, 0, 0.5, 0.25, 0, 0, 1];
    const invCropOut = invertMat3(cropOut)!;
    expect(mapViewToMask(invCropOut, 0.05, 0.5)).toBeNull();
    expect(invertMat3([1, 0, 0, 0, 0, 0, 0, 0, 1])).toBeNull();
    expect(invertMat3([1, null, 0, 0, 1, 0, 0, 0, 1])).toBeNull();

    const col = toColumnMajor([1, 2, 3, 4, 5, 6, 7, 8, 9]);
    expect(Array.from(col)).toEqual([1, 4, 7, 2, 5, 8, 3, 6, 9]);
  });

  it("matches red (0.5*alpha), bw (round(255*alpha)), color_on_bw, and off formulas", () => {
    const img: [number, number, number] = [0.2, 0.6, 0.8];
    const maskColor = parseCssRgb("rgba(255, 59, 59, 0.45)");
    expect(maskColor[0]).toBeCloseTo(1, 5);
    expect(maskColor[1]).toBeCloseTo(59 / 255, 5);
    expect(maskColor[2]).toBeCloseTo(59 / 255, 5);
    expect(parseCssRgb("#ff3b3b")).toEqual(maskColor);

    const alpha = 0.64;
    const red = compositeMaskPixel("red", img, alpha, maskColor);
    const weight = 0.5 * alpha;
    for (let c = 0; c < 3; c++) {
      const expected = img[c] * (1 - weight) + maskColor[c] * weight;
      expect(Math.abs(red[c] - expected)).toBeLessThanOrEqual(1 / 255);
    }

    const bw = compositeMaskPixel("bw", img, alpha, maskColor);
    const expectedGray = Math.round(255 * alpha);
    for (let c = 0; c < 3; c++) {
      expect(Math.abs(Math.round(bw[c] * 255) - expectedGray)).toBeLessThanOrEqual(1);
    }

    const cob0 = compositeMaskPixel("color_on_bw", img, 0, maskColor);
    const luma = 0.2126 * img[0] + 0.7152 * img[1] + 0.0722 * img[2];
    expect(cob0[0]).toBeCloseTo(luma, 5);
    expect(cob0[1]).toBeCloseTo(luma, 5);
    expect(cob0[2]).toBeCloseTo(luma, 5);
    const cob1 = compositeMaskPixel("color_on_bw", img, 1, maskColor);
    expect(cob1).toEqual(img);

    expect(compositeMaskPixel("off", img, alpha, maskColor)).toEqual(img);
  });
});

// TC-UNIT-VIEW-011
describe("MaskOverlayController and MaskOverlayRenderer (TC-UNIT-VIEW-011)", () => {
  it("loads R8 mask by paramsVersion, reloads on dev://mask-state, and drops stale responses", async () => {
    let emitMaskState: ((ev: DevMaskState) => void) | undefined;
    let version = 1;
    const pending = new Map<string, (m: LoadedMask) => void>();
    const onChange = vi.fn();

    const ctrl = new MaskOverlayController("s1", onChange, {
      getOverlayUrl: async (sid, mid) => `literaw://mask/${sid}/${mid}?v=${version}`,
      getViewMap: async () =>
        ({
          oToV: [2, 0, -1, 0, 1, 0, 0, 0, 1],
          crop: { x: 0.5, y: 0, w: 0.5, h: 1 },
          version,
        }) satisfies GeomViewMap,
      loadMask: (url) =>
        new Promise<LoadedMask>((resolve) => {
          pending.set(url, resolve);
        }),
      listenMaskState: async (cb) => {
        emitMaskState = cb;
        return () => {};
      },
    });
    await ctrl.start();

    ctrl.setOverlay("m1", "red");
    await Promise.resolve();
    await Promise.resolve();
    expect(pending.has("literaw://mask/s1/m1?v=1")).toBe(true);

    // Bump paramsVersion before v=1 finishes: v=1 must be ignored once v=2 resolves.
    version = 2;
    emitMaskState!({
      sessionId: "s1",
      version: 2,
      maskId: "m1",
      state: "ok",
      strokeBytes: 0,
      budgetWarn: false,
    });
    await Promise.resolve();
    await Promise.resolve();
    expect(pending.has("literaw://mask/s1/m1?v=2")).toBe(true);

    const v2Mask: LoadedMask = { width: 2, height: 2, data: new Uint8Array([0, 128, 255, 64]) };
    const v1Mask: LoadedMask = { width: 2, height: 2, data: new Uint8Array([10, 10, 10, 10]) };
    pending.get("literaw://mask/s1/m1?v=2")!(v2Mask);
    await Promise.resolve();
    expect(ctrl.mask).toBe(v2Mask);
    expect(ctrl.vToO).toEqual([0.5, 0, 0.5, 0, 1, 0, 0, 0, 1]);
    const callsAfterV2 = onChange.mock.calls.length;

    // Late v=1 resolution must not clobber v=2.
    pending.get("literaw://mask/s1/m1?v=1")!(v1Mask);
    await Promise.resolve();
    expect(ctrl.mask).toBe(v2Mask);
    expect(onChange.mock.calls.length).toBe(callsAfterV2);

    ctrl.setOverlay("m1", "off");
    expect(ctrl.mode).toBe("off");
    expect(onChange.mock.calls.length).toBeGreaterThan(callsAfterV2);
    ctrl.dispose();
  });

  it("uploads R8 texture with LINEAR filtering and passes inverse matrix + mode uniforms", () => {
    const { gl, log } = fakeGl();
    const canvas = document.createElement("canvas");
    vi.spyOn(canvas, "getContext").mockReturnValue(gl);
    const renderer = new MaskOverlayRenderer(canvas);
    const view: ViewTransform = {
      scale: 1,
      tx: 0,
      ty: 0,
      imageW: 100,
      imageH: 100,
      canvasCssW: 100,
      canvasCssH: 100,
      dpr: 1,
    };
    const mask: LoadedMask = { width: 4, height: 4, data: new Uint8Array(16).fill(200) };
    const vToO = invertMat3([2, 0, -1, 0, 1, 0, 0, 0, 1])!;
    const passes = [
      {
        frames: {
          full: { meta: { sessionId: "s1", gen: 1, version: 1, w: 2, h: 2, level: 0 }, px: new Uint8Array(16) },
          detail: null,
        },
        slot: 0 as const,
        box: [0, 0, 100, 100] as [number, number, number, number],
        clip: [0, 0, 100, 100] as [number, number, number, number],
      },
    ];

    renderer.draw(view, 100, 100, passes as never, "red", vToO, mask);
    expect(log.draws).toBe(1);
    expect(log.r8Uploads).toEqual([{ w: 4, h: 4, internalFormat: "R8", format: "RED" }]);
    expect(log.pixelStore).toContainEqual(["UNPACK_ALIGNMENT", 1]);
    expect(log.texParams).toContainEqual(["TEXTURE_MIN_FILTER", "LINEAR"]);
    expect(log.texParams).toContainEqual(["TEXTURE_MAG_FILTER", "LINEAR"]);
    expect(log.uniform1i["u_mode"]).toBe(1);
    expect(Array.from(log.uniformMatrix3fv["u_v_to_o"])).toEqual(Array.from(toColumnMajor(vToO)));

    renderer.draw(view, 100, 100, passes as never, "bw", IDENTITY_MAT3, mask);
    expect(log.uniform1i["u_mode"]).toBe(2);
    expect(log.r8Uploads).toHaveLength(1); // same mask object not re-uploaded

    renderer.draw(view, 100, 100, passes as never, "color_on_bw", IDENTITY_MAT3, mask);
    expect(log.uniform1i["u_mode"]).toBe(3);

    const drawsBeforeOff = log.draws;
    renderer.draw(view, 100, 100, passes as never, "off", IDENTITY_MAT3, mask);
    expect(log.draws).toBe(drawsBeforeOff);
    expect(log.clears).toBeGreaterThan(0);
  });

  it("redraws within one animation frame after a new paramsVersion mask loads", async () => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    try {
      const { gl, log } = fakeGl();
      const canvas = document.createElement("canvas");
      vi.spyOn(canvas, "getContext").mockReturnValue(gl);
      const renderer = new MaskOverlayRenderer(canvas);
      const view: ViewTransform = {
        scale: 1,
        tx: 0,
        ty: 0,
        imageW: 100,
        imageH: 100,
        canvasCssW: 100,
        canvasCssH: 100,
        dpr: 1,
      };
      const passes = [
        {
          frames: {
            full: { meta: { sessionId: "s1", gen: 1, version: 1, w: 2, h: 2, level: 0 }, px: new Uint8Array(16) },
            detail: null,
          },
          slot: 0 as const,
          box: [0, 0, 100, 100] as [number, number, number, number],
          clip: [0, 0, 100, 100] as [number, number, number, number],
        },
      ];
      let raf = 0;
      const schedule = () => {
        raf ||= requestAnimationFrame(() => {
          raf = 0;
          renderer.draw(view, 100, 100, passes as never, ctrl.mode, ctrl.vToO, ctrl.mask);
        });
      };
      let resolveLoad: ((m: LoadedMask) => void) | undefined;
      const ctrl = new MaskOverlayController("s1", schedule, {
        getOverlayUrl: async () => "literaw://mask/s1/m1?v=3",
        getViewMap: async () => ({ oToV: [...IDENTITY_MAT3], crop: { x: 0, y: 0, w: 1, h: 1 }, version: 3 }),
        loadMask: () => new Promise<LoadedMask>((r) => (resolveLoad = r)),
        listenMaskState: async () => () => {},
      });
      ctrl.setOverlay("m1", "red");
      await Promise.resolve();
      await Promise.resolve();
      expect(log.draws).toBe(0);

      resolveLoad!({ width: 2, height: 2, data: new Uint8Array([0, 255, 255, 0]) });
      await Promise.resolve();
      await vi.advanceTimersByTimeAsync(16);
      expect(log.draws).toBe(1);
      ctrl.dispose();
    } finally {
      vi.useRealTimers();
    }
  });
});

// TC-UNIT-VIEW-011
describe("ImageCanvas mask layer ordering and 1-frame update (TC-UNIT-VIEW-011)", () => {
  let resize: (w: number, h: number) => void;

  class FakeSource implements FrameSource {
    async start(cb: (meta: FrameMeta, px: Uint8Array) => void) {
      this.send = (gen: number) => cb({ sessionId: "s1", gen, version: 1, w: 2, h: 1, level: 0 }, new Uint8Array(8).fill(gen));
    }
    stop() {}
    declare send: (gen: number) => void;
  }

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((() => fakeGl().gl) as never);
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

  it("mounts the mask canvas between clipping and tools so handles draw on top of the overlay", async () => {
    const source = new FakeSource();
    const bound = fromStore(writable<ViewTransform | undefined>());
    const fakeTools: Partial<CanvasToolHost> = {
      active: null,
      subscribe: () => () => {},
      attach: () => () => {},
      toCss: (u, v) => [u, v],
    };
    const maskState = fromStore(writable<{ maskId: string | null; mode: OverlayMode }>({ maskId: null, mode: "off" }));

    const { container } = render(ImageCanvas, {
      props: {
        sessionId: "s1",
        source,
        imageW: 600,
        imageH: 400,
        tools: fakeTools as CanvasToolHost,
        get view() {
          return bound.current;
        },
        set view(v) {
          bound.current = v;
        },
        get maskOverlay() {
          return maskState.current;
        },
      },
    });
    await tick();
    resize(200, 100);
    await vi.advanceTimersByTimeAsync(20);
    source.send(1);
    await vi.advanceTimersByTimeAsync(20);

    const canvases = Array.from(container.querySelectorAll("canvas"));
    expect(canvases).toHaveLength(4);
    expect(canvases[0].getAttribute("role")).toBe("img");
    expect(canvases[1].classList.contains("clip")).toBe(true);
    expect(canvases[2].classList.contains("mask")).toBe(true);
    expect(canvases[3].classList.contains("tools")).toBe(true);
  });
});
