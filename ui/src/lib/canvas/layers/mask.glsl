// Mask overlay layer (canvas-layers.md, section 3). ASCII only, like image.glsl.
// Maps frame V normalized coords -> frame O via inverse(o_to_v) from geom_view_map;
// samples R8 alpha texture (LINEAR, outside [0,1] -> alpha = 0) and composites red/bw/color_on_bw.
#ifdef VERTEX
uniform vec4 u_rect;      // frame x0, y0, x1, y1 as fractions of the canvas, y down
uniform vec4 u_view_rect; // frame roi in normalized frame V: x, y, w, h
out vec2 v_img_uv;
out vec2 v_view_uv;
void main() {
  v_img_uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  v_view_uv = u_view_rect.xy + v_img_uv * u_view_rect.zw;
  vec2 p = mix(u_rect.xy, u_rect.zw, v_img_uv);
  gl_Position = vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}
#endif

#ifdef FRAGMENT
precision highp float;
uniform sampler2D u_img;
uniform sampler2D u_mask;
uniform mat3 u_v_to_o;
uniform int u_mode; // 1 = red, 2 = bw, 3 = color_on_bw
uniform vec3 u_mask_color;
in vec2 v_img_uv;
in vec2 v_view_uv;
out vec4 color;
void main() {
  vec3 p = u_v_to_o * vec3(v_view_uv, 1.0);
  float alpha = 0.0;
  if (abs(p.z) > 1e-6) {
    vec2 uv_mask = p.xy / p.z;
    if (uv_mask.x >= 0.0 && uv_mask.x <= 1.0 && uv_mask.y >= 0.0 && uv_mask.y <= 1.0) {
      alpha = texture(u_mask, uv_mask).r;
    }
  }
  if (u_mode == 1) {
    // red: out = mix(img, maskColor, 0.5 * alpha) via SRC_ALPHA, ONE_MINUS_SRC_ALPHA
    color = vec4(u_mask_color, 0.5 * alpha);
  } else if (u_mode == 2) {
    // bw: out = vec3(alpha)
    color = vec4(vec3(alpha), 1.0);
  } else if (u_mode == 3) {
    // color_on_bw: out = mix(vec3(luma(img)), img, alpha)
    vec3 img = texture(u_img, v_img_uv).rgb;
    float luma = dot(img, vec3(0.2126, 0.7152, 0.0722));
    color = vec4(mix(vec3(luma), img, alpha), 1.0);
  } else {
    color = vec4(0.0);
  }
}
#endif
