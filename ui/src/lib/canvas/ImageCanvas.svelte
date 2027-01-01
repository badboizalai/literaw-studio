<script module lang="ts">
  import type { ModuleId } from "../shell/registry/panels";
  import { DEFAULT_SHORTCUTS, type ShortcutAction, type ShortcutSpec } from "../shell/registry/shortcuts";

  export type CompareAction = "peek" | "split" | "orientation";

  // Registry chỉ nhận một phạm vi mỗi hành động: để `global` và chặn theo module ở `enabledWhen`.
  const spec = (actionId: string, key: string, toolKey: string): ShortcutSpec => ({
    actionId,
    keys: [key],
    scope: "global",
    toolKey,
  });
  const SPECS: Record<CompareAction, ShortcutSpec> = {
    peek: DEFAULT_SHORTCUTS.find((a) => a.actionId === "view.before_after")!,
    split: spec("view.compare_split", "KeyY", "view.compare.split"),
    orientation: spec("view.compare_orientation", "Shift+KeyY", "view.compare.orientation"),
  };
  const CANVAS_MODULES: readonly ModuleId[] = ["edit", "retouch", "effects"];

  /** Hành động để shell đăng ký một lần vào ShortcutRegistry; `controls` = canvas đang hiển thị. */
  export function compareShortcuts(
    controls: () => { act(action: CompareAction): void } | undefined,
    module: () => ModuleId,
  ): ShortcutAction[] {
    return (Object.keys(SPECS) as CompareAction[]).map((action) => ({
      ...SPECS[action],
      enabledWhen: () => CANVAS_MODULES.includes(module()) && controls() !== undefined,
      run: () => controls()?.act(action),
    }));
  }
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, events, type CompareMode as IpcCompareMode } from "../ipc/bindings";
  import { settings } from "../settings/store.svelte";
  import { keyParts } from "../shell/ModuleTabs.svelte";
  import { compareStore, type CompareBase } from "./compare/compareStore.svelte";
  import Divider from "./compare/Divider.svelte";
  import { afterLabel, beforeLabel } from "./compare/labels";
  import { FrameHolder, FrameRenderer, type FrameMeta, type FrameSource, type Pass, type Rect } from "./frames";
  import clippingGlsl from "./layers/clipping.glsl?raw";
  import { MaskOverlayController, MaskOverlayRenderer, type MaskOverlayState } from "./maskOverlay";
  import type { CanvasTool, CanvasToolHost } from "./tools/CanvasToolHost";
  import { imageToCss, zoomPercent, type ViewTransform } from "./transform";
  import { fitView, isFit, zoomAt } from "./zoom";

  interface Props {
    sessionId: string;
    source: FrameSource;
    onpresent?: (frame: FrameMeta) => void;
    /** Kích thước khung V (sau crop), pixel L0. */
    imageW: number;
    imageH: number;
    view?: ViewTransform;
    tools?: CanvasToolHost;
    /** Khung P cho công cụ `wantsUncropped`; crop chuẩn hóa (geom_view_map), angle theo độ (REQ-P10-11). */
    uncropped?: { width: number; height: number; crop: { x: number; y: number; w: number; h: number }; angle?: number };
    /** Cảnh báo cháy/tối (REQ-U04-15); `J` và nút gọi `toggleClipping`. */
    clipping?: boolean;
    /** Trạng thái overlay mask của M01 (REQ-U04-16); vắng = tắt. */
    maskOverlay?: MaskOverlayState;
    /** Khóa nhớ trạng thái so sánh (REQ-U04-14); vắng = theo phiên. */
    imageId?: string;
    /** Module Retouch: cho chọn `base: pre_retouch` (REQ-U04-12). */
    retouch?: boolean;
    /** Tier C không tự `prepare` khung Trước, chỉ render khi cần. */
    tierC?: boolean;
    /** Cờ `compare-side-by-side` (plan §5). */
    sideBySide?: boolean;
  }
  let {
    sessionId,
    source,
    onpresent,
    imageW,
    imageH,
    view = $bindable(),
    tools,
    uncropped,
    clipping = $bindable(false),
    maskOverlay,
    imageId,
    retouch = false,
    tierC = false,
    sideBySide = true,
  }: Props = $props();

  const FRAME_TIMEOUT_MS = 1000;
  const IDLE_PREPARE_MS = 500;

  let canvas: HTMLCanvasElement;
  let renderer: FrameRenderer | undefined;
  let frames: FrameHolder | undefined;
  let beforeFrames: FrameHolder | undefined;
  let presented: FrameMeta | undefined;
  let hasBefore = $state(false);
  let activity = $state(0); // đổi khi core render lại: khung Trước cần chuẩn bị lại
  // Lớp 2 (REQ-U04-17): canvas WebGL2 riêng nằm giữa ảnh và công cụ, lấy mẫu khung CPU đã giữ.
  let clipCanvas: HTMLCanvasElement;
  let clipGl: WebGL2RenderingContext | null = null;
  let clipProgram: WebGLProgram | null = null;
  let clipShown = false;
  const clipTex: (WebGLTexture | null)[] = []; // (full, detail) × (Đã chỉnh, Gốc)
  let clipUploaded: object[] = [];
  let clipRect: WebGLUniformLocation | null = null;
  // Lớp 3 (REQ-U04-17): overlay mask (M01) nằm giữa cảnh báo cháy và lớp công cụ.
  let maskCanvas: HTMLCanvasElement;
  let maskRenderer: MaskOverlayRenderer | undefined;
  let maskController: MaskOverlayController | undefined;
  let raf = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let device = $state.raw<{ w: number; h: number; dpr: number }>();
  let waiting = $state(false);
  let glReady = $state(true);
  let overlay = $state<HTMLCanvasElement>();
  let tool = $state.raw<CanvasTool | null>(untrack(() => tools?.active ?? null));
  const full = $derived(tool?.wantsUncropped ? uncropped : undefined);

  const compare = $derived(compareStore.get(imageId ?? sessionId));
  const mode = $derived(compare.mode === "side_by_side" && !sideBySide ? "split" : compare.mode);
  const sided = $derived(mode === "side_by_side");
  const vertical = $derived(compare.orientation === "vertical");
  const peeking = $derived(compare.peek && !sided);
  const comparing = $derived(mode !== "off" || compare.peek);
  const base = $derived<CompareBase>(retouch ? compare.base : "original");
  /** Kích thước một khung (pixel thiết bị); cạnh nhau = nửa vùng làm việc (Q-U04-08). */
  const pane = $derived.by(() => {
    if (!device) return undefined;
    const { w, h, dpr } = device;
    if (!sided) return { w, h, dpr };
    return vertical ? { w: Math.floor(w / 2), h, dpr } : { w, h: Math.floor(h / 2), dpr };
  });

  function initGl() {
    const gl = canvas.getContext("webgl2", { antialias: false, depth: false, premultipliedAlpha: false });
    if (gl) renderer = new FrameRenderer(gl);
    else console.error("canvas: WebGL2 unavailable");
    glReady = gl !== null;
    initClipping();
    maskRenderer = new MaskOverlayRenderer(maskCanvas);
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
    clipUploaded = [];
    for (let i = 0; i < 4; i++) {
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
  function drawClipping(v: ViewTransform, w: number, h: number, passes: Pass[]) {
    const gl = clipGl;
    if (!gl || !clipProgram || (!clipping && !clipShown)) return;
    if (clipCanvas.width !== w) clipCanvas.width = w;
    if (clipCanvas.height !== h) clipCanvas.height = h;
    clipShown = clipping;
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!clipping) return;
    // Cùng quy tắc canh pixel với FrameRenderer để viền khớp lớp ảnh.
    const nearest = v.scale * v.dpr >= 1 - 1e-6;
    const snap = (css: number) => (nearest ? Math.round(css * v.dpr) / v.dpr : css);
    const t = { ...v, tx: snap(v.tx), ty: snap(v.ty) };
    gl.useProgram(clipProgram);
    gl.enable(gl.SCISSOR_TEST);
    for (const { frames: held, slot, box, clip } of passes) {
      gl.viewport(...box);
      gl.scissor(...clip);
      for (const [n, f] of [held.full, held.detail].entries()) {
        const i = slot * 2 + n;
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
  }

  /** Khung nào vẽ ở đâu trên canvas `w`×`h` (REQ-U04-08/-09/-11). */
  function layout(w: number, h: number): Pass[] {
    const all: Rect = [0, 0, w, h];
    const after = (box: Rect, clip = box): Pass => ({ frames: frames!, slot: 0, box, clip });
    const before = (box: Rect, clip = box): Pass => ({ frames: beforeFrames!, slot: 1, box, clip });
    if (sided) {
      const pw = pane?.w ?? w;
      const ph = pane?.h ?? h;
      return vertical
        ? [before([0, 0, pw, h]), after([w - pw, 0, pw, h])]
        : [before([0, h - ph, w, ph]), after([0, 0, w, ph])];
    }
    // Chưa có khung Trước thì giữ khung Đã chỉnh, không để trống (REQ-U04-20).
    if (peeking) return [hasBefore ? before(all) : after(all)];
    if (mode !== "split") return [after(all)];
    const at = Math.round(compare.divider * (vertical ? w : h));
    const first: Rect = vertical ? [0, 0, at, h] : [0, h - at, w, at];
    const rest: Rect = vertical ? [at, 0, w - at, h] : [0, 0, w, h - at];
    return [after(all, hasBefore ? rest : all), before(all, first)];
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
      const w = device?.w ?? Math.round(view.canvasCssW * view.dpr);
      const h = device?.h ?? Math.round(view.canvasCssH * view.dpr);
      // Đổi kích thước xóa canvas, nên làm ngay trước khi vẽ.
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      const passes = layout(w, h);
      renderer.draw(view, passes);
      const shown = passes.find((pass) => pass.slot === 0)?.frames;
      const meta = shown?.detail?.meta ?? shown?.full?.meta;
      if (meta && meta !== presented) {
        presented = meta;
        onpresent?.(meta);
      }
      drawClipping(view, w, h, passes);
      if (maskController) {
        maskRenderer?.draw(view, w, h, passes, maskController.mode, maskController.vToO, maskController.mask);
      }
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

  export function act(action: CompareAction) {
    if (action === "peek") compare.peek = true;
    else if (action === "split") compare.mode = compare.mode === "split" ? "off" : "split";
    else compare.orientation = vertical ? "horizontal" : "vertical";
  }

  // Registry chỉ báo keydown; nhớ phím vừa nhấn để biết lúc nhả (kể cả khi người dùng gán phím khác).
  let lastCode = "";
  let peekCode = "";
  $effect(() => {
    if (compare.peek) peekCode = lastCode;
  });
  $effect(() => {
    const state = compare;
    return () => (state.peek = false); // đổi ảnh hoặc gỡ canvas
  });
  const endPeek = () => (compare.peek = false);

  async function sendCompare(id: string, to: IpcCompareMode, b: CompareBase) {
    try {
      await commands.devCompareSet(id, to, b);
    } catch (e) {
      console.warn(e);
    }
  }

  $effect(() => {
    const id = sessionId;
    const b = base;
    if (!comparing) return;
    void sendCompare(id, "show", b);
    return () => void sendCompare(id, untrack(() => tierC) ? "off" : "prepare", b);
  });

  // REQ-U04-13: chuẩn bị khung Trước sau 500 ms rảnh.
  $effect(() => {
    const id = sessionId;
    const b = base;
    void view;
    void activity;
    if (comparing || tierC) return;
    const idle = setTimeout(() => void sendCompare(id, "prepare", b), IDLE_PREPARE_MS);
    return () => clearTimeout(idle);
  });

  // Khung của `base` cũ không được hiện dưới nhãn của `base` mới.
  let heldBase: CompareBase | undefined;
  $effect(() => {
    if (heldBase && heldBase !== base && beforeFrames) {
      beforeFrames.full = beforeFrames.detail = null;
      hasBefore = false;
    }
    heldBase = base;
  });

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
    if (!pane) return;
    const { w, h, dpr } = pane;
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
    void [mode, peeking, vertical, compare.divider, hasBefore, device];
    if (view) requestDraw();
  });

  $effect(() => {
    const held = new FrameHolder(sessionId);
    const heldBefore = new FrameHolder(sessionId);
    const current = source;
    frames = held;
    beforeFrames = heldBefore;
    hasBefore = false;
    frameArrived();
    expectFrame();
    requestDraw();
    void current.start((meta, px) => {
      if (meta.variant === "before") {
        if (!heldBefore.accept(meta, px)) return;
        hasBefore = true;
      } else {
        if (!held.accept(meta, px)) return;
        frameArrived();
        maskController?.notifyParamsVersion(meta.version);
      }
      requestDraw();
    });
    return () => current.stop();
  });

  $effect(() => {
    const ctrl = new MaskOverlayController(sessionId, requestDraw);
    maskController = ctrl;
    void ctrl.start();
    const hookWindow =
      import.meta.env.DEV || import.meta.env.MODE === "test"
        ? (window as Window & { __literawMaskOverlay?: (next: MaskOverlayState | undefined) => void })
        : undefined;
    if (hookWindow) {
      hookWindow.__literawMaskOverlay = (next) => ctrl.setOverlay(next?.maskId ?? null, next?.mode ?? "off");
    }
    return () => {
      if (hookWindow) delete hookWindow.__literawMaskOverlay;
      ctrl.dispose();
      if (maskController === ctrl) maskController = undefined;
    };
  });

  $effect(() => {
    void sessionId;
    const next = maskOverlay;
    maskController?.setOverlay(next?.maskId ?? null, next?.mode ?? "off");
  });

  $effect(() => {
    const id = sessionId;
    const subs = [
      events.devDegraded.listen(({ payload: p }) => {
        if (p.sessionId === id && p.reason === "gpu_lost") waiting = true;
      }),
      events.devRenderState.listen(({ payload: p }) => {
        if (p.sessionId !== id || p.state === "idle") return;
        activity++;
        expectFrame();
      }),
    ];
    return () => subs.forEach((sub) => void sub.then((off) => off()));
  });
</script>

<svelte:window
  onkeydowncapture={(e) => (lastCode = e.code)}
  onkeyup={(e) => e.code === peekCode && endPeek()}
  onblur={endPeek}
/>

<div class="viewport" data-canvas-bg={settings.value?.ui.canvas_bg ?? "dark"}>
  <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role (REQ-U04-21) -->
  <canvas
    bind:this={canvas}
    role="img"
    aria-label={t("common.canvas.aria", { zoom: Math.round(view ? zoomPercent(view) : 100), mode })}
  ></canvas>
  <canvas bind:this={clipCanvas} class="clip" aria-hidden="true"></canvas>
  <canvas bind:this={maskCanvas} class="mask" aria-hidden="true"></canvas>
  {#if tools}
    <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role (bề mặt công cụ nhận phím, REQ-U04-18) -->
    <canvas
      bind:this={overlay}
      class="tools"
      class:active={tool}
      class:after-pane={sided}
      class:vertical
      style:cursor={tool?.cursor}
      role="application"
      tabindex={tool ? 0 : -1}
      aria-hidden={!tool}
      aria-label={tool ? tTool(tool.toolKey, "label") : undefined}
    ></canvas>
  {/if}
  {#if mode === "split" && !peeking}
    <Divider {compare} />
  {/if}
  {#if (peeking || mode !== "off") && hasBefore}
    <span class="compare-label first">{beforeLabel(base)}</span>
  {/if}
  {#if mode !== "off" && !peeking}
    <span class="compare-label second" class:vertical>{afterLabel()}</span>
  {/if}
  <div class="compare-controls">
    <button
      type="button"
      data-compare="split"
      aria-pressed={mode === "split"}
      use:help={{ key: "view.compare.split", shortcut: keyParts(SPECS.split.keys[0]) }}
      onclick={() => act("split")}>{tTool("view.compare.split", "label")}</button
    >
    {#if sideBySide}
      <button
        type="button"
        data-compare="side_by_side"
        aria-pressed={sided}
        use:help={"view.compare.side_by_side"}
        onclick={() => (compare.mode = sided ? "off" : "side_by_side")}
        >{tTool("view.compare.side_by_side", "label")}</button
      >
    {/if}
    <button
      type="button"
      data-compare="orientation"
      disabled={mode === "off"}
      use:help={{ key: "view.compare.orientation", shortcut: keyParts(SPECS.orientation.keys[0]) }}
      onclick={() => act("orientation")}>{tTool("view.compare.orientation", "label")}</button
    >
    {#if retouch}
      <select aria-label={tTool("view.compare.base", "label")} use:help={"view.compare.base"} bind:value={compare.base}>
        <option value="original">{beforeLabel("original")}</option>
        <option value="pre_retouch">{beforeLabel("pre_retouch")}</option>
      </select>
    {/if}
  </div>
  <div class="status" aria-live="polite">
    {#if waiting || !glReady || (comparing && !hasBefore)}<span>{t("common.canvas.loading")}</span>{/if}
  </div>
</div>

<style>
  .viewport {
    background: var(--image-canvas-bg);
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
  .mask,
  .tools {
    pointer-events: none;
    touch-action: none;
  }
  .tools.active {
    pointer-events: auto;
  }
  .tools.after-pane {
    top: 50%;
    height: 50%;
  }
  .tools.after-pane.vertical {
    top: 0;
    left: 50%;
    width: 50%;
    height: 100%;
  }
  .compare-label,
  .compare-controls {
    position: absolute;
  }
  .compare-label {
    padding: var(--sp-1) var(--sp-2);
    background: color-mix(in srgb, var(--bg-elevated) 85%, transparent);
    border-radius: var(--r-sm);
    color: var(--text-primary);
    font-size: var(--fs-sm);
    pointer-events: none;
  }
  .first {
    top: var(--sp-3);
    left: var(--sp-3);
  }
  .second {
    right: var(--sp-3);
    bottom: var(--sp-3);
  }
  .second.vertical {
    top: var(--sp-3);
    bottom: auto;
  }
  .compare-controls {
    top: var(--sp-3);
    left: 50%;
    display: flex;
    gap: var(--sp-1);
    transform: translateX(-50%);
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
