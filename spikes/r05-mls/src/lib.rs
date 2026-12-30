//! Spike T-R05-02. Công thức: `SPEC-R05/contracts/{warp-math,liquify-models}.md`.
//! Mọi toạ độ ở hệ mặt đẳng hướng, đơn vị W (`face_w`): `x = ξ`, `y = η·H/W`.
pub mod eval;
pub mod face;
#[allow(dead_code)]
#[path = "../../../crates/literaw-ai/src/face/regions.rs"]
pub mod regions;
pub mod warp;

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
