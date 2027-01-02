import { readFile } from "node:fs/promises";
import { platform, release } from "node:os";
import { firstTileMs, ledgerDelta, p95, presentFps, surfaceUiP95 } from "./metrics.mjs";
import { installProbe } from "./probe.mjs";

const [scenario, ...args] = process.argv.slice(2);
if (scenario === "presentmon") {
  const [file, pid, swapChain] = args;
  if (!file || !/^\d+$/.test(pid) || !swapChain) throw new Error("Usage: presentmon CSV PID SWAP_CHAIN");
  console.log(JSON.stringify(presentFps(await readFile(file, "utf8"), Number(pid), swapChain)));
} else {
  await runNative();
}

async function runNative() {
  const { LITERAW_E2E_CDP: endpoint, LITERAW_BENCH_TIER: tier, LITERAW_BENCH_HOST: host } = process.env;
  if (platform() !== "win32" || !endpoint || !["A", "B", "C"].includes(tier) || !host)
    throw new Error("Run on Windows with LITERAW_E2E_CDP, LITERAW_BENCH_TIER (A/B/C) and LITERAW_BENCH_HOST");
  const { chromium } = await import("@playwright/test");
  const browser = await chromium.connectOverCDP(endpoint, { timeout: 10_000 });
  const selector = '#module-edit canvas[role="img"]';
  try {
    const page = browser.contexts()[0]?.pages().find((tab) => /^https?:\/\/tauri\.localhost\//.test(tab.url()));
    if (!page) throw new Error("Open LiteRAW Develop in WebView2");
    await page.bringToFront();
    const canvas = page.locator(selector);
    await canvas.waitFor({ state: "visible", timeout: 10_000 });
    const read = () => page.evaluate(() => window.canvasBench.read());
    const invoke = (name, args) => page.evaluate(([name, args]) => window.__TAURI_INTERNALS__.invoke(name, args), [name, args]);
    const presented = (trace) => {
      const frames = new Map(trace.frames);
      return trace.draws.flatMap(({ layers }) => layers.flatMap((layer) =>
        frames.has(layer.id) ? [{ ...frames.get(layer.id), ...layer }] : []));
    };
    const waitFor = async (readValue, timeout = 3000) => {
      const end = Date.now() + timeout;
      do {
        const result = await readValue();
        if (result) return result;
        await new Promise((resolve) => setTimeout(resolve, 25));
      } while (Date.now() < end);
      return null;
    };
    const press = (code) => page.keyboard.press(code);
    const results = {};
    await page.evaluate(installProbe, selector);
    try {
      await press("Control+Digit0");
      const box = await canvas.boundingBox();
      if (!box) throw new Error("Develop canvas disappeared");
      const x = box.x + box.width / 2;
      const y = box.y + box.height / 2;
      await page.mouse.move(x, y);
      const sessionId = await waitFor(async () =>
        (await read()).calls.find((c) => c.name === "dev_compare_set" || c.name === "dev_set_viewport")?.args.sessionId);
      if (!sessionId) throw new Error("No native IPC observed. Start with an edited RAW at 100% zoom.");
      const compare = (mode) => invoke("dev_compare_set", { sessionId, mode, base: "original" });
      const memory = () => invoke("dev_memory_stats");
      const draw = async (predicate) => waitFor(async () => presented(await read()).find(predicate));
      const last = (trace, code, type) => trace.keys.findLast((event) => event.code === code && event.type === type)?.at;

      if (["pan", "zoom", "divider"].includes(scenario)) {
        const divider = page.locator('#module-edit [role="separator"]');
        if (scenario === "divider") {
          await press("KeyY");
          const bounds = await divider.boundingBox({ timeout: 3000 });
          if (!bounds) throw new Error("Split divider is unavailable");
          await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
        } else if (scenario === "pan") {
          await press("KeyZ");
        }

        if (scenario === "zoom") await page.keyboard.down("Control");
        else await page.mouse.down();
        const start = Date.now();
        const duration = scenario === "divider" ? 2000 : 5000;
        try {
          while (Date.now() - start < duration) {
            if (scenario === "zoom") {
              const delta = Math.floor((Date.now() - start) / 500) % 2 ? 12 : -12;
              await page.mouse.wheel(0, delta);
              await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(resolve)));
            } else {
              await page.mouse.move(x + Math.sin((Date.now() - start) / 200) * box.width / 8, y);
            }
          }
        } finally {
          if (scenario === "zoom") await page.keyboard.up("Control");
          else await page.mouse.up();
        }
        const end = Date.now();
        await new Promise((resolve) => setTimeout(resolve, 300));
        const trace = await read();
        const origin = await page.evaluate(() => performance.timeOrigin);
        const draws = trace.draws.filter(({ at }) => at + origin >= start && at + origin <= end);
        const fps = draws.slice(1).map(({ at }, i) => 1000 / (at - draws[i].at));
        const viewport = trace.calls.filter(({ name, at }) => name === "dev_set_viewport" && at + origin >= start);
        Object.assign(results, {
          start, end, drawCount: draws.length, drawFpsP5: fps.length ? [...fps].sort((a, b) => a - b)[Math.ceil(fps.length * 0.05) - 1] : null,
          interactive: viewport.filter(({ args }) => args.quality === "interactive").length,
          lastViewport: viewport.at(-1)?.args.quality,
          lastViewportAfterDragMs: viewport.length ? viewport.at(-1).at + origin - end : null,
        });
        if (scenario === "divider") await press("KeyY");
      } else if (scenario === "tiles") {
        const samples = [];
        for (let i = 0; i < 30; i++) {
          await press("Control+Digit0");
          await new Promise((resolve) => setTimeout(resolve, 300));
          const gen = Math.max(-1, ...presented(await read()).map((frame) => frame.gen));
          await press("KeyZ");
          const zoomAt = last(await read(), "KeyZ", "keydown");
          const tile = await draw((frame) => firstTileMs([frame], sessionId, gen, zoomAt) !== null);
          samples.push(tile ? firstTileMs([tile], sessionId, gen, zoomAt) : null);
          if (i === 0 && !tile) break; // Current app never emits L0 ROI frames.
        }
        Object.assign(results, { samples, p95Ms: samples.length === 30 && samples.every((s) => s !== null) ? p95(samples) : null });
      } else if (scenario === "warm" || scenario === "cold" || scenario === "vram") {
        const samples = [];
        const releases = [];
        const baseline = scenario === "vram" ? await (async () => { await compare("off"); return memory(); })() : null;
        if (!baseline) {
          // The probe only knows frames that arrive after it is installed: send new After and Before frames.
          await invoke("dev_set_params", { sessionId, patch: { exposure: { ev: 0.7 } }, label: null, coalesceKey: "canvas-bench" });
          await new Promise((resolve) => setTimeout(resolve, 3000));
          await page.keyboard.down("Backslash");
          await new Promise((resolve) => setTimeout(resolve, 3000));
          await page.keyboard.up("Backslash");
        }
        const firstCall = (await read()).calls.length;
        for (let i = 0; i < (baseline ? 1 : 50); i++) {
          if (scenario !== "warm") await compare("off");
          if (scenario === "warm") await new Promise((resolve) => setTimeout(resolve, 1000));
          const trace = await read();
          const coldGen = Math.max(-1, ...trace.frames.map(([, frame]) => frame.gen));
          await page.keyboard.down("Backslash");
          try {
            const down = last(await read(), "Backslash", "keydown");
            const shown = await draw((f) => f.variant === "before" && f.drawnAt >= down &&
              (scenario === "warm" ? f.drawnAt - f.receiveToDrawMs < down :
                f.gen > coldGen && f.drawnAt - f.receiveToDrawMs >= down));
            samples.push(shown ? shown.drawnAt - down : null);
            if (baseline && shown) {
              const snapshots = [];
              for (let n = 0; n < 5; n++) snapshots.push(await memory());
              Object.assign(results, { baseline, snapshots, ledgerDeltaMiB: ledgerDelta(baseline, snapshots) });
            }
          } finally {
            await page.keyboard.up("Backslash");
          }
          const up = last(await read(), "Backslash", "keyup");
          const restored = await draw((f) => f.variant !== "before" && f.drawnAt >= up);
          releases.push(restored ? restored.drawnAt - up : null);
        }
        Object.assign(results, {
          samples, releases, p95Ms: samples.every((s) => s !== null) ? p95(samples) : null,
          paramWrites: (await read()).calls.slice(firstCall).filter((call) => call.name === "dev_set_params").length,
        });
      } else if (scenario === "ui") {
        const samples = [];
        let at = await page.evaluate(() => performance.now());
        for (let i = 0; i < 300; i++) {
          const { paramsVersion } = await invoke("dev_set_params", {
            sessionId, patch: { exposure: { ev: i % 2 ? 0.5 : 0.6 } }, label: null, coalesceKey: "canvas-bench",
          });
          const frame = await draw((f) => f.variant !== "before" && f.final && f.version === paramsVersion && f.drawnAt > at);
          if (!frame) throw new Error(`No fit-screen After draw for version ${paramsVersion}`);
          samples.push({ ...frame, width: frame.w, height: frame.h });
          at = frame.drawnAt;
        }
        Object.assign(results, { count: samples.length, uiP95Ms: surfaceUiP95(samples), receiveToDrawP95Ms: p95(samples.map((f) => f.receiveToDrawMs)) });
      } else {
        throw new Error("Choose pan, zoom, divider, tiles, warm, cold, vram, ui or presentmon");
      }
    } finally {
      await page.evaluate(() => window.canvasBench.stop());
    }
    console.log(JSON.stringify({ scenario, tier, host, os: release(), browser: browser.version(), ...results }));
  } finally {
    await browser.close();
  }
}
