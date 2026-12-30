//! Run with cargo test --release -p literaw-retouch --bench poisson -- --ignored --nocapture.

use std::{hint::black_box, time::Instant};

use literaw_retouch::heal::{CancelToken, PoissonParams, RoiAlpha, RoiImage, poisson};

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

#[test]
#[ignore = "measure CPU ROI latency in a release build"]
fn poisson_roi_latency() {
    for radius in [50u16, 500u16] {
        let side = 2 * radius + 3;
        let w = 2 * side;
        let pixels = usize::from(w) * usize::from(side);
        let mut input = RoiImage {
            w: u32::from(w),
            h: u32::from(side),
            px: Vec::with_capacity(3 * pixels),
        };
        let mut alpha = RoiAlpha {
            w: u32::from(w),
            h: u32::from(side),
            a: Vec::with_capacity(pixels),
        };
        let center = f32::from(radius + 1);
        let radius_f = f32::from(radius);
        for y in 0..side {
            for x in 0..w {
                let dx = f32::from(x % side) - center;
                let dy = f32::from(y) - center;
                let r = dx.hypot(dy) / radius_f;
                let a = if x < side {
                    ((1.0 - r) * 5.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                alpha.a.push(a);
                let value = 0.42 + 0.1 * (dx * 0.27).sin() * (dy * 0.31).cos();
                let value = if x < side {
                    value + a * 0.2
                } else {
                    value - 0.13
                };
                input.px.extend([value, value * 0.8, value * 1.2]);
            }
        }

        let run = || {
            let result = poisson::heal(
                black_box(&input),
                black_box(&alpha),
                [f32::from(side), 0.0],
                &PoissonParams::default(),
                &Running,
            )
            .unwrap();
            black_box(result);
        };

        run();
        let mut ms: Vec<_> = (0..20)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!(
            "Poisson CPU ROI, radius {radius}px: median {:.2} ms, p95 {:.2} ms (20 samples)",
            f64::midpoint(ms[9], ms[10]),
            ms[18]
        );
    }
}
