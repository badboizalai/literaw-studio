// Shared Playwright harness for SPEC-U04 canvas E2E tests (real WebGL2 + Tauri IPC/channel stand-in).
import { expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const uiRequire = createRequire(new URL("../../../package.json", import.meta.url));
const axe = uiRequire("axe-core") as { source: string };
const catalog = JSON.parse(readFileSync(new URL("../../../tests/fixtures/param_catalog.raw.json", import.meta.url), "utf8"));

interface Frame {
  w: number;
  h: number;
  rgba: number[];
  level?: number;
}

interface CanvasMockApi {
  sendFrame(frame: Frame): void;
  loseGpu(): void;
  updateMask(version: number): void;
  compareCalls: string[];
  setParamsCalls: unknown[];
  viewportCalls: unknown[];
}

declare global {
  interface Window {
    canvasMock: CanvasMockApi;
    __literawMaskOverlay?: (next: { maskId: string | null; mode: "off" | "red" | "bw" | "color_on_bw" } | undefined) => void;
    axe?: {
      run: () => Promise<{
        violations: { id: string; impact?: string; nodes: { target: string[] }[] }[];
      }>;
    };
  }
}

interface HarnessOpts {
  imageW: number;
  imageH: number;
  autoBefore?: Frame;
}

export async function setupCanvasHarness(page: Page, options: HarnessOpts) {
  await page.route(/\/(thumb|preview)\//, (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
    }),
  );

  await page.addInitScript(
    ({ catalogData, imageW, imageH, autoBefore }) => {
      // Preserve WebGL2 drawing buffer so tests can call readPixels on composited multi-pass frames.
      const origGetContext = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (
        this: HTMLCanvasElement,
        type: string,
        attrs?: Record<string, unknown>,
      ) {
        if (type === "webgl2") {
          return origGetContext.call(this, type, { ...(attrs ?? {}), preserveDrawingBuffer: true });
        }
        return origGetContext.call(this, type, attrs);
      } as typeof origGetContext;

      const callbacks = new Map<number, (value: unknown) => void>();
      const listeners = new Map<number, { event: string; handler: number }>();
      const emit = (name: string, payload: unknown) => {
        for (const [id, entry] of listeners) {
          if (entry.event === name) callbacks.get(entry.handler)?.({ id, payload });
        }
      };

      let handler = 0;
      let index = 0;
      let gen = 0;
      let next = 0;
      let version = 0;
      let maskVersion = 1;
      let beforeSent = false;
      const sessionId = "first";
      const compareCalls: string[] = [];
      const setParamsCalls: unknown[] = [];
      const viewportCalls: unknown[] = [];
      const params: Record<string, unknown> = {};
      const item = { imageId: sessionId, filename: "first.DNG", kind: "raw", w: imageW, h: imageH, rating: 0 };

      const sendFrame = ({ w, h, rgba, level = 0 }: Frame, variant = "after") => {
        gen++;
        const buffer = new ArrayBuffer(32 + w * h * 4);
        const header = new DataView(buffer);
        header.setUint32(0, 0x4c525046, true);
        header.setUint32(4, w, true);
        header.setUint32(8, h, true);
        header.setUint32(12, w * 4, true);
        header.setUint16(16, 1, true);
        header.setUint16(18, 1, true);
        header.setUint32(20, gen, true);
        header.setBigUint64(24, BigInt(version), true);
        new Uint8Array(buffer, 32).set(rgba);
        emit("dev://preview-frame", { sessionId, gen, w, h, version, level, final: true, variant });
        callbacks.get(handler)?.({ index: index++, message: buffer });
      };

      window.canvasMock = {
        sendFrame,
        loseGpu: () => emit("dev://degraded", { sessionId, reason: "gpu_lost" }),
        updateMask: (v) => {
          maskVersion = v;
          emit("dev://mask-state", { sessionId, maskId: "m1", version: v, state: "ready", strokeBytes: 0 });
        },
        compareCalls,
        setParamsCalls,
        viewportCalls,
      };

      Object.assign(window, {
        __TAURI_INTERNALS__: {
          transformCallback: (cb: (value: unknown) => void) => {
            callbacks.set(++next, cb);
            return next;
          },
          unregisterCallback: (id: number) => callbacks.delete(id),
          convertFileSrc: (path: string) => "/" + path,
          invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
            switch (cmd) {
              case "settings_get":
                return {
                  locale: "vi",
                  theme: "dark",
                  ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
                  tooltip: { mode: "off" },
                };
              case "onboarding_get_state":
                return { setupVersion: 1 };
              case "app_get_state":
                return { openSessions: [], runningJobs: [], safeMode: false };
              case "lib_pick_folder":
                return { folderId: "folder", path: "/photos" };
              case "lib_list_images":
                return { items: [item], total: 1 };
              case "dev_open_image": {
                const channel = args.channel as string | { toJSON(): string };
                const serialized = typeof channel === "string" ? channel : channel.toJSON();
                handler = Number(serialized.split("__CHANNEL__:")[1]);
                return {
                  sessionId,
                  params,
                  paramsVersion: version,
                  sourceKind: "raw",
                  readonly: false,
                  meta: { width: imageW, height: imageH },
                  previewInit: { embeddedJpegUrl: "literaw://preview/first/256" },
                };
              }
              case "dev_set_viewport":
                viewportCalls.push(args);
                return null;
              case "dev_compare_set": {
                const mode = String(args.mode);
                compareCalls.push(mode);
                if (autoBefore && (mode === "prepare" || mode === "show") && !beforeSent) {
                  beforeSent = true;
                  sendFrame(autoBefore, "before");
                }
                return null;
              }
              case "mask_get_overlay":
                return `/mask/first/m1.png?v=${maskVersion}`;
              case "geom_view_map":
                return { oToV: [1, 0, 0, 0, 1, 0, 0, 0, 1], crop: { x: 0, y: 0, w: 1, h: 1 }, version: maskVersion };
              case "dev_param_catalog":
                return catalogData;
              case "dev_get_params":
                return { params, paramsVersion: version, sourceKind: "raw" };
              case "dev_set_params": {
                setParamsCalls.push(args);
                Object.assign(params, args.patch ?? {});
                return ++version;
              }
              case "dev_wb_info":
                return { asShot: { tempK: 5500, tint: 0 }, asShotValid: true, auto: null };
              case "dev_list_profiles":
              case "look_list":
              case "preset_list":
                return [];
              case "plugin:event|listen":
                listeners.set(++next, { event: String(args.event), handler: Number(args.handler) });
                return next;
              case "plugin:event|unlisten":
                listeners.delete(Number(args.eventId));
                return null;
              default:
                return null;
            }
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      });
    },
    { catalogData: catalog, ...options },
  );

  await page.goto("/");
  await page.locator("[data-open-folder]").click();
  await expect(page.getByRole("gridcell")).toHaveCount(1);
}

/** Opens the first image in Develop, pushes the initial `after` frame, and waits until WebGL presents it. */
export async function openDevelopCanvas(page: Page, frame: Frame) {
  await page.getByRole("gridcell").first().click();
  await page.keyboard.press("Enter");
  await expect(page.locator("#tab-edit")).toHaveAttribute("aria-selected", "true");
  const canvas = page.locator('#module-edit canvas[role="img"]');
  await expect(canvas).toBeVisible();
  await page.evaluate((f) => window.canvasMock.sendFrame(f), frame);
  await expect(page.locator(".embedded-crossfade img")).toHaveCount(0);
  await waitFrames(page, 2);
  return canvas;
}

/** Wait `n` animation frames so Svelte effects and ImageCanvas `requestAnimationFrame` draws settle. */
export async function waitFrames(page: Page, count = 2) {
  await page.evaluate(
    (n) =>
      new Promise<void>((resolve) => {
        let left = n;
        const step = () => (--left <= 0 ? resolve() : requestAnimationFrame(step));
        requestAnimationFrame(step);
      }),
    count,
  );
}

export interface CanvasSnapshot {
  width: number;
  height: number;
  cssW: number;
  cssH: number;
  dpr: number;
  /** Top-down RGBA8 buffer (`width * height * 4` bytes). */
  data: Uint8Array;
}

/**
 * Reads the full WebGL2 framebuffer of `selector` in top-down `(x, y)` device pixel coordinates.
 */
export async function readWebGlCanvas(page: Page, selector: string): Promise<CanvasSnapshot> {
  await waitFrames(page, 2);
  return page.evaluate((sel) => {
    const el = document.querySelector<HTMLCanvasElement>(sel);
    if (!el) throw new Error(`canvas not found: ${sel}`);
    const gl = el.getContext("webgl2");
    if (!gl) throw new Error(`webgl2 context missing: ${sel}`);
    const { width, height } = el;
    const raw = new Uint8Array(width * height * 4);
    gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, raw);
    // Flip Y from WebGL bottom-left origin to top-left origin.
    const flipped = new Uint8Array(raw.length);
    const rowBytes = width * 4;
    for (let y = 0; y < height; y++) {
      const src = (height - 1 - y) * rowBytes;
      const dst = y * rowBytes;
      flipped.set(raw.subarray(src, src + rowBytes), dst);
    }
    const rect = el.getBoundingClientRect();
    return { width, height, cssW: rect.width, cssH: rect.height, dpr: window.devicePixelRatio, data: flipped };
  }, selector);
}

/** Reads a single device pixel `(x, y)` (top-down) from a `CanvasSnapshot`. */
export function pixelAt(snap: CanvasSnapshot, x: number, y: number): [number, number, number, number] {
  const i = (y * snap.width + x) * 4;
  return [snap.data[i], snap.data[i + 1], snap.data[i + 2], snap.data[i + 3]];
}

/** Injects axe-core into the page (same pattern as `tools/bench/shell/fixture.ts`). */
export async function injectAxe(page: Page) {
  await page.evaluate(axe.source);
}
