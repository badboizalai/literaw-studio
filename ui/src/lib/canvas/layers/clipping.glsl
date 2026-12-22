// Clipping warning layer (canvas-layers.md, section 2). ASCII only, like image.glsl.
// Thresholds on the displayed 8-bit frame: highlight = any channel 255, shadow = all channels 0 (DEC-099).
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
uniform vec3 u_hi; // --clip-highlight
uniform vec3 u_shadow; // --clip-shadow
in vec2 v_uv;
out vec4 color;
void main() {
  vec3 c = texture(u_tex, v_uv).rgb;
  color = vec4(0.0);
  if (any(greaterThanEqual(c, vec3(1.0)))) {
    // diagonal stripes in the highlight colour; the rest of the clipped area is darkened by 30 %
    color = mod(gl_FragCoord.x + gl_FragCoord.y, 8.0) < 3.0 ? vec4(u_hi, 0.85) : vec4(0.0, 0.0, 0.0, 0.3);
  } else if (all(lessThanEqual(c, vec3(0.0)))) {
    // dots on a 4 px grid in the shadow colour
    vec2 cell = mod(gl_FragCoord.xy, 4.0) - 2.0;
    if (length(cell) < 1.0) color = vec4(u_shadow, 0.85);
  }
}
#endif
