// SPEC-P04 — Layout uniform/binding cho N05+N06 (color_base) và N18 (output). Status: Draft.
// Đích: crates/literaw-gpu/shaders/color/common.wgsl. Rust: #[repr(C)] + bytemuck (color_types.rs); test offset bằng naga reflect.
// mat3x3<f32> trong uniform: 3 cột × vec3 đệm 16 B → size 48, align 16.

struct ColorBaseParams {                 // offset size
  wb_mul           : vec4<f32>,          //   0    16  N05 (SPEC-P05): multipliers người dùng, [R,G,B,_], G = 1
  cam_to_work      : mat3x3<f32>,        //  16    48  plan §3.3 (dữ liệu đã cân bằng → Rec.2020)
  work_to_prophoto : mat3x3<f32>,        //  64    48  DCP HSM (plan §3.5)
  prophoto_to_work : mat3x3<f32>,        // 112    48
  hsm_dims         : vec4<u32>,          // 160    16  hue, sat, val, encoding(0 lin | 1 sRGB-γ)
  look_dims        : vec4<u32>,          // 176    16
  hsm_blend        : f32,                // 192     4  g(T) — trộn HSM1/HSM2
  intensity        : f32,                // 196     4  profile.intensity / 100 ∈ [0, 2]
  gc_t             : f32,                // 200     4  0.80
  gc_l             : f32,                // 204     4  1.20
  gc_p             : f32,                // 208     4  1.2
  gc_s             : f32,                // 212     4  dẫn xuất (plan §3.4)
  flags            : u32,                // 216     4  bit0 HSM, bit1 HSM dual, bit2 Look, bit3 gamut_compress(luôn 1), bit4 fuse_exposure(P05 N07)
  exposure_gain    : f32,                // 220     4  2^(ev + base_ev) khi fuse N07 (SPEC-P05), else 1.0
}                                        // size 224

// Bindings color_base:
// @group(0) @binding(0) var<uniform> CB : ColorBaseParams;
// @group(0) @binding(1) var src : texture_2d<f32>;                                  // N04 rgba16float (camera-native)
// @group(0) @binding(2) var dst : texture_storage_2d<rgba16float, write>;           // working
// @group(0) @binding(3) var<storage, read> hsm : array<vec4<f32>>;                  // [HSM1 | HSM2 | Look] nối tiếp, (ΔH°, S, V, 0)
// override HAS_DCP : bool = false;

struct OutputParams {                    // offset size
  work_to_target   : mat3x3<f32>,        //   0    48  Rec.2020 display-linear → target linear
  work_to_lms      : mat3x3<f32>,        //  48    48  Oklab M1' (plan §3.7)
  lms_to_work      : mat3x3<f32>,        //  96    48
  oklab_m2         : mat3x3<f32>,        // 144    48
  oklab_m2_inv     : mat3x3<f32>,        // 192    48
  transfer         : u32,                // 240     4  0 linear | 1 sRGB | 2 gamma | 3 BT.1886 γ2.4 | 4 ICC LUT
  gamma            : f32,                // 244     4  563/256 cho AdobeRGB-compatible
  knee             : f32,                // 248     4  0.9
  search_iters     : u32,                // 252     4  8
  out_bits         : u32,                // 256     4  8 | 16 | 32
  dither           : u32,                // 260     4  0 | 1
  lut_size         : u32,                // 264     4  33 | 65 (transfer = 4)
  roi_origin_x     : u32,                // 268     4  toạ độ toàn ảnh cho blue-noise (tile export xác định)
  roi_origin_y     : u32,                // 272     4
  _pad0            : u32,                // 276
  _pad1            : u32,                // 280
  _pad2            : u32,                // 284
}                                        // size 288

// Bindings output_transform:
// @group(0) @binding(0) var<uniform> DRT : DrtParams;                // SPEC-P05 contracts/tone_uniforms.wgsl
// @group(0) @binding(1) var<uniform> OP  : OutputParams;
// @group(0) @binding(2) var src  : texture_2d<f32>;                   // working (sau N17)
// @group(0) @binding(3) var bn   : texture_2d<f32>;                   // blue-noise 64×64 r16float tĩnh
// @group(0) @binding(4) var lut  : texture_3d<f32>;                   // ICC LUT rgba16float (dummy 1³ nếu không dùng)
// @group(0) @binding(5) var dst8 : texture_storage_2d<rgba8unorm, write>;    // preview / export 8-bit
// (biến thể) dst16: texture_storage_2d<rgba16uint, write> | dst32: rgba32float
// override TARGET_KIND : u32 = 1u;  override USE_LUT : bool = false;

// Hàm bắt buộc (cùng công thức với literaw-color CPU):
// fn gamut_compress(c: vec3<f32>) -> vec3<f32>      // plan §3.4
// fn oklab_from_work(c: vec3<f32>) -> vec3<f32>     // cbrt = sign·pow(|x|,1/3) + 1 bước Newton
// fn gamut_map(y: vec3<f32>) -> vec3<f32>           // plan §3.8 bước 3
// fn oetf(v: vec3<f32>) -> vec3<f32>                // theo OP.transfer
// fn hsm_lookup(h: f32, s: f32, v: f32, base: u32, dims: vec4<u32>) -> vec3<f32>   // trilinear, quấn hue
