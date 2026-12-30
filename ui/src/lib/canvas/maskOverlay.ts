// Overlay mask (SPEC-U04 REQ-U04-16/-17, canvas-layers.md §3):
// tải R8 từ `literaw://mask/{sessionId}/{maskId}?v=<paramsVersion>`, nghịch đảo `o_to_v` từ `geom_view_map`
// và ghép chế độ `red`/`bw`/`color_on_bw` lên lớp 3 của canvas.
import { commands, events, type DevMaskState, type GeomViewMap, type OverlayMode } from "../ipc/bindings";
import type { Pass } from "./frames";
import maskGlsl from "./layers/mask.glsl?raw";
import { imageToCss, type ViewTransform } from "./transform";

/** Ma trận 3×3 theo hàng (row-major). */
export type Mat3 = readonly [number, number, number, number, number, number, number, number, number];

export const IDENTITY_MAT3: Mat3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];
export const DEFAULT_MASK_COLOR: readonly [number, number, number] = [1, 59 / 255, 59 / 255];

export interface MaskOverlayState {
  maskId: string | null;
  mode: OverlayMode;
}

export interface LoadedMask {
  width: number;
  height: number;
  /** Dữ liệu R8 thô (`width * height` byte) hoặc ảnh đã giải mã (`HTMLImageElement`/`ImageBitmap`). */
  data: Uint8Array | TexImageSource;
}

export interface MaskOverlayDeps {
  getOverlayUrl?: (sessionId: string, maskId: string) => Promise<string>;
  getViewMap?: (sessionId: string) => Promise<GeomViewMap>;
  loadMask?: (url: string, signal: AbortSignal) => Promise<LoadedMask>;
  listenMaskState?: (cb: (ev: DevMaskState) => void) => Promise<() => void>;
}

const MODE_CODE: Record<OverlayMode, number> = {
  off: 0,
  red: 1,
  bw: 2,
  color_on_bw: 3,
};

/** Nghịch đảo ma trận 3×3 row-major; trả `null` nếu suy biến hoặc có phần tử không hữu hạn. */
export function invertMat3(m: readonly (number | null)[]): Mat3 | null {
  if (m.length !== 9) return null;
  const a: number[] = [];
  for (let i = 0; i < 9; i++) {
    const v = m[i];
    if (typeof v !== "number" || !Number.isFinite(v)) return null;
    a.push(v);
  }
  const [m00, m01, m02, m10, m11, m12, m20, m21, m22] = a;
  const c00 = m11 * m22 - m12 * m21;
  const c01 = m12 * m20 - m10 * m22;
  const c02 = m10 * m21 - m11 * m20;
  const det = m00 * c00 + m01 * c01 + m02 * c02;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return null;
  const inv = 1 / det;
  const n = (x: number) => (x === 0 ? 0 : x);
  return [
    n(c00 * inv),
    n((m02 * m21 - m01 * m22) * inv),
    n((m01 * m12 - m02 * m11) * inv),
    n(c01 * inv),
    n((m00 * m22 - m02 * m20) * inv),
    n((m02 * m10 - m00 * m12) * inv),
    n(c02 * inv),
    n((m01 * m20 - m00 * m21) * inv),
    n((m00 * m11 - m01 * m10) * inv),
  ];
}

/** Đổi ma trận 3×3 row-major sang column-major cho `gl.uniformMatrix3fv(loc, false, ...)`. */
export function toColumnMajor(m: Mat3): Float32Array {
  return new Float32Array([m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]]);
}

/** Ánh xạ tọa độ chuẩn hóa khung V → khung O; trả `null` nếu ngoài `[0, 1]²` (α = 0). */
export function mapViewToMask(vToO: Mat3, u: number, v: number): [number, number] | null {
  const x = vToO[0] * u + vToO[1] * v + vToO[2];
  const y = vToO[3] * u + vToO[4] * v + vToO[5];
  const w = vToO[6] * u + vToO[7] * v + vToO[8];
  if (Math.abs(w) <= 1e-6) return null;
  const mu = x / w;
  const mv = y / w;
  if (mu < 0 || mu > 1 || mv < 0 || mv > 1) return null;
  return [mu, mv];
}

/** Công thức ghép tham chiếu trên CPU, khớp `mask.glsl` và `canvas-layers.md §3`. */
export function compositeMaskPixel(
  mode: OverlayMode,
  img: readonly [number, number, number],
  alpha: number,
  maskColor: readonly [number, number, number] = DEFAULT_MASK_COLOR,
): [number, number, number] {
  const a = Math.min(Math.max(alpha, 0), 1);
  if (mode === "red") {
    const w = 0.5 * a;
    return [
      img[0] * (1 - w) + maskColor[0] * w,
      img[1] * (1 - w) + maskColor[1] * w,
      img[2] * (1 - w) + maskColor[2] * w,
    ];
  }
  if (mode === "bw") return [a, a, a];
  if (mode === "color_on_bw") {
    const luma = 0.2126 * img[0] + 0.7152 * img[1] + 0.0722 * img[2];
    return [luma + (img[0] - luma) * a, luma + (img[1] - luma) * a, luma + (img[2] - luma) * a];
  }
  return [img[0], img[1], img[2]];
}

/** Phân tích màu CSS `#rrggbb` hoặc `rgb(...)`/`rgba(...)` sang RGB chuẩn hóa `0..1`. */
export function parseCssRgb(
  value: string,
  fallback: readonly [number, number, number] = DEFAULT_MASK_COLOR,
): [number, number, number] {
  const s = value.trim();
  const hex = /^#([0-9a-f]{6})$/i.exec(s);
  if (hex) {
    const n = parseInt(hex[1], 16);
    return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
  }
  const rgb = /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)/i.exec(s);
  if (rgb) {
    return [Number(rgb[1]) / 255, Number(rgb[2]) / 255, Number(rgb[3]) / 255];
  }
  return [fallback[0], fallback[1], fallback[2]];
}

async function defaultGetOverlayUrl(sessionId: string, maskId: string): Promise<string> {
  const res = await commands.maskGetOverlay(sessionId, maskId);
  if (res.status === "error") throw new Error(res.error.code);
  return res.data;
}

async function defaultGetViewMap(sessionId: string): Promise<GeomViewMap> {
  const res = await commands.geomViewMap(sessionId);
  if (res.status === "error") throw new Error(res.error.code);
  return res.data;
}

function defaultLoadMask(url: string, signal: AbortSignal): Promise<LoadedMask> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(new DOMException("Aborted", "AbortError"));
      return;
    }
    const img = new Image();
    img.crossOrigin = "anonymous";
    const onAbort = () => {
      img.src = "";
      reject(new DOMException("Aborted", "AbortError"));
    };
    signal.addEventListener("abort", onAbort, { once: true });
    img.onload = () => {
      signal.removeEventListener("abort", onAbort);
      resolve({ width: img.naturalWidth, height: img.naturalHeight, data: img });
    };
    img.onerror = () => {
      signal.removeEventListener("abort", onAbort);
      reject(new Error(`mask overlay load failed: ${url}`));
    };
    img.src = url;
  });
}

function defaultListenMaskState(cb: (ev: DevMaskState) => void): Promise<() => void> {
  return events.devMaskState.listen(({ payload }) => cb(payload));
}

/**
 * Điều phối tải URL mask theo `paramsVersion` và ma trận `geom_view_map` cho một phiên.
 * Gọi `onChange` ngay khi tải xong hoặc khi chế độ thay đổi để canvas vẽ lại trong ≤ 1 khung hình.
 */
export class MaskOverlayController {
  mode: OverlayMode = "off";
  maskId: string | null = null;
  mask: LoadedMask | null = null;
  vToO: Mat3 = IDENTITY_MAT3;

  private readonly getOverlayUrl: (sessionId: string, maskId: string) => Promise<string>;
  private readonly getViewMap: (sessionId: string) => Promise<GeomViewMap>;
  private readonly loadMask: (url: string, signal: AbortSignal) => Promise<LoadedMask>;
  private readonly listenMaskState: (cb: (ev: DevMaskState) => void) => Promise<() => void>;
  private unlisten: (() => void) | null = null;
  private abort: AbortController | null = null;
  private seq = 0;
  private loadedUrl: string | null = null;
  private lastVersion = -1;
  private disposed = false;

  constructor(
    private readonly sessionId: string,
    private readonly onChange: () => void,
    deps: MaskOverlayDeps = {},
  ) {
    this.getOverlayUrl = deps.getOverlayUrl ?? defaultGetOverlayUrl;
    this.getViewMap = deps.getViewMap ?? defaultGetViewMap;
    this.loadMask = deps.loadMask ?? defaultLoadMask;
    this.listenMaskState = deps.listenMaskState ?? defaultListenMaskState;
  }

  async start(): Promise<void> {
    if (this.disposed) return;
    const off = await this.listenMaskState((ev) => {
      if (this.disposed || ev.sessionId !== this.sessionId) return;
      if (this.mode === "off" || !this.maskId || ev.maskId !== this.maskId) return;
      if (ev.version > this.lastVersion) {
        this.lastVersion = ev.version;
        void this.refresh();
      }
    });
    if (this.disposed) {
      off();
      return;
    }
    this.unlisten = off;
  }

  setOverlay(maskId: string | null, mode: OverlayMode): void {
    const idChanged = this.maskId !== maskId;
    const modeChanged = this.mode !== mode;
    this.maskId = maskId;
    this.mode = mode;
    if (mode === "off" || !maskId) {
      this.abort?.abort();
      this.abort = null;
      this.seq++;
      if (idChanged || modeChanged) this.onChange();
      return;
    }
    if (idChanged) {
      this.loadedUrl = null;
      this.mask = null;
      this.lastVersion = -1;
    }
    if (modeChanged && !idChanged && this.mask) this.onChange();
    void this.refresh();
  }

  /** Gọi khi khung preview mang `paramsVersion` mới (ví dụ vừa đổi crop/xoay) để cập nhật `geom_view_map`. */
  notifyParamsVersion(version: number): void {
    if (this.disposed || this.mode === "off" || !this.maskId) return;
    if (version > this.lastVersion) {
      this.lastVersion = version;
      void this.refresh();
    }
  }

  async refresh(): Promise<void> {
    if (this.disposed || this.mode === "off" || !this.maskId) return;
    const maskId = this.maskId;
    const token = ++this.seq;
    this.abort?.abort();
    const controller = new AbortController();
    this.abort = controller;

    try {
      const [url, viewMap] = await Promise.all([
        this.getOverlayUrl(this.sessionId, maskId),
        this.getViewMap(this.sessionId),
      ]);
      if (this.disposed || token !== this.seq) return;

      const inv = invertMat3(viewMap.oToV);
      if (inv) this.vToO = inv;
      if (viewMap.version > this.lastVersion) this.lastVersion = viewMap.version;

      if (url !== this.loadedUrl || !this.mask) {
        const loaded = await this.loadMask(url, controller.signal);
        if (this.disposed || token !== this.seq) return;
        this.mask = loaded;
        this.loadedUrl = url;
      }
      this.onChange();
    } catch (e) {
      if (e instanceof DOMException && e.name === "AbortError") return;
      console.warn("mask overlay refresh failed", e);
    }
  }

  dispose(): void {
    this.disposed = true;
    this.seq++;
    this.abort?.abort();
    this.abort = null;
    this.unlisten?.();
    this.unlisten = null;
  }
}

/** Bộ vẽ lớp 3 (mask overlay) trên canvas WebGL2 riêng, nằm giữa cảnh báo cháy và lớp công cụ. */
export class MaskOverlayRenderer {
  private readonly gl: WebGL2RenderingContext | null;
  private readonly program: WebGLProgram | null = null;
  private readonly uRect: WebGLUniformLocation | null = null;
  private readonly uViewRect: WebGLUniformLocation | null = null;
  private readonly uVToO: WebGLUniformLocation | null = null;
  private readonly uMode: WebGLUniformLocation | null = null;
  private readonly uMaskColor: WebGLUniformLocation | null = null;
  private readonly maskTex: WebGLTexture | null = null;
  private readonly imgTex: (WebGLTexture | null)[] = [];
  private imgUploaded: object[] = [];
  private uploadedMask: LoadedMask | null = null;
  private shown = false;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { antialias: false, depth: false, premultipliedAlpha: false });
    this.gl = gl;
    if (!gl) return;

    const program = gl.createProgram();
    if (!program) {
      this.gl = null;
      return;
    }
    for (const stage of ["VERTEX", "FRAGMENT"] as const) {
      const shader = gl.createShader(gl[`${stage}_SHADER`])!;
      gl.shaderSource(shader, `#version 300 es\n#define ${stage}\n${maskGlsl}`);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
      console.error(`canvas mask shader: ${gl.getProgramInfoLog(program)}`);
      this.gl = null;
      return;
    }
    gl.useProgram(program);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform1i(gl.getUniformLocation(program, "u_img"), 0);
    gl.uniform1i(gl.getUniformLocation(program, "u_mask"), 1);

    const style = typeof getComputedStyle === "function" ? getComputedStyle(canvas) : null;
    const maskColor = parseCssRgb(style?.getPropertyValue("--mask-overlay") ?? "", DEFAULT_MASK_COLOR);
    this.uMaskColor = gl.getUniformLocation(program, "u_mask_color");
    gl.uniform3f(this.uMaskColor, maskColor[0], maskColor[1], maskColor[2]);

    this.program = program;
    this.uRect = gl.getUniformLocation(program, "u_rect");
    this.uViewRect = gl.getUniformLocation(program, "u_view_rect");
    this.uVToO = gl.getUniformLocation(program, "u_v_to_o");
    this.uMode = gl.getUniformLocation(program, "u_mode");

    const maskTex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, maskTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    this.maskTex = maskTex;

    for (let i = 0; i < 4; i++) {
      const tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      this.imgTex[i] = tex;
    }
  }

  private uploadMask(mask: LoadedMask): void {
    const gl = this.gl;
    if (!gl || !this.maskTex || this.uploadedMask === mask) return;
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.maskTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    if (mask.data instanceof Uint8Array) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, mask.width, mask.height, 0, gl.RED, gl.UNSIGNED_BYTE, mask.data);
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, mask.data);
    }
    this.uploadedMask = mask;
  }

  draw(
    view: ViewTransform,
    w: number,
    h: number,
    passes: Pass[],
    mode: OverlayMode,
    vToO: Mat3,
    mask: LoadedMask | null,
  ): void {
    const gl = this.gl;
    const active = mode !== "off" && mask !== null;
    if (!gl || !this.program || (!active && !this.shown)) return;
    if (this.canvas.width !== w) this.canvas.width = w;
    if (this.canvas.height !== h) this.canvas.height = h;
    this.shown = active;
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!active || !mask) return;

    this.uploadMask(mask);
    const nearest = view.scale * view.dpr >= 1 - 1e-6;
    const snap = (css: number) => (nearest ? Math.round(css * view.dpr) / view.dpr : css);
    const t = { ...view, tx: snap(view.tx), ty: snap(view.ty) };

    gl.useProgram(this.program);
    gl.uniform1i(this.uMode, MODE_CODE[mode]);
    gl.uniformMatrix3fv(this.uVToO, false, toColumnMajor(vToO));
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.maskTex);
    gl.enable(gl.SCISSOR_TEST);

    for (const { frames: held, slot, box, clip } of passes) {
      gl.viewport(...box);
      gl.scissor(...clip);
      for (const [n, f] of [held.full, held.detail].entries()) {
        if (!f) continue;
        if (mode === "color_on_bw") {
          const idx = slot * 2 + n;
          const tex = this.imgTex[idx];
          if (tex) {
            gl.activeTexture(gl.TEXTURE0);
            gl.bindTexture(gl.TEXTURE_2D, tex);
            if (this.imgUploaded[idx] !== f) {
              gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, f.meta.w, f.meta.h, 0, gl.RGBA, gl.UNSIGNED_BYTE, f.px);
              this.imgUploaded[idx] = f;
            }
          }
        }
        const r = f.meta.roi ?? { x: 0, y: 0, w: view.imageW, h: view.imageH };
        const [x0, y0] = imageToCss(t, r.x, r.y);
        const [x1, y1] = imageToCss(t, r.x + r.w, r.y + r.h);
        gl.uniform4f(this.uRect, x0 / t.canvasCssW, y0 / t.canvasCssH, x1 / t.canvasCssW, y1 / t.canvasCssH);
        gl.uniform4f(
          this.uViewRect,
          r.x / view.imageW,
          r.y / view.imageH,
          r.w / view.imageW,
          r.h / view.imageH,
        );
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
    }
  }
}
