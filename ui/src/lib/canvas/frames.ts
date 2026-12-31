// Khung preview → texture: lọc gen/session, giữ khung cuối, vẽ theo ViewTransform (REQ-U04-01/-03/-20).
import { FrameKind, parseHeader } from "../ipc/frames";
import imageGlsl from "./layers/image.glsl?raw";
import { imageToCss, type ViewTransform } from "./transform";

export interface FrameMeta {
  sessionId: string;
  gen: number;
  version: number;
  w: number;
  h: number;
  level: number;
  final?: boolean;
  /** Vùng khung V (px L0) mà khung phủ; vắng = toàn ảnh. */
  roi?: { x: number; y: number; w: number; h: number };
  /** Vắng = `after` (CHG-0044); `gen` chỉ lọc trong cùng `variant`, mỗi `variant` một `FrameHolder`. */
  variant?: "after" | "before";
}

/** `px`: RGBA8 sRGB khít hàng; nguồn được dùng lại vùng nhớ sau khi `cb` trả về (SPEC-F02). */
export interface FrameSource {
  start(cb: (meta: FrameMeta, px: Uint8Array) => void): Promise<void>;
  stop(): void;
}

const PREVIEW_HEADER_LEN = 16;

/** Tách thân PREVIEW_FRAME_C (SPEC-F04 binary-frames.md §2); `data` còn nén theo `codec`. */
export function parsePreviewFrame(sessionId: string, buf: ArrayBuffer) {
  const frame = parseHeader(buf);
  if (frame?.kind !== FrameKind.PreviewFrameC || frame.body.byteLength < PREVIEW_HEADER_LEN) return null;
  const b = frame.body;
  const meta: FrameMeta = {
    sessionId,
    gen: b.getUint32(0, true),
    version: b.getUint32(4, true),
    w: b.getUint16(8, true),
    h: b.getUint16(10, true),
    level: b.getUint8(12),
  };
  return { meta, codec: b.getUint8(13), data: new Uint8Array(buf, b.byteOffset + PREVIEW_HEADER_LEN) };
}

interface HeldFrame {
  meta: FrameMeta;
  px: Uint8Array;
}

/** Khung mới nhất của một session. Giữ bản sao CPU để vẽ lại khi WebGL mất context. */
export class FrameHolder {
  full: HeldFrame | null = null;
  /** Khung có `roi`, vẽ trên `full` để vùng ngoài roi không trống. */
  detail: HeldFrame | null = null;
  private gen = -1;

  constructor(private readonly sessionId: string) {}

  accept(meta: FrameMeta, px: Uint8Array): boolean {
    if (meta.sessionId !== this.sessionId || meta.gen < this.gen) return false;
    if (px.length === 0 || px.length !== meta.w * meta.h * 4) {
      console.warn(`canvas: rejected frame ${meta.w}x${meta.h} (${px.length} B)`);
      return false;
    }
    this.gen = meta.gen;
    const slot = meta.roi ? "detail" : "full";
    const old = this[slot]?.px;
    const copy = old?.length === px.length ? old : new Uint8Array(px.length);
    copy.set(px);
    this[slot] = { meta, px: copy };
    if (slot === "full" && this.detail && this.detail.meta.gen < meta.gen) this.detail = null;
    return true;
  }
}

interface Layer {
  tex: WebGLTexture;
  uploaded: HeldFrame | null;
}

/** Hình chữ nhật pixel thiết bị, gốc dưới-trái (GL): x, y, w, h. */
export type Rect = [number, number, number, number];

/** Một khung vẽ vào `box` (viewport), cắt theo `clip` (scissor). */
export interface Pass {
  frames: FrameHolder;
  slot: 0 | 1; // bộ texture riêng cho Đã chỉnh / Gốc, đổi qua lại không upload lại
  box: Rect;
  clip: Rect;
}

export class FrameRenderer {
  private readonly rect: WebGLUniformLocation | null;
  private readonly layers: Layer[][];

  constructor(private readonly gl: WebGL2RenderingContext) {
    const program = gl.createProgram();
    for (const stage of ["VERTEX", "FRAGMENT"] as const) {
      const shader = gl.createShader(gl[`${stage}_SHADER`])!;
      gl.shaderSource(shader, `#version 300 es\n#define ${stage}\n${imageGlsl}`);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost())
      throw new Error(`canvas shader: ${gl.getProgramInfoLog(program)}`);
    gl.useProgram(program);
    this.rect = gl.getUniformLocation(program, "u_rect");
    this.layers = [0, 1].map(() => [this.layer(), this.layer()]);
  }

  private layer(): Layer {
    const { gl } = this;
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return { tex, uploaded: null };
  }

  draw(view: ViewTransform, passes: Pass[]): void {
    const { gl } = this;
    gl.disable(gl.SCISSOR_TEST);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.SCISSOR_TEST);
    for (const { frames, slot, box, clip } of passes) {
      gl.viewport(...box);
      gl.scissor(...clip);
      this.drawLayer(this.layers[slot][0], frames.full, view);
      this.drawLayer(this.layers[slot][1], frames.detail, view);
    }
  }

  private drawLayer(layer: Layer, frame: HeldFrame | null, view: ViewTransform): void {
    if (!frame) return;
    const { gl } = this;
    const { w, h, roi } = frame.meta;
    gl.bindTexture(gl.TEXTURE_2D, layer.tex);
    if (layer.uploaded !== frame) {
      const last = layer.uploaded?.meta;
      if (last?.w === w && last.h === h)
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, frame.px);
      else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, frame.px);
      layer.uploaded = frame;
    }

    const nearest = view.scale * view.dpr >= 1 - 1e-6;
    // NEAREST lệch nửa pixel thiết bị sẽ lấy mẫu đúng ranh giới texel, nên canh ảnh theo lưới pixel.
    const snap = (css: number) => (nearest ? Math.round(css * view.dpr) / view.dpr : css);
    const t = { ...view, tx: snap(view.tx), ty: snap(view.ty) };
    const r = roi ?? { x: 0, y: 0, w: view.imageW, h: view.imageH };
    const [x0, y0] = imageToCss(t, r.x, r.y);
    const [x1, y1] = imageToCss(t, r.x + r.w, r.y + r.h);
    gl.uniform4f(this.rect, x0 / t.canvasCssW, y0 / t.canvasCssH, x1 / t.canvasCssW, y1 / t.canvasCssH);
    const filter = nearest ? gl.NEAREST : gl.LINEAR;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
}

/** The 32-byte LRPF header from SPEC-F02, shared by ChannelRaw and SharedBuffer sinks. */
export function unpackRawFrame(buf: ArrayBuffer, meta: FrameMeta & { final: boolean }): Uint8Array | null {
  const headerBytes = 32;
  if (buf.byteLength < headerBytes) return null;
  const header = new DataView(buf);
  const w = header.getUint32(4, true);
  const h = header.getUint32(8, true);
  const stride = header.getUint32(12, true);
  const rowBytes = w * 4;
  if (
    header.getUint32(0, true) !== 0x4c525046 ||
    !w || !h || w !== meta.w || h !== meta.h || stride < rowBytes ||
    header.getUint16(16, true) !== 1 ||
    Boolean(header.getUint16(18, true) & 1) !== meta.final ||
    header.getUint32(20, true) !== meta.gen ||
    header.getBigUint64(24, true) !== BigInt(meta.version) ||
    buf.byteLength - headerBytes < stride * h
  ) return null;

  const px = new Uint8Array(buf, headerBytes, stride * h);
  if (stride === rowBytes) return px;
  const packed = new Uint8Array(rowBytes * h);
  for (let y = 0; y < h; y++) packed.set(px.subarray(y * stride, y * stride + rowBytes), y * rowBytes);
  return packed;
}
