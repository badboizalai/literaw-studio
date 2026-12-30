// TC-PERF-PRESET-003 (AC-L01-15)
// Windows: expose the running app's WebView2 CDP endpoint, open a decoded image and
// select an unapplied 200-path fixture. Run this file directly with LITERAW_E2E_CDP
// and LITERAW_E2E_TIER=A|B|C. Run on each physical tier with the WebView foregrounded.
import { chromium, expect, test } from "@playwright/test";
import type { DevPreviewFrame_Serialize, ParamsVersion } from "../../ui/src/lib/ipc/bindings";

const budgets = { A: 16, B: 33, C: 60 } as const;
const sliderSelector = 'input[type="range"][data-help-key="preset.card.amount"]';
const applySelector = 'button[data-help-key="preset.card.apply"]';

test("TC-PERF-PRESET-003 input to matching preview frame", async () => {
  const endpoint = process.env.LITERAW_E2E_CDP;
  test.skip(!endpoint, "requires a native WebView2 CDP endpoint and a decoded image");
  const tier = process.env.LITERAW_E2E_TIER;
  if (tier !== "A" && tier !== "B" && tier !== "C") throw new Error("Set LITERAW_E2E_TIER to A, B or C");
  const browser = await chromium.connectOverCDP(endpoint!);
  try {
    const page = browser.contexts()[0]?.pages()[0];
    if (!page) throw new Error("Open the LiteRAW window before connecting");
    await page.bringToFront();
    await expect(page.locator(sliderSelector)).toBeVisible();
    await expect(page.locator(applySelector)).toBeEnabled();
    const result = await page.evaluate(async ({ sliderSelector, applySelector }) => {
      const slider = document.querySelector<HTMLInputElement>(sliderSelector)!;
      const apply = document.querySelector<HTMLButtonElement>(applySelector)!;
      const { __TAURI_INTERNALS__: ipc } = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args: Record<string, unknown>) => Promise<unknown>;
          transformCallback: (cb: (e: { payload: DevPreviewFrame_Serialize }) => void) => number;
        };
      };
      const invoke = ipc.invoke.bind(ipc);
      const requests: Array<{ session: string; version: number; at: number }> = [];
      const frames = new Map<string, number>();
      const key = (session: string, version: number) => JSON.stringify([session, version]);
      const handler = ipc.transformCallback(({ payload: frame }) => {
        const id = key(frame.sessionId, frame.version);
        if (frame.variant === "after" && !frames.has(id)) frames.set(id, performance.now());
      });
      const subscription = await invoke("plugin:event|listen", {
        event: "dev://preview-frame", target: { kind: "Any" }, handler,
      });
      const delay = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
      const latency = ({ session, version, at }: (typeof requests)[number]) => {
        const frame = frames.get(key(session, version));
        return frame !== undefined && frame >= at ? frame - at : undefined;
      };
      let inputAt = 0;
      let applyAt = 0;
      let applyRequest: (typeof requests)[number] | undefined;
      ipc.invoke = async (cmd, args) => {
        const at = cmd === "preset_apply" ? applyAt : inputAt;
        const response = await invoke(cmd, args);
        if (cmd === "preset_apply" || cmd === "preset_set_amount") {
          const request = { session: String(args.sessionId), version: (response as ParamsVersion).paramsVersion, at };
          if (cmd === "preset_apply") applyRequest = request;
          else requests.push(request);
        }
        return response;
      };
      const setAmount = (amount: number) => {
        inputAt = performance.now();
        slider.value = String(amount);
        slider.dispatchEvent(new Event("input", { bubbles: true }));
      };
      try {
        applyAt = performance.now();
        apply.click();
        for (let i = 0; i < 200 && (!applyRequest || latency(applyRequest) === undefined); i++) {
          await delay(10);
        }
        if (!applyRequest) throw new Error("preset_apply did not complete");
        const firstFrame = latency(applyRequest);
        if (firstFrame === undefined) throw new Error("no preview frame for preset_apply");
        await delay(100);
        const start = performance.now();
        for (let sample = 0; sample < 300; sample++) {
          const at = start + sample * (1000 / 60);
          await delay(Math.max(0, at - performance.now()));
          // Alternate direction before the warning threshold, as with a repeated drag.
          const sweep = sample % 200;
          setAmount(25 + Math.min(sweep, 200 - sweep));
        }
        const duration = performance.now() - start;
        await delay(1000);
        const distinct = new Map(requests.reverse().map((r) => [key(r.session, r.version), r]));
        const latencies = [...distinct.values()].flatMap((r) => latency(r) ?? []);
        return { firstFrame, duration, commands: distinct.size, latencies };
      } finally {
        ipc.invoke = invoke;
        await invoke("plugin:event|unlisten", { event: "dev://preview-frame", eventId: subscription });
      }
    }, { sliderSelector, applySelector });
    expect(result.duration).toBeGreaterThanOrEqual(4900);
    expect(result.duration).toBeLessThanOrEqual(5100);
    // Avoid passing on just a few lucky frames. Constitution §3.2 targets 30 fps.
    expect(result.latencies.length).toBeGreaterThanOrEqual(150);
    const sorted = result.latencies.sort((a, b) => a - b);
    const p95 = sorted[Math.ceil(sorted.length * 0.95) - 1];
    console.log(JSON.stringify({ tier, firstFrame: result.firstFrame, p95, frames: sorted.length, commands: result.commands }));
    expect(result.firstFrame).toBeLessThanOrEqual(budgets[tier]);
    expect(p95).toBeLessThanOrEqual(budgets[tier]);
  } finally {
    await browser.close();
  }
});
