// Spike T-U04-01: frame received -> presented, 2560x1440 RGBA8 synthetic frames.
// Sources: B = zero-copy view over a reused ArrayBuffer (SharedBuffer ring),
//          C3 = fresh ArrayBuffer per frame (raw Channel payload, one copy).
// Uploads: texSubImage2D(Uint8Array) vs createImageBitmap(ImageData) -> texSubImage2D(bitmap).
const W = 2560, H = 1440, N = 300, WARMUP = 30;

export function pct(xs, p) {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? s[Math.min(s.length - 1, Math.ceil((s.length - 1) * p))] : 0;
}
export const dist = (xs) => ({ n: xs.length, p50: pct(xs, 0.5), p95: pct(xs, 0.95), p99: pct(xs, 0.99), max: Math.max(...xs) });

function setup(canvas) {
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, powerPreference: 'high-performance' });
  if (!gl) throw new Error('WebGL2 unavailable');
  const sh = (t, s) => {
    const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o);
    if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o));
    return o;
  };
  const p = gl.createProgram();
  gl.attachShader(p, sh(gl.VERTEX_SHADER, `#version 300 es
out vec2 v; void main(){ vec2 q=vec2(float(gl_VertexID&1),float(gl_VertexID>>1)); v=vec2(q.x,1.0-q.y); gl_Position=vec4(q*2.0-1.0,0,1); }`));
  gl.attachShader(p, sh(gl.FRAGMENT_SHADER, `#version 300 es
precision mediump float; uniform sampler2D t; in vec2 v; out vec4 o; void main(){ o=texture(t,v); }`));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  gl.useProgram(p);
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  canvas.width = W; canvas.height = H; gl.viewport(0, 0, W, H);
  return gl;
}

async function run(gl, source, upload) {
  const ring = new ArrayBuffer(W * H * 4);
  const view = new Uint8Array(ring);
  const recv = [], up = [], total = [];
  for (let i = 0; i < N + WARMUP; i++) {
    view.fill(i & 255); // synthetic frame, changes each iteration
    const t0 = performance.now();
    // "receive": B reuses the ring view, C3 materialises a new buffer.
    const px = source === 'B' ? view : new Uint8Array(ring.slice(0));
    const t1 = performance.now();
    if (upload === 'texSubImage2D') {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, px);
    } else {
      const bmp = await createImageBitmap(new ImageData(new Uint8ClampedArray(px.buffer, px.byteOffset, px.length), W, H));
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
      bmp.close();
    }
    const t2 = performance.now();
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.finish(); // wait for GPU so the number includes present work
    const t3 = performance.now();
    if (i >= WARMUP) { recv.push(t1 - t0); up.push(t2 - t1); total.push(t3 - t0); }
  }
  return { source, upload, recv_ms: dist(recv), upload_ms: dist(up), recv_to_present_ms: dist(total) };
}

export async function main(canvas) {
  const gl = setup(canvas);
  const dbg = gl.getExtension('WEBGL_debug_renderer_info');
  const results = [];
  for (const source of ['B', 'C3']) for (const upload of ['texSubImage2D', 'createImageBitmap']) results.push(await run(gl, source, upload));
  return {
    task: 'T-U04-01', frame: `${W}x${H} RGBA8`, frames: N, warmup: WARMUP,
    ua: navigator.userAgent, dpr: devicePixelRatio,
    gpu: dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : 'unknown', results,
  };
}
