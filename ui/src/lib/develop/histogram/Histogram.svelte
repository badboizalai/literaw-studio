<script lang="ts">
  import { tTool } from "../../i18n";
  import { help } from "../../help/help.action";
  import { throttleLatest } from "../../ipc/client";
  import { FrameKind, parseHeader } from "../../ipc/frames";
  import { decodeHistogram, type HistogramData } from "./decode";
  import { clipState } from "./regions";

  type Rgb = readonly [number, number, number];
  type Point = { u: number; v: number };

  interface Props {
    sessionId: string;
    /** `dev_get_histogram` channel of one session (mock until the core has the command, spec §8). */
    source: { start(cb: (buf: ArrayBuffer) => void): Promise<void>; stop(): void };
    /** A slider is being dragged: redraw at most 10 times a second. */
    interactive?: boolean;
    clipping?: boolean;
    onToggleClipping: () => void;
    /** Pointer on the image, normalised like `CanvasPointer`; null once it has left. */
    cursor?: Point | null;
    /** `dev_get_pixel_info`: 8-bit R, G, B of the displayed frame. */
    pixelInfo?: (u: number, v: number) => Promise<Rgb | null>;
  }
  let { sessionId, source, interactive = false, clipping = false, onToggleClipping, cursor = null, pixelInfo }: Props =
    $props();

  const W = 256;
  const H = 100;
  const DRAG_REDRAW_MS = 100;
  const READOUT_MS = 50;
  const CHANNELS = ["R", "G", "B"];

  let canvas: HTMLCanvasElement;
  let data = $state.raw<HistogramData | null>(null);
  let rgb = $state.raw<Rgb | null>(null);
  let drawnAt = 0;
  const clipped = $derived(data ? clipState(data) : { highlights: false, shadows: false });

  function draw(h: HistogramData | null) {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    drawnAt = Date.now();
    ctx.clearRect(0, 0, W, H);
    if (!h) return;
    const channels = [h.r, h.g, h.b, h.l];
    // The end bins are left out of the scale so that a clipped area does not flatten the graph.
    const max = Math.max(1, ...channels.map((c) => c.subarray(1, 255).reduce((a, n) => Math.max(a, n), 0)));
    const colors = ["#ff3b30", "#34c759", "#2f7bff", "#a8a8a8"];
    ctx.globalAlpha = 0.7;
    channels.forEach((bins, i) => {
      ctx.strokeStyle = colors[i];
      ctx.beginPath();
      bins.forEach((n, x) => ctx.lineTo(x + 0.5, H - Math.min(1, n / max) * H));
      ctx.stroke();
    });
  }

  // Derived, so that the channel is reopened only when one of these really changes.
  const session = $derived(sessionId);
  const channel = $derived(source);
  $effect(() => {
    void session;
    const current = channel;
    let live = true;
    data = null;
    void current.start((buf) => {
      const frame = parseHeader(buf);
      if (!live || frame?.kind !== FrameKind.Histogram) return;
      data = decodeHistogram(frame.body) ?? data;
    });
    return () => {
      live = false;
      current.stop();
    };
  });

  $effect(() => {
    const h = data;
    const wait = interactive ? Math.max(0, drawnAt + DRAG_REDRAW_MS - Date.now()) : 0;
    const timer = setTimeout(() => draw(h), wait);
    return () => clearTimeout(timer);
  });

  // Answers that arrive after the cursor or the session changed are dropped.
  let asked = 0;
  const ask = throttleLatest(
    async (at: Point | null) => {
      if (!at || !pixelInfo) return;
      const id = ++asked;
      const value = await pixelInfo(at.u, at.v).catch(() => null);
      if (id === asked && cursor) rgb = value;
    },
    (cb) => setTimeout(cb, READOUT_MS),
  );
  $effect(() => {
    void session;
    if (!cursor) {
      asked++;
      rgb = null;
    }
    ask(cursor);
  });
</script>

<div class="histogram">
  <div class="graph" role="img" aria-label={tTool("view.histogram.main", "label")} use:help={"view.histogram.main"}>
    <canvas bind:this={canvas} width={W} height={H}></canvas>
  </div>
  <button
    type="button"
    class="shadows"
    class:lit={clipped.shadows}
    aria-pressed={clipping}
    aria-label={tTool(clipped.shadows ? "edit.histogram.has_clipped_shadows" : "edit.histogram.clip_shadows", "label")}
    use:help={{ key: "edit.histogram.clip_shadows", shortcut: ["J"] }}
    onclick={onToggleClipping}><span aria-hidden="true">{clipped.shadows ? "▲" : "△"}</span></button
  >
  <button
    type="button"
    class="highlights"
    class:lit={clipped.highlights}
    aria-pressed={clipping}
    aria-label={tTool(clipped.highlights ? "edit.histogram.has_clipped_highlights" : "edit.histogram.clip_highlights", "label")}
    use:help={{ key: "edit.histogram.clip_highlights", shortcut: ["J"] }}
    onclick={onToggleClipping}><span aria-hidden="true">{clipped.highlights ? "▲" : "△"}</span></button
  >
  <div class="readout" use:help={"edit.histogram.readout"}>
    {#if rgb}
      <span data-testid="readout">{CHANNELS.map((c, i) => `${c} ${rgb?.[i]}`).join("  ")}</span>
    {/if}
  </div>
</div>

<style>
  .histogram {
    position: relative;
  }
  canvas {
    display: block;
    width: 100%;
    height: auto;
  }
  button {
    position: absolute;
    top: 0;
    padding: var(--sp-1);
    background: none;
    border: 0;
    color: var(--text-secondary);
    cursor: pointer;
  }
  .shadows {
    left: 0;
  }
  .highlights {
    right: 0;
  }
  .shadows.lit {
    color: var(--clip-shadow);
  }
  .highlights.lit {
    color: var(--clip-highlight);
  }
  .readout {
    min-height: 1.5em;
    font-size: var(--fs-sm);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
</style>
