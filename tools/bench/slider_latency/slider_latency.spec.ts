// SPEC-U03 T-U03-15 (TC-PERF-DEVUI-001…004).
import { chromium, expect, test, type Page } from "@playwright/test";
import type { ParamsVersion } from "../../../ui/src/lib/ipc/bindings";
import { catalog, openDevelopSession, prepareDevelopSession } from "./developFixture";

const exposure = '[data-panel="edit.basic"] [role="slider"][data-help-key="edit.basic.exposure"]';
const tierBudget = { A: 16, B: 33, C: 60 };

function p95(samples: number[]): number {
  expect(samples.length).toBeGreaterThan(0);
  return [...samples].sort((a, b) => a - b)[Math.ceil(samples.length * 0.95) - 1];
}

async function dragExposure(page: Page, duration: number) {
  const slider = page.locator(exposure);
  await slider.scrollIntoViewIfNeeded();
  const box = await slider.boundingBox();
  if (!box) throw new Error("Exposure slider is hidden");
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width * 0.25, y);
  await page.mouse.down();
  const start = performance.now();
  try {
    let step = 0;
    while (performance.now() - start < duration) {
      const position = Math.abs((step++ % 120) - 60) / 60;
      await page.mouse.move(box.x + box.width * (0.2 + position * 0.6), y);
    }
  } finally {
    await page.mouse.up();
  }
}

interface DragSamples {
  ipc: number[];
  keys: Set<string>;
  longTasks: number[];
  frames: Array<{ inputToDraw: number; receiveToDraw: number; inputToIpc: number }>;
  stop(): Promise<void>;
}

declare global {
  interface Window {
    devDragSamples: DragSamples;
  }
}

async function observeDrag(page: Page, native: boolean) {
  await page.evaluate(async ({ native, exposure }) => {
    const ipc = (window as unknown as {
      __TAURI_INTERNALS__: {
        invoke(cmd: string, args?: Record<string, unknown>, options?: unknown): Promise<unknown>;
        transformCallback(cb: (event: { payload: { gen: number; version: number; variant: string } }) => void): number;
        unregisterCallback(id: number): void;
        callbacks: Map<number, (result: unknown) => void>;
      };
    }).__TAURI_INTERNALS__;
    const invoke = ipc.invoke;
    let inputAt = 0;
    const sends = new Map<number, { inputAt: number; ipcAt: number }>();
    const draws = new Map<number, { receivedAt: number; drawnAt: number }>();
    const frames: DragSamples["frames"] = [];
    const ipcSamples: number[] = [];
    const keys = new Set<string>();
    const longTasks: number[] = [];
    let latest: { generation: number; receivedAt: number } | undefined;
    let uploaded: typeof latest;

    const input = (event: Event) => {
      if (event.target instanceof Element && event.target.closest(exposure)) inputAt = event.timeStamp;
    };
    const types = ["pointerdown", "pointermove", "pointerup"];
    types.forEach((type) => window.addEventListener(type, input, true));

    const collect = (entries: PerformanceEntry[]) => {
      longTasks.push(...entries.filter((entry) => entry.duration > 50).map((entry) => entry.duration));
    };
    const observer = new PerformanceObserver((list) => collect(list.getEntries()));
    observer.observe({ type: "longtask" });

    // ChannelRaw acknowledges after handing pixels to the canvas. On fit-screen
    // with compare off, the next upload/draw on the preview canvas submits the
    // latest accepted generation. Capture the version from the raw event by gen.
    const generationVersions = new Map<number, number>();
    const gl = WebGL2RenderingContext.prototype;
    const { texImage2D, texSubImage2D, drawArrays } = gl;
    function correlate(gen: number) {
      const version = generationVersions.get(gen);
      const send = version === undefined ? undefined : sends.get(version);
      const draw = draws.get(gen);
      if (!send || !draw || draw.drawnAt < send.ipcAt) return;
      frames.push({
        inputToDraw: draw.drawnAt - send.inputAt,
        receiveToDraw: draw.drawnAt - draw.receivedAt,
        inputToIpc: send.ipcAt - send.inputAt,
      });
      draws.delete(gen);
    }
    const fetch = window.fetch;
    let subscription: unknown;
    let listener: number | undefined;
    if (native) {
      // Tauri's invoke/callback properties are read-only. Observe native IPC at
      // its Windows custom protocol boundary without touching the request.
      listener = ipc.transformCallback(({ payload }) => {
        if (payload.variant !== "after") return;
        generationVersions.set(payload.gen, payload.version);
        correlate(payload.gen);
      });
      subscription = await ipc.invoke("plugin:event|listen", {
        event: "dev://preview-frame", target: { kind: "Any" }, handler: listener,
      });
      window.fetch = function (url, init) {
        const ipcAt = performance.now();
        if (typeof url === "string" && /^https?:\/\/ipc\.localhost\//.test(url)) {
          if (url.endsWith("/dev_frame_consumed") && typeof init?.body === "string") {
            const { generation } = JSON.parse(init.body) as { generation: number };
            latest = { generation, receivedAt: ipcAt };
          } else if (url.endsWith("/dev_set_params") && inputAt) {
            const sample = { inputAt, ipcAt };
            ipcSamples.push(ipcAt - inputAt);
            const id = Number(new Headers(init?.headers).get("Tauri-Callback"));
            const callback = ipc.callbacks.get(id);
            if (callback) ipc.callbacks.set(id, (response) => {
              const { paramsVersion } = response as ParamsVersion;
              if (!sends.has(paramsVersion)) sends.set(paramsVersion, sample);
              for (const gen of draws.keys()) if (generationVersions.get(gen) === paramsVersion) correlate(gen);
              callback(response);
            });
          }
        }
        return fetch.call(this, url, init);
      };

      const isPreview = (context: WebGL2RenderingContext) =>
        context.canvas instanceof HTMLCanvasElement && context.canvas.matches('#module-edit canvas[role="img"]');
      gl.texImage2D = function (...args: unknown[]) {
        Reflect.apply(texImage2D, this, args);
        if (isPreview(this)) uploaded = latest;
      };
      gl.texSubImage2D = function (...args: unknown[]) {
        Reflect.apply(texSubImage2D, this, args);
        if (isPreview(this)) uploaded = latest;
      };
      gl.drawArrays = function (...args) {
        drawArrays.apply(this, args);
        if (isPreview(this) && uploaded && uploaded === latest) {
          const { generation, receivedAt } = uploaded;
          draws.set(generation, { receivedAt, drawnAt: performance.now() });
          correlate(generation);
          uploaded = latest = undefined;
        }
      };
    }

    if (!native) {
      ipc.invoke = function (command, args, options) {
        if (command === "dev_set_params" && inputAt) {
          ipcSamples.push(performance.now() - inputAt);
          if (typeof args?.coalesceKey === "string") keys.add(args.coalesceKey);
        }
        return invoke.call(this, command, args, options);
      };
    }

    window.devDragSamples = {
      ipc: ipcSamples, keys, longTasks, frames,
      async stop() {
        collect(observer.takeRecords());
        observer.disconnect();
        types.forEach((type) => window.removeEventListener(type, input, true));
        if (listener === undefined) {
          ipc.invoke = invoke;
        } else {
          window.fetch = fetch;
          Object.assign(gl, { texImage2D, texSubImage2D, drawArrays });
          try {
            await ipc.invoke("plugin:event|unlisten", { event: "dev://preview-frame", eventId: subscription });
          } finally {
            ipc.unregisterCallback(listener);
          }
        }
      },
    };
  }, { native, exposure });
}

async function readDrag(page: Page) {
  // Drain the last committer callback and any long-task observer records.
  return page.evaluate(async () => {
    await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    const { ipc, keys, longTasks, frames, stop } = window.devDragSamples;
    await stop();
    return { ipc, keys: [...keys], longTasks, frames };
  });
}

// TC-PERF-DEVUI-001 (AC-U03-03): input→mock IPC and main-thread long tasks.
test("TC-PERF-DEVUI-001 Exposure drag", async ({ page }) => {
  test.skip(!!process.env.LITERAW_E2E_CDP, "browser fixture");
  await openDevelopSession(page);
  await observeDrag(page, false);
  await dragExposure(page, 2000);
  const { ipc, keys, longTasks } = await readDrag(page);
  expect(ipc.length).toBeGreaterThan(30);
  const ipcP95 = p95(ipc);
  console.log(JSON.stringify({ tc: "TC-PERF-DEVUI-001", samples: ipc.length, ipcP95, longTasks }));
  expect(keys).toHaveLength(1);
  expect.soft(longTasks).toEqual([]);
  expect(ipcP95).toBeLessThanOrEqual(4);
});

// TC-PERF-DEVUI-002 (AC-U03-04): real drag, ChannelRaw generations and canvas draw submission.
test("TC-PERF-DEVUI-002 native Exposure drag", async () => {
  const endpoint = process.env.LITERAW_E2E_CDP;
  test.skip(!endpoint, "requires a Windows WebView2 endpoint and 24 MP fit-screen RAW session");
  const tier = process.env.LITERAW_BENCH_TIER;
  if (tier !== "A" && tier !== "B" && tier !== "C") throw new Error("Set LITERAW_BENCH_TIER to A, B or C");
  const browser = await chromium.connectOverCDP(endpoint!);
  try {
    const page = browser.contexts()[0]?.pages().find((tab) => !tab.url().startsWith("devtools:"));
    if (!page) throw new Error("Open a RAW image in Develop before connecting");
    await page.bringToFront();
    await expect(page.locator(exposure)).toBeVisible();
    await observeDrag(page, true);
    try {
      await dragExposure(page, 10_000);
    } finally {
      const { ipc, frames, longTasks } = await readDrag(page);
      expect(frames.length).toBeGreaterThanOrEqual(100);
      const e2eP95 = p95(frames.map((sample) => sample.inputToDraw));
      const drawP95 = p95(frames.map((sample) => sample.receiveToDraw));
      const uiP95 = p95(frames.map((sample) => sample.inputToIpc + sample.receiveToDraw));
      const ipcP95 = p95(ipc);
      console.log(JSON.stringify({ tc: "TC-PERF-DEVUI-002", tier, samples: frames.length, ipcP95, e2eP95, drawP95, uiP95, longTasks }));
      expect.soft(ipcP95).toBeLessThanOrEqual(4);
      expect.soft(drawP95).toBeLessThanOrEqual(6);
      expect.soft(uiP95).toBeLessThanOrEqual(10);
      expect.soft(longTasks).toEqual([]);
      expect(e2eP95).toBeLessThanOrEqual(tierBudget[tier]);
    }
  } finally {
    await browser.close();
  }
});

// TC-PERF-DEVUI-003 (AC-U03-21): real visible slider updates following mock History undo.
test("TC-PERF-DEVUI-003 undo refreshes the mounted controls without reverse patches", async ({ page }) => {
  test.skip(!!process.env.LITERAW_E2E_CDP, "browser fixture");
  await openDevelopSession(page);
  const result = await page.evaluate(async (catalog) => {
    const right = document.querySelector("aside[data-region=right]")!;
    const sliders = [...right.querySelectorAll<HTMLElement>('[role="slider"][data-help-key]')];
    const controls = catalog.flatMap((meta) => {
      if (typeof meta.min !== "number" || typeof meta.max !== "number" || meta.min === meta.max || !meta.i18n) return [];
      const matches = sliders.filter((slider) => slider.dataset.helpKey === meta.i18n);
      if (matches.length !== 1) return [];
      return [{ slider: matches[0], path: meta.path, low: meta.min, high: meta.max }];
    }).filter(({ slider }, index, all) => all.findIndex((control) => control.slider === slider) === index).slice(0, 30);
    if (controls.length < 30) throw new Error(`Expected 30 editable slider fields, found ${controls.length}`);
    const samples: number[] = [];
    for (let i = 0; i < 100; i++) {
      const params: Record<string, unknown> = { wb: { mode: "custom" } };
      const updates = controls.map(({ slider, path, low, high }) => {
        const value = i % 2 ? low : high;
        const parts = path.split("/").slice(1);
        const leaf = parts.pop()!;
        let node = params;
        for (const part of parts) node = (node[part] ??= {}) as Record<string, unknown>;
        node[leaf] = value;
        return { slider, value };
      });
      const start = performance.now();
      await new Promise<void>((resolve, reject) => {
        function check() {
          if (updates.some(({ slider, value }) => Number(slider.getAttribute("aria-valuenow")) !== value)) return;
          observer.disconnect();
          clearTimeout(timeout);
          resolve();
        }
        const observer = new MutationObserver(check);
        const timeout = setTimeout(() => {
          observer.disconnect();
          const missing = updates.filter(({ slider, value }) => Number(slider.getAttribute("aria-valuenow")) !== value);
          reject(new Error(`Undo did not update sliders: ${missing.map(({ slider }) => slider.dataset.helpKey).join(", ")}`));
        }, 1000);
        observer.observe(right, { subtree: true, attributes: true, attributeFilter: ["aria-valuenow"] });
        window.devBenchmarkUndo(params);
        check();
      });
      // Flush browser layout following the DOM updates.
      right.getBoundingClientRect();
      samples.push(performance.now() - start);
    }
    return {
      samples, reversePatches: window.devE2E.setCalls.length,
      mountedControls: right.querySelectorAll('button, input, select, [role="slider"], [role="switch"]').length,
      updatedFields: controls.length,
    };
  }, catalog);
  const updateP95 = p95(result.samples);
  console.log(JSON.stringify({ tc: "TC-PERF-DEVUI-003", samples: result.samples.length, updateP95, mountedControls: result.mountedControls, updatedFields: result.updatedFields }));
  expect(result.reversePatches).toBe(0);
  expect(updateP95).toBeLessThanOrEqual(16);
});

// TC-PERF-DEVUI-004: cold Develop panel mount and post-GC JS heap increment.
test("TC-PERF-DEVUI-004 cold Develop mount and heap delta", async ({ browser, baseURL }) => {
  test.skip(!!process.env.LITERAW_E2E_CDP, "browser fixture");
  const mountSamples: number[] = [];
  const heapDeltas: number[] = [];
  for (let run = 0; run < 10; run++) {
    const page = await browser.newPage({ baseURL, viewport: { width: 1366, height: 768 } });
    try {
      await prepareDevelopSession(page);
      const cell = page.getByRole("gridcell").first();
      await expect(cell).toBeVisible();
      const cdp = await page.context().newCDPSession(page);
      const heap = async () => {
        await cdp.send("HeapProfiler.collectGarbage");
        return (await cdp.send("Runtime.getHeapUsage")).usedSize;
      };
      const baseline = await heap();
      const mounted = page.evaluate((selector) => {
        return new Promise<number>((resolve) => {
          document.addEventListener("dblclick", () => {
            const start = performance.now();
            const right = document.querySelector("aside[data-region=right]")!;
            const observer = new MutationObserver(() => {
              const panels = [...right.querySelectorAll("[data-panel]")];
              if (!right.querySelector(selector) || panels.some((panel) => !panel.firstElementChild)) return;
              observer.disconnect();
              resolve(performance.now() - start);
            });
            observer.observe(right, { childList: true, subtree: true });
          }, { capture: true, once: true });
        });
      }, exposure);
      await cell.dblclick();
      mountSamples.push(await mounted);
      heapDeltas.push((await heap() - baseline) / (1024 * 1024));
    } finally {
      await page.close();
    }
  }
  const mountP95 = p95(mountSamples);
  const heapDeltaMiB = Math.max(...heapDeltas);
  console.log(JSON.stringify({ tc: "TC-PERF-DEVUI-004", samples: mountSamples.length, mountP95, heapDeltaMiB }));
  expect.soft(mountP95).toBeLessThanOrEqual(150);
  expect(heapDeltaMiB).toBeLessThanOrEqual(40);
});
