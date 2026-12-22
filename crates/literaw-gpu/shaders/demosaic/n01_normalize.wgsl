// SPEC-P03 T-P03-05 — N01 normalize (REQ-P03-01/-10, plan §3.1). Ghép sau `demosaic/common.wgsl`.
// Tham chiếu CPU: `literaw_core::nodes::demosaic::normalize::normalize_tile_cpu`.

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(2) var mosaic : texture_2d<u32>;
@group(0) @binding(3) var m_out : texture_storage_2d<r32float, write>;

fn div_floor(a: i32, b: i32) -> i32 {
  let q = a / b;
  return select(q, q - 1, a % b < 0);
}

fn mod_floor(a: i32, b: i32) -> i32 {
  return a - div_floor(a, b) * b;
}

// Phản xạ giữ pha CFA — bản WGSL của `pad::reflect_cfa`.
fn reflect_cfa(coord: i32, len: i32, per: i32) -> i32 {
  if len <= 1 { return 0; }
  if coord >= 0 && coord < len { return coord; }
  if len < per {
    let rem = mod_floor(coord, 2 * len);
    return select(2 * len - 1 - rem, rem, rem < len);
  }
  let phase = mod_floor(coord, per);
  let count = (len - 1 - phase) / per + 1;
  let rem = mod_floor(div_floor(coord, per), 2 * count);
  return select(2 * count - 1 - rem, rem, rem < count) * per + phase;
}

// XOR với 0 chỉ biết lúc chạy: chặn driver gộp a·b + a·c thành a·(b+c), thứ phá phần dư.
fn keep(x: f32) -> f32 {
  return bitcast<f32>(bitcast<u32>(x) ^ (U.cfa_period >> 31u));
}

// Nửa cao 12 bit của x.
fn hi(x: f32) -> f32 {
  return bitcast<f32>(bitcast<u32>(x) & 0xfffff000u);
}

// d − q·b gần như chính xác (tích Dekker), không cần fma hợp nhất.
fn residual(d: f32, q: f32, b: f32) -> f32 {
  let qh = hi(q);
  let ql = q - qh;
  let bh = hi(b);
  let bl = b - bh;
  let r0 = keep(d - keep(qh * bh));
  let r1 = keep(r0 - keep(qh * bl));
  let r2 = keep(r1 - keep(ql * bh));
  return r2 - keep(ql * bl);
}

@compute @workgroup_size(16, 16, 1)
fn normalize(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let g = U.tile_origin + vec2<i32>(id.xy);
  let per = i32(U.cfa_period);
  let r = vec2<i32>(
    reflect_cfa(g.x, i32(U.image_size.x), per),
    reflect_cfa(g.y, i32(U.image_size.y), per),
  );
  let i = u32((r.y % per) * per + r.x % per);
  let inv = U.inv_range[i / 4u][i % 4u];
  var v = 0.0;
  if inv > 0.0 {
    // Nhân thẳng inv_range (hay chia kiểu rcp của driver) lệch tới 2 ulp so với phép chia CPU.
    // shortcut: coi white là số nguyên (mức cảm biến) để lấy lại đúng white − black; nếu white
    // có phần lẻ thì thêm trường range vào uniform (CHG contract).
    let black = U.black[i / 4u][i % 4u];
    let d = f32(textureLoad(mosaic, r, 0).x) - black;
    let range = round(black + 1.0 / inv) - black;
    let q = keep(d * inv);
    v = max(q + residual(d, q, range) * inv, 0.0);
  }
  textureStore(m_out, vec2<i32>(id.xy), vec4<f32>(v * U.wb_ref[U.cfa[i / 4u][i % 4u]], 0.0, 0.0, 0.0));
}
