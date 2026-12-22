// Image layer (canvas-layers.md, section 1). FrameRenderer prepends #version and VERTEX/FRAGMENT.
// ASCII only: some WebGL implementations reject other characters, even in comments.
#ifdef VERTEX
uniform vec4 u_rect; // frame x0, y0, x1, y1 as fractions of the canvas, y down
out vec2 v_uv;
void main() {
  v_uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  vec2 p = mix(u_rect.xy, u_rect.zw, v_uv);
  gl_Position = vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}
#endif

#ifdef FRAGMENT
precision highp float;
uniform sampler2D u_tex;
in vec2 v_uv;
out vec4 color;
void main() {
  color = vec4(texture(u_tex, v_uv).rgb, 1.0);
}
#endif
