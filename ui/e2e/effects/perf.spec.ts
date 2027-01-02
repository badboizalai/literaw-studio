// TC-PERF-FX-002. Connect to a Windows release app with a disposable 24 MP highlight fixture open in Develop.
// Set LITERAW_E2E_CDP and LITERAW_BENCH_TIER (A/B/C), then run:
// pnpm exec playwright test --config ui/e2e effects/perf.spec.ts --workers 1
import { cpus, release } from "node:os";
import { chromium, expect, test } from "@playwright/test";
import type { DevPreviewFrame_Serialize } from "../../src/lib/ipc/bindings";

const budgets = { A: 16, B: 33, C: 60 };
const endpoint = process.env.LITERAW_E2E_CDP;
const canvas = '#module-edit canvas[role="img"]';
for (const key of ["effects.grain.amount", "effects.vignette.amount", "effects.glow.main", "effects.halation.main"]) {
  // TC-PERF-FX-002
  test(`TC-PERF-FX-002 native ${key} drag`, async () => {
    const info = test.info();
    test.skip(!endpoint, "Requires a Windows WebView2 CDP endpoint with a decoded 24 MP photo");
    const tier = process.env.LITERAW_BENCH_TIER;
    if (tier !== "A" && tier !== "B" && tier !== "C") {
      throw new Error("Set LITERAW_BENCH_TIER to A, B or C");
    }
    const browser = await chromium.connectOverCDP(endpoint!);
    try {
      const page = browser.contexts()[0]?.pages().find((tab) => /^https?:\/\/tauri\.localhost\//.test(tab.url()));
      if (!page) throw new Error("Open a 24 MP photo in the native Windows app");
      await page.bringToFront();
      await expect(page.locator(canvas)).toBeVisible();
      const advanced = page.locator('[data-level="advanced"]');
      if (await advanced.isVisible()) await advanced.click();
      await page.locator(".zoom select").selectOption("fit");
      const selector = `[data-panel="edit.effects"] [role="slider"][data-help-key="${key}"]`;
      const slider = page.locator(selector);
      await slider.scrollIntoViewIfNeeded();
      const box = await slider.boundingBox();
      if (!box) throw new Error(`Missing slider ${key}`);

      const read = await page.evaluateHandle(async ({ selector, canvas }) => {
        const ipc = (window as unknown as { __TAURI_INTERNALS__: {
          transformCallback(cb: (event: { payload: DevPreviewFrame_Serialize }) => void): number;
          unregisterCallback(id: number): void;
          invoke(name: string, args: object): Promise<number>;
          callbacks: Map<number, (result: unknown) => void>;
        } }).__TAURI_INTERNALS__;
        const versions = new Map<number, number>();
        const frames = new Map<number, DevPreviewFrame_Serialize>();
        const drawn = new Map<number, number>();
        const measured = new Map<number, number>();
        const signatures = new Set<number>();
        const drawnSignatures = new Map<number, number>();
        let inputAt = 0;
        let latest: number | undefined;
        let uploaded: { generation: number; signature: number } | undefined;
        let sourcePixels = 0;
        const resolve = (gen: number) => {
          const frame = frames.get(gen);
          const drawAt = drawn.get(gen);
          if (!frame || drawAt === undefined) return;
          const start = versions.get(frame.version);
          if (start === undefined || drawAt < start || measured.has(frame.version)) return;
          if (!frame.roi) sourcePixels = Math.max(sourcePixels, frame.w * frame.h * 4 ** frame.level);
          measured.set(frame.version, drawAt - start);
          const signature = drawnSignatures.get(gen);
          if (signature !== undefined) signatures.add(signature);
        };
        const listen = ipc.transformCallback(({ payload }) => {
          if (payload.variant !== "after") return;
          frames.set(payload.gen, payload);
          resolve(payload.gen);
        });
        const subscription = await ipc.invoke("plugin:event|listen", {
          event: "dev://preview-frame", target: { kind: "Any" }, handler: listen,
        });
        const input = (event: PointerEvent) => {
          if (event.buttons & 1 && event.target instanceof Element && event.target.closest(selector)) {
            inputAt = event.timeStamp;
          }
        };
        window.addEventListener("pointermove", input, true);
        const fetch = window.fetch;
        window.fetch = function (url, init) {
          if (typeof url === "string" && /^https?:\/\/ipc\.localhost\//.test(url)) {
            if (url.endsWith("/dev_frame_consumed") && typeof init?.body === "string") {
              latest = (JSON.parse(init.body) as { generation: number }).generation;
            } else if (url.endsWith("/dev_set_params") && inputAt) {
              const id = Number(new Headers(init?.headers).get("Tauri-Callback"));
              const callback = ipc.callbacks.get(id);
              const start = inputAt;
              if (callback) ipc.callbacks.set(id, (response) => {
                const { paramsVersion } = response as { paramsVersion?: number };
                if (paramsVersion !== undefined && !versions.has(paramsVersion)) {
                  versions.set(paramsVersion, start);
                  for (const [gen, frame] of frames) if (frame.version === paramsVersion) resolve(gen);
                }
                callback(response);
              });
            }
          }
          return fetch.call(this, url, init);
        };

        // Observe the WebGL submission of freshly uploaded preview pixels.
        const gl = WebGL2RenderingContext.prototype;
        const { texImage2D, texSubImage2D, drawArrays } = gl;
        const isPreview = (context: WebGL2RenderingContext) =>
          context.canvas instanceof HTMLCanvasElement && context.canvas.matches(canvas);
        const recordUpload = (context: WebGL2RenderingContext, pixels: unknown) => {
          if (!isPreview(context) || latest === undefined || !(pixels instanceof Uint8Array)) return;
          let signature = 0;
          const length = pixels.length / 4;
          for (let i = 0; i < 512; i++) {
            const j = Math.floor(i * length / 512) * 4;
            signature = Math.imul(signature, 31) ^ (pixels[j] << 16 | pixels[j + 1] << 8 | pixels[j + 2]);
          }
          uploaded = { generation: latest, signature };
        };
        gl.texImage2D = function (...args: unknown[]) {
          Reflect.apply(texImage2D, this, args);
          recordUpload(this, args[8]);
        };
        gl.texSubImage2D = function (...args: unknown[]) {
          Reflect.apply(texSubImage2D, this, args);
          recordUpload(this, args[8]);
        };
        gl.drawArrays = function (...args) {
          drawArrays.apply(this, args);
          if (!isPreview(this) || uploaded === undefined || uploaded.generation !== latest) return;
          drawn.set(uploaded.generation, performance.now());
          drawnSignatures.set(uploaded.generation, uploaded.signature);
          resolve(uploaded.generation);
          uploaded = latest = undefined;
        };
        return async () => {
          window.removeEventListener("pointermove", input, true);
          window.fetch = fetch;
          Object.assign(gl, { texImage2D, texSubImage2D, drawArrays });
          try {
            await ipc.invoke("plugin:event|unlisten", { event: "dev://preview-frame", eventId: subscription });
          } finally {
            ipc.unregisterCallback(listen);
          }
          return { samples: [...measured.values()], sourcePixels, distinctPreviews: signatures.size };
        };
      }, { selector, canvas });

      const y = box.y + box.height / 2;
      await page.mouse.move(box.x + box.width * 0.2, y);
      await page.mouse.down();
      const start = performance.now();
      let result: { samples: number[]; sourcePixels: number; distinctPreviews: number };
      try {
        for (let step = 0; performance.now() - start < 10_000; step++) {
          const position = Math.abs((step % 60) - 30) / 30;
          await page.mouse.move(box.x + box.width * (0.2 + 0.6 * position), y);
        }
      } finally {
        await page.mouse.up();
        result = await read.evaluate((stop) => stop());
        await read.dispose();
      }
      const { samples, sourcePixels, distinctPreviews } = result;
      samples.sort((a, b) => a - b);
      const p95 = samples[Math.ceil(samples.length * 0.95) - 1] ?? null;
      const report = { tc: "TC-PERF-FX-002", key, tier, cpu: cpus()[0]?.model, os: release(),
        browser: browser.version(), endpointType: "WebView2", sourcePixels, distinctPreviews, samples: samples.length,
        inputToDrawP95Ms: p95, budgetMs: budgets[tier] };
      console.log(JSON.stringify(report));
      await info.attach("slider-latency", { body: JSON.stringify(report), contentType: "application/json" });
      expect(sourcePixels).toBeGreaterThanOrEqual(23_500_000);
      expect(sourcePixels).toBeLessThanOrEqual(24_500_000);
      expect(samples.length).toBeGreaterThanOrEqual(100);
      expect(distinctPreviews, "The slider must change the rendered preview").toBeGreaterThan(1);
      expect(p95!).toBeLessThanOrEqual(budgets[tier]);
    } finally {
      await browser.close();
    }
  });
}
