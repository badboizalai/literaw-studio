/**
 * WebGL2 single-texture preview renderer (`plan.md` §2.1, `contracts/preview-sink.md` §4).
 * Uses 1 persistent RGBA8 texture updated via `texSubImage2D`, supports pan/zoom (S3)
 * and 1/2-res bilinear upscale (S2), and provides `readPixelsTopDown()` for validation mode.
 */

import type { DirtyRect } from "./frameSource/types";

const VERT_SRC = `#version 300 es
precision highp float;
const vec2 POS[4] = vec2[4](
  vec2(-1.0, -1.0),
  vec2( 1.0, -1.0),
  vec2(-1.0,  1.0),
  vec2( 1.0,  1.0)
);
const vec2 UV[4] = vec2[4](
  vec2(0.0, 1.0),
  vec2(1.0, 1.0),
  vec2(0.0, 0.0),
  vec2(1.0, 0.0)
);
uniform vec2 u_pan;
uniform float u_zoom;
out vec2 v_uv;
void main() {
  vec2 p = POS[gl_VertexID] * u_zoom + u_pan;
  gl_Position = vec4(p, 0.0, 1.0);
  v_uv = UV[gl_VertexID];
}
`;

const FRAG_SRC = `#version 300 es
precision highp float;
uniform sampler2D u_tex;
in vec2 v_uv;
out vec4 fragColor;
void main() {
  fragColor = texture(u_tex, v_uv);
}
`;

export interface UploadTimings {
  uploadMs: number;
  drawMs: number;
}

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("Failed to allocate WebGL2 shader");
  gl.shaderSource(shader, src);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? "unknown";
    gl.deleteShader(shader);
    throw new Error(`Shader compile error: ${log}`);
  }
  return shader;
}

export class WebGl2PreviewView {
  private readonly canvas: HTMLCanvasElement;
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;
  private readonly texture: WebGLTexture;
  private readonly uPan: WebGLUniformLocation | null;
  private readonly uZoom: WebGLUniformLocation | null;

  private texW = 0;
  private texH = 0;
  private panX = 0;
  private panY = 0;
  private zoom = 1;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const gl = canvas.getContext("webgl2", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: true,
      powerPreference: "high-performance",
    });
    if (!gl) {
      throw new Error("WebGL2 context unavailable");
    }
    this.gl = gl;

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    const prog = gl.createProgram();
    if (!prog) throw new Error("Failed to create WebGL2 program");
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(prog) ?? "unknown";
      gl.deleteProgram(prog);
      throw new Error(`Program link error: ${log}`);
    }
    this.program = prog;
    this.uPan = gl.getUniformLocation(prog, "u_pan");
    this.uZoom = gl.getUniformLocation(prog, "u_zoom");

    const vao = gl.createVertexArray();
    if (!vao) throw new Error("Failed to create WebGL2 VAO");
    this.vao = vao;

    const tex = gl.createTexture();
    if (!tex) throw new Error("Failed to create WebGL2 texture");
    this.texture = tex;

    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  }

  /**
   * Sizes the canvas backing store to exact device pixels (1:1 mapping for barcode validation).
   */
  resize(width: number, height: number): void {
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    this.gl.viewport(0, 0, width, height);
  }

  setTransform(panX: number, panY: number, zoom: number): void {
    this.panX = panX;
    this.panY = panY;
    this.zoom = zoom;
  }

  uploadAndDraw(
    px: Uint8Array | ImageBitmap,
    width: number,
    height: number,
    stride: number,
    dirty?: DirtyRect,
  ): UploadTimings {
    const gl = this.gl;
    const tUpload0 = performance.now();

    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    if (px instanceof Uint8Array) {
      const rowPixels = stride > width * 4 ? Math.floor(stride / 4) : 0;
      gl.pixelStorei(gl.UNPACK_ROW_LENGTH, rowPixels);

      if (this.texW !== width || this.texH !== height) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
        this.texW = width;
        this.texH = height;
      } else if (dirty) {
        gl.texSubImage2D(
          gl.TEXTURE_2D,
          0,
          dirty.x,
          dirty.y,
          dirty.w,
          dirty.h,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          px,
        );
      } else {
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, px);
      }
      gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
    } else {
      if (this.texW !== width || this.texH !== height) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
        this.texW = width;
        this.texH = height;
      } else {
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
      }
    }

    const tDraw0 = performance.now();
    this.drawCurrent();
    const tEnd = performance.now();

    return {
      uploadMs: tDraw0 - tUpload0,
      drawMs: tEnd - tDraw0,
    };
  }

  drawCurrent(): void {
    const gl = this.gl;
    gl.useProgram(this.program);
    gl.bindVertexArray(this.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.uniform2f(this.uPan, this.panX, this.panY);
    gl.uniform1f(this.uZoom, this.zoom);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /**
   * Reads back the current canvas framebuffer in top-down row order (y=0 at top),
   * matching `barcode.rs` and `renderReferencePatternCpu`.
   */
  readPixelsTopDown(): Uint8Array {
    const gl = this.gl;
    const w = this.canvas.width;
    const h = this.canvas.height;
    const raw = new Uint8Array(w * h * 4);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, raw);

    // Flip vertically from WebGL bottom-up to top-down.
    const rowBytes = w * 4;
    const out = new Uint8Array(w * h * 4);
    for (let y = 0; y < h; y++) {
      const srcRow = (h - 1 - y) * rowBytes;
      const dstRow = y * rowBytes;
      out.set(raw.subarray(srcRow, srcRow + rowBytes), dstRow);
    }
    return out;
  }

  destroy(): void {
    const gl = this.gl;
    gl.deleteTexture(this.texture);
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.program);
  }
}
