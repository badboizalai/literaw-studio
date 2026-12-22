<script lang="ts">
  import { tick, untrack } from "svelte";
  import { t, tTool } from "../i18n";
  import { events } from "../ipc/bindings";
  import { FrameHolder, FrameRenderer, type FrameSource } from "./frames";
  import type { CanvasTool, CanvasToolHost } from "./tools/CanvasToolHost";
  import { zoomPercent, type ViewTransform } from "./transform";
  import { fitView, isFit, zoomAt } from "./zoom";

  interface Props {
    sessionId: string;
    source: FrameSource;
    /** Kích thước khung V (sau crop), pixel L0. */
    imageW: number;
    imageH: number;
    view?: ViewTransform;
    tools?: CanvasToolHost;
    /** Khung P cho công cụ `wantsUncropped`; crop chuẩn hóa (geom_view_map), angle theo độ (REQ-P10-11). */
    uncropped?: { width: number; height: number; crop: { x: number; y: number; w: number; h: number }; angle?: number };
  }
  let { sessionId, source, imageW, imageH, view = $bindable(), tools, uncropped }: Props = $props();

  const FRAME_TIMEOUT_MS = 1000;

  let canvas: HTMLCanvasElement;
  let renderer: FrameRenderer | undefined;
  let frames: FrameHolder | undefined;
  let raf = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let device = $state.raw<{ w: number; h: number; dpr: number }>();
  let waiting = $state(false);
  let glReady = $state(true);
  let overlay = $state<HTMLCanvasElement>();
  let tool = $state.raw<CanvasTool | null>(untrack(() => tools?.active ?? null));
  const full = $derived(tool?.wantsUncropped ? uncropped : undefined);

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
      if (!view) return;
      drawTool(view);
      if (!renderer || !frames) return;
      const w = Math.round(view.canvasCssW * view.dpr);
      const h = Math.round(view.canvasCssH * view.dpr);
      // Đổi kích thước xóa canvas, nên làm ngay trước khi vẽ.
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      renderer.draw(view, frames);
    });
  }

  function drawTool(v: ViewTransform) {
    const ctx = overlay?.getContext("2d");
    if (!overlay || !ctx || !tools) return;
    const w = Math.round(v.canvasCssW * v.dpr);
    const h = Math.round(v.canvasCssH * v.dpr);
    if (overlay.width !== w) overlay.width = w;
    if (overlay.height !== h) overlay.height = h;
    ctx.setTransform(v.dpr, 0, 0, v.dpr, 0, 0);
    ctx.clearRect(0, 0, v.canvasCssW, v.canvasCssH);
    if (full) {
      const { crop, angle = 0 } = full;
      const cw = crop.w * v.imageW * v.scale;
      const ch = crop.h * v.imageH * v.scale;
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, v.canvasCssW, v.canvasCssH);
      ctx.translate(...tools.toCss(crop.x + crop.w / 2, crop.y + crop.h / 2));
      ctx.rotate((angle * Math.PI) / 180);
      ctx.rect(-cw / 2, -ch / 2, cw, ch);
      ctx.fillStyle = "rgba(0, 0, 0, 0.6)";
      ctx.fill("evenodd");
      ctx.restore();
    }
    tools.active?.draw(ctx, (u, n) => tools.toCss(u, n));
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
    if (!tools || !overlay) return;
    tool = tools.active;
    const unsubscribe = tools.subscribe((next) => {
      tool = next;
      // Space/Esc là phím cục bộ của canvas nên cần focus (REQ-U04-22).
      if (next) void tick().then(() => overlay?.focus());
      else overlay?.blur(); // không giữ focus trên phần tử aria-hidden
    });
    const detach = tools.attach(overlay, {
      view: () => view,
      setView: (next) => (view = next),
      redraw: requestDraw,
    });
    return () => {
      unsubscribe();
      detach();
    };
  });

  $effect(() => {
    if (!device) return;
    const { w, h, dpr } = device;
    const size = { imageW: full?.width ?? imageW, imageH: full?.height ?? imageH, canvasCssW: w / dpr, canvasCssH: h / dpr, dpr };
    const old = untrack(() => view);
    if (!old || isFit(old) || old.imageW !== size.imageW || old.imageH !== size.imageH) {
      view = fitView(size);
      return;
    }
    const tx = old.tx + (size.canvasCssW - old.canvasCssW) / 2;
    const ty = old.ty + (size.canvasCssH - old.canvasCssH) / 2;
    view = zoomAt({ ...old, ...size, tx, ty }, zoomPercent(old) / 100);
  });

  $effect(() => {
    void full; // đổi crop/angle thì vẽ lại vùng tối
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
  {#if tools}
    <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role (bề mặt công cụ nhận phím, REQ-U04-18) -->
    <canvas
      bind:this={overlay}
      class="tools"
      class:active={tool}
      style:cursor={tool?.cursor}
      role="application"
      tabindex={tool ? 0 : -1}
      aria-hidden={!tool}
      aria-label={tool ? tTool(tool.toolKey, "label") : undefined}
    ></canvas>
  {/if}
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
  .tools {
    pointer-events: none;
    touch-action: none;
  }
  .tools.active {
    pointer-events: auto;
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
