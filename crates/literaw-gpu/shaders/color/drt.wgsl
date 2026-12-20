// SPEC-P05 T-P05-04 — DRT v1 trên GPU (N18, REQ-P05-18). Ghép sau color/common.wgsl
// (DrtParams, drt_forward, drt_inverse). Tham chiếu CPU: literaw-color/src/drt.rs.

@group(0) @binding(0) var<uniform> drt: DrtParams;
@group(0) @binding(1) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst: array<vec4<f32>>;

@compute @workgroup_size(64)
fn forward_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&src) {
        return;
    }
    dst[i] = vec4<f32>(drt_forward(src[i].xyz, drt), src[i].w);
}

@compute @workgroup_size(64)
fn inverse_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&src) {
        return;
    }
    dst[i] = vec4<f32>(drt_inverse(src[i].xyz, drt), src[i].w);
}
