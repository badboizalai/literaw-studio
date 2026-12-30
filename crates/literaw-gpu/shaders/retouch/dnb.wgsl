// SPEC-R01 mode C preparation. The canonical ROI's deterministic MAD and
// alpha-weighted mean come from the same CPU statistics path as the bands.
struct Dnb {
    size: vec2<u32>,
    factor: f32,
    sigma: f32,
}

@group(0) @binding(0) var<uniform> dnb: Dnb;
@group(0) @binding(1) var<storage, read> fine: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> blurred: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read> residual: array<f32>;
@group(0) @binding(4) var<storage, read_write> result: array<f32>;

fn normalized(pair: vec2<f32>) -> f32 {
    return pair.x / max(pair.y, 1e-4);
}

@compute @workgroup_size(8, 8)
fn dnb_residual(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= dnb.size) { return; }
    let i = id.y * dnb.size.x + id.x;
    result[i] = normalized(fine[i]) - normalized(blurred[i]);
}

@compute @workgroup_size(8, 8)
fn dnb_effective(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= dnb.size) { return; }
    let i = id.y * dnb.size.x + id.x;
    result[i] = residual[i] - dnb.factor * normalized(blurred[i]);
}

@compute @workgroup_size(8, 8)
fn dnb_correction(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= dnb.size) { return; }
    let i = id.y * dnb.size.x + id.x;
    let d = residual[i];
    let gate = smoothstep(0.4, 1.2, abs(d) / max(dnb.sigma, 1e-6));
    result[i] = -d * gate * select(1.0, dnb.factor, d > 0.0);
}
