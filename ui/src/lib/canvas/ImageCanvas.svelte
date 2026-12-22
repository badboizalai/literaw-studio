<script lang="ts">
  import { tick, untrack } from "svelte";
  import { t, tTool } from "../i18n";
  import { events } from "../ipc/bindings";
  import { FrameHolder, FrameRenderer, type FrameSource } from "./frames";
  import clippingGlsl from "./layers/clipping.glsl?raw";
  import type { CanvasTool, CanvasToolHost } from "./tools/CanvasToolHost";
  import { imageToCss, zoomPercent, type ViewTransform } from "./transform";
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
    /** Cảnh báo cháy/tối (REQ-U04-15); `J` và nút gọi `toggleClipping`. */
    clipping?: boolean;
  }
  let { sessionId, source, imageW, imageH, view = $bindable(), tools, uncropped, clipping = $bindable(false) }: Props = $props();

  const FRAME_TIMEOUT_MS = 1000;

  let canvas: HTMLCanvasElement;
  let renderer: FrameRenderer | undefined;
  let frames: FrameHolder | undefined;
  // Lớp 2 (REQ-U04-17): canvas WebGL2 riêng nằm giữa ảnh và công cụ, lấy mẫu khung CPU đã giữ.
  let clipCanvas: HTMLCanvasElement;
  let clipGl: WebGL2RenderingContext | null = null;
  let clipProgram: WebGLProgram | null = null;
  let clipColors = { hi: [0, 0, 0], shadow: [0, 0, 0] };
  let clipShown = false;
  const clipTex: (WebGLTexture | null)[] = [null, null];
  let clipUploaded: (object | null)[] = [null, null];
  let clipRect: WebGLUniformLocation | null = null;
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
    initClipping();
    requestDraw();
  }

  function initClipping() {
    const gl = clipCanvas.getContext("webgl2", { antialias: false, depth: false, premultipliedAlpha: false });
    clipGl = gl;
    if (!gl) return;
    const program = gl.createProgram()!;
    for (const stage of ["VERTEX", "FRAGMENT"] as const) {
      const shader = gl.createShader(gl[`${stage}_SHADER`])!;
      gl.shaderSource(shader, `#version 300 es\n#define ${stage}\n${clippingGlsl}`);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
      console.error(`canvas clipping shader: ${gl.getProgramInfoLog(program)}`);
      clipGl = null;
      return;
    }
    gl.useProgram(program);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform1i(gl.getUniformLocation(program, "u_tex"), 0);
    // Màu từ token CSS (`--clip-highlight`, `--clip-shadow`); thiếu token thì dùng đen.
    const style = getComputedStyle(clipCanvas);
    const rgb = (name: string): [number, number, number] => {
      const n = parseInt(style.getPropertyValue(name).trim().slice(1), 16) || 0;
      return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
    };
    gl.uniform3f(gl.getUniformLocation(program, "u_hi"), ...rgb("--clip-highlight"));
    gl.uniform3f(gl.getUniformLocation(program, "u_shadow"), ...rgb("--clip-shadow"));
    clipProgram = program;
    clipRect = gl.getUniformLocation(program, "u_rect");
    clipUploaded = [null, null];
    for (let i = 0; i < 2; i++) {
      const tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      // Lấy mẫu NEAREST để ngưỡng 255/0 đọc đúng texel (không trộn với láng giềng).
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      clipTex[i] = tex;
    }
  }

  /** Lớp cảnh báo: vẽ sọc/chấm trên các khung đang giữ (full, detail); tắt thì xóa một lần. */
  function drawClipping(v: ViewTransform) {
    const gl = clipGl;
    if (!gl || !clipProgram || !frames || (!clipping && !clipShown)) return;
    const w = Math.round(v.canvasCssW * v.dpr);
    const h = Math.round(v.canvasCssH * v.dpr);
    if (clipCanvas.width !== w) clipCanvas.width = w;
    if (clipCanvas.height !== h) clipCanvas.height = h;
    clipShown = clipping;
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!clipping) return;
    // Cùng quy tắc canh pixel với FrameRenderer để viền khớp lớp ảnh.
    const nearest = v.scale * v.dpr >= 1 - 1e-6;
    const snap = (css: number) => (nearest ? Math.round(css * v.dpr) / v.dpr : css);
    const t = { ...v, tx: snap(v.tx), ty: snap(v.ty) };
    gl.useProgram(clipProgram);
    for (const [i, f] of [frames.full, frames.detail].entries()) {
      const tex = clipTex[i];
      if (!f || !tex) continue;
      gl.bindTexture(gl.TEXTURE_2D, tex);
      if (clipUploaded[i] !== f) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, f.meta.w, f.meta.h, 0, gl.RGBA, gl.UNSIGNED_BYTE, f.px);
        clipUploaded[i] = f;
      }
      const r = f.meta.roi ?? { x: 0, y: 0, w: v.imageW, h: v.imageH };
      const [x0, y0] = imageToCss(t, r.x, r.y);
      const [x1, y1] = imageToCss(t, r.x + r.w, r.y + r.h);
      gl.uniform4f(clipRect, x0 / t.canvasCssW, y0 / t.canvasCssH, x1 / t.canvasCssW, y1 / t.canvasCssH);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
  }

  /** Bật/tắt cảnh báo cháy/tối; gọi từ phím `J` và nút (REQ-U04-15). */
  export function toggleClipping() {
    clipping = !clipping;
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
      drawClipping(view);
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
    void clipping;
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
  <canvas bind:this={clipCanvas} class="clip" aria-hidden="true"></canvas>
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
  .clip,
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
