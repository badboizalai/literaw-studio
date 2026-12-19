<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { runBenchmark, type BenchRunOutput } from "./lib/benchRunner";
  import { ChannelRawFrameSource } from "./lib/frameSource/channelRaw";
  import { WebGl2PreviewView } from "./lib/glView";
  import type { BenchMode, BenchScenario } from "./lib/schemaValidator";

  const RESOLUTIONS: Record<string, { w: number; h: number }> = {
    R1: { w: 1920, h: 1080 },
    R2: { w: 2560, h: 1440 },
    R3: { w: 3840, h: 2160 },
  };

  let canvasEl: HTMLCanvasElement | null = null;
  let glView: WebGl2PreviewView | null = null;
  let abortCtrl: AbortController | null = null;

  let mode = $state<BenchMode>("C3");
  let scenario = $state<BenchScenario>("S1");
  let resKey = $state<"R1" | "R2" | "R3">("R1");
  let machine = $state("M-B");
  let gpuLoadMs = $state(8);
  let validationMode = $state(false);
  let running = $state(false);
  let status = $state("Idle");
  let lastOutput = $state<BenchRunOutput | null>(null);

  onMount(() => {
    if (canvasEl) {
      try {
        glView = new WebGl2PreviewView(canvasEl);
        const { w, h } = RESOLUTIONS[resKey];
        glView.resize(w, h);
      } catch (err) {
        status = `WebGL2 init error: ${String(err)}`;
      }
    }
  });

  onDestroy(() => {
    abortCtrl?.abort();
    glView?.destroy();
  });

  async function startRun() {
    if (!glView || running) return;
    running = true;
    abortCtrl = new AbortController();
    const { w, h } = RESOLUTIONS[resKey];
    const inputs = validationMode ? 300 : 600;
    const source = new ChannelRawFrameSource("spike-0");

    try {
      const output = await runBenchmark(
        {
          mode,
          scenario,
          width: w,
          height: h,
          machine,
          gpuLoadMs,
          inputs,
          rateHz: 60,
          validationMode,
          pixelExactCheck: mode !== "C2",
          sessionId: "spike-0",
        },
        source,
        glView,
        (msg) => {
          status = msg;
        },
        abortCtrl.signal,
      );
      lastOutput = output;
      status = output.schemaValidation.valid
        ? `Done (schema valid, e2e p95=${output.result.e2e_ms.p95.toFixed(2)} ms, fps=${output.result.display_fps.median ?? 0})`
        : `Done (schema errors: ${output.schemaValidation.errors.join("; ")})`;
    } catch (err) {
      status = `Run error: ${String(err)}`;
    } finally {
      running = false;
      abortCtrl = null;
    }
  }

  function stopRun() {
    abortCtrl?.abort();
  }

  function downloadJson() {
    if (!lastOutput) return;
    const blob = new Blob([lastOutput.json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${lastOutput.result.run_id}.json`;
    a.click();
    URL.revokeObjectURL(url);
  }
</script>

<main class="harness">
  <header class="toolbar">
    <strong>SPEC-F02 Preview Sink Harness</strong>
    <label>
      Mode
      <select bind:value={mode} disabled={running}>
        <option value="C3">C3 (Channel raw)</option>
        <option value="B" disabled>B (SharedBuffer - T-F02-03)</option>
        <option value="C1" disabled>C1 (QOI - T-F02-04)</option>
        <option value="C2" disabled>C2 (JPEG - T-F02-04)</option>
      </select>
    </label>
    <label>
      Scenario
      <select bind:value={scenario} disabled={running}>
        <option value="S1">S1 (Slider drag)</option>
        <option value="S2">S2 (Half res)</option>
        <option value="S3">S3 (Pan/zoom)</option>
        <option value="S5">S5 (Idle)</option>
        <option value="S6">S6 (Soak)</option>
      </select>
    </label>
    <label>
      Res
      <select bind:value={resKey} disabled={running}>
        <option value="R1">R1 (1920x1080)</option>
        <option value="R2">R2 (2560x1440)</option>
        <option value="R3">R3 (3840x2160)</option>
      </select>
    </label>
    <label>
      Machine
      <input type="text" bind:value={machine} size={4} disabled={running} />
    </label>
    <label>
      GPU ms
      <input type="number" bind:value={gpuLoadMs} min={0} max={50} step={1} disabled={running} />
    </label>
    <label>
      <input type="checkbox" bind:checked={validationMode} disabled={running} />
      Validation (300f)
    </label>
    <button onclick={startRun} disabled={running}>Run</button>
    <button onclick={stopRun} disabled={!running}>Stop</button>
    <button onclick={downloadJson} disabled={!lastOutput}>Export JSON</button>
  </header>

  <p class="status">{status}</p>

  <section class="stage">
    <canvas bind:this={canvasEl} class="preview-canvas"></canvas>
  </section>

  {#if lastOutput}
    <pre class="json-out">{lastOutput.json}</pre>
  {/if}
</main>

<style>
  .harness {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    padding: 12px;
    background: #141414;
    color: #e6e6e6;
    min-height: 100vh;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    margin-bottom: 8px;
  }
  .status {
    margin: 6px 0;
    color: #9cdcfe;
  }
  .preview-canvas {
    max-width: 100%;
    height: auto;
    border: 1px solid #333;
    display: block;
  }
  .json-out {
    background: #1e1e1e;
    padding: 10px;
    overflow: auto;
    max-height: 320px;
    font-size: 12px;
  }
</style>
