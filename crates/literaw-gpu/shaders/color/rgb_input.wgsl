// N06-RGB. Concatenate common.wgsl and transfer.wgsl before this module.
// Upload encoded RGB to a non-sRGB UNORM texture, or upload the CPU ICC
// result as display-linear Rec.2020 in a floating-point texture.
struct RgbInputParams {
    to_work: mat3x3<f32>,
    transfer: u32, // 0 linear, 1 sRGB/P3, 2 AdobeRGB, 3 ProPhoto
}

@group(0) @binding(0) var<uniform> drt: DrtParams;
@group(0) @binding(1) var<uniform> input_params: RgbInputParams;
@group(0) @binding(2) var src: texture_2d<f32>;
@group(0) @binding(3) var dst: texture_storage_2d<rgba16float, write>;

fn decode_input(e: vec3<f32>) -> vec3<f32> {
    switch input_params.transfer {
        case 1u: { return srgb_eotf(e); }
        case 2u: { return pow(e, vec3<f32>(563.0 / 256.0)); }
        case 3u: {
            return select(pow(e, vec3<f32>(1.8)), e / 16.0, e < vec3<f32>(16.0 / 512.0));
        }
        default: { return e; }
    }
}

@compute @workgroup_size(16, 16)
fn rgb_to_working(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= min(textureDimensions(src, 0), textureDimensions(dst))) {
        return;
    }
    let pos = vec2<i32>(id.xy);
    let pixel = textureLoad(src, pos, 0);
    let y = input_params.to_work * decode_input(pixel.rgb);
    let work = drt_inverse(min(y, vec3<f32>(drt.misc.y)), drt);
    textureStore(dst, pos, vec4<f32>(work, pixel.a));
}
