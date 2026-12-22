<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../i18n";
  import { events } from "../ipc/bindings";
  import { FrameHolder, FrameRenderer, type FrameSource } from "./frames";
  import { zoomPercent, type ViewTransform } from "./transform";
  import { fitView, isFit, zoomAt } from "./zoom";

  interface Props {
    sessionId: string;
    source: FrameSource;
    /** Kích thước khung V (sau crop), pixel L0. */
    imageW: number;
    imageH: number;
    view?: ViewTransform;
  }
  let { sessionId, source, imageW, imageH, view = $bindable() }: Props = $props();

  const FRAME_TIMEOUT_MS = 1000;

  let canvas: HTMLCanvasElement;
  let renderer: FrameRenderer | undefined;
  let frames: FrameHolder | undefined;
  let raf = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let device = $state.raw<{ w: number; h: number; dpr: number }>();
  let waiting = $state(false);
  let glReady = $state(true);

  function initGl() {
    const gl = canvas.getContext("webgl2", { antialias: false, depth: false, premultipliedAlpha: false });
    if (gl) renderer = new FrameRenderer(gl);
    else console.error("canvas: WebGL2 unavailable");
    glReady = gl !== null;
    requestDraw();
  }

  function requestDraw() {
    raf ||= requestAnimationFrame(() => {
      raf = 0;
      if (!renderer || !frames || !view) return;
      const w = Math.round(view.canvasCssW * view.dpr);
      const h = Math.round(view.canvasCssH * view.dpr);
      // Đổi kích thước xóa canvas, nên làm ngay trước khi vẽ.
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      renderer.draw(view, frames);
    });
  }

  function expectFrame() {
    timer ??= setTimeout(() => (waiting = true), FRAME_TIMEOUT_MS);
  }
  function frameArrived() {
    clearTimeout(timer);
    timer = undefined;
    waiting = false;
  }

  $effect(() => {
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault(); // thiếu dòng này trình duyệt sẽ không khôi phục context
      renderer = undefined;
      glReady = false;
    });
    canvas.addEventListener("webglcontextrestored", initGl);
    untrack(initGl);
    const observer = new ResizeObserver(([entry]) => {
      const dpr = window.devicePixelRatio;
      const box = entry.devicePixelContentBoxSize?.[0];
      const w = box?.inlineSize ?? Math.round(entry.contentRect.width * dpr);
      const h = box?.blockSize ?? Math.round(entry.contentRect.height * dpr);
      if (w && h) device = { w, h, dpr };
    });
    try {
      observer.observe(canvas, { box: "device-pixel-content-box" });
    } catch {
      observer.observe(canvas); // WebKitGTK (Linux dev) không có device-pixel-content-box
    }
    return () => {
      observer.disconnect();
      cancelAnimationFrame(raf);
      clearTimeout(timer);
    };
  });

  $effect(() => {
    if (!device) return;
    const { w, h, dpr } = device;
    const size = { imageW, imageH, canvasCssW: w / dpr, canvasCssH: h / dpr, dpr };
    const old = untrack(() => view);
    if (!old || isFit(old)) {
      view = fitView(size);
      return;
    }
    const tx = old.tx + (size.canvasCssW - old.canvasCssW) / 2;
    const ty = old.ty + (size.canvasCssH - old.canvasCssH) / 2;
    view = zoomAt({ ...old, ...size, tx, ty }, zoomPercent(old) / 100);
  });

  $effect(() => {
    if (view) requestDraw();
  });

  $effect(() => {
    const held = new FrameHolder(sessionId);
    const current = source;
    frames = held;
    frameArrived();
    expectFrame();
    requestDraw();
    void current.start((meta, px) => {
      if (!held.accept(meta, px)) return;
      frameArrived();
      requestDraw();
    });
    return () => current.stop();
  });

  $effect(() => {
    const id = sessionId;
    const subs = [
      events.devDegraded.listen(({ payload: p }) => {
        if (p.sessionId === id && p.reason === "gpu_lost") waiting = true;
      }),
      events.devRenderState.listen(({ payload: p }) => {
        if (p.sessionId === id && p.state !== "idle") expectFrame();
      }),
    ];
    return () => subs.forEach((sub) => void sub.then((off) => off()));
  });
</script>

<div class="viewport">
  <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role (REQ-U04-21) -->
  <canvas
    bind:this={canvas}
    role="img"
    aria-label={t("common.canvas.aria", { zoom: Math.round(view ? zoomPercent(view) : 100), mode: "off" })}
  ></canvas>
  <div class="status" aria-live="polite">
    {#if waiting || !glReady}<span>{t("common.canvas.loading")}</span>{/if}
  </div>
</div>

<style>
  .viewport {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .status {
    position: absolute;
    left: var(--sp-3);
    bottom: var(--sp-3);
    pointer-events: none;
  }
  .status span {
    padding: var(--sp-1) var(--sp-2);
    background: var(--bg-elevated);
    border-radius: var(--r-sm);
    color: var(--text-primary);
    font-size: var(--fs-sm);
  }
</style>
