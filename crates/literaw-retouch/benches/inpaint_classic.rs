//! Run with cargo test --release -p literaw-retouch --bench inpaint_classic -- --ignored --nocapture.

use std::{hint::black_box, time::Instant};

use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, RoiAlpha, RoiImage, inpaint_classic::remove_classic,
};

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Square hole in the full ROI of REQ-M06-06 (margin of twice the hole on every side).
#[test]
#[ignore = "measure CPU ROI latency in a release build"]
fn classic_remove_latency() {
    for (hole, runs) in [(200u16, 20usize), (1_000, 5)] {
        let side = 5 * hole;
        let mut input = RoiImage {
            w: u32::from(side),
            h: u32::from(side),
            px: Vec::with_capacity(3 * usize::from(side) * usize::from(side)),
        };
        let mut alpha = RoiAlpha {
            w: input.w,
            h: input.h,
            a: Vec::with_capacity(usize::from(side) * usize::from(side)),
        };
        let inside = 2 * hole..3 * hole;
        let mut noise = 1u32;
        for y in 0..side {
            for x in 0..side {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let grain = f32::from((noise >> 16) as u16) / 65_536.0 - 0.5;
                let (fx, fy) = (f32::from(x), f32::from(y));
                let v = 0.4 + 0.1 * (fx * 0.27).sin() * (fy * 0.31).cos() + 0.05 * grain;
                input.px.extend([v, v * 0.8, v * 1.2]);
                let target = inside.contains(&x) && inside.contains(&y);
                alpha.a.push(f32::from(u8::from(target)));
            }
        }

        let run = || {
            let result = remove_classic(
                black_box(&input),
                black_box(&alpha),
                None,
                "01JGB2Q9Z6M8T4V7X1C3E5H9KN",
                &ClassicInpaintParams::default(),
                &Running,
            );
            black_box(result.unwrap());
        };
        run();
        let mut ms: Vec<_> = (0..runs)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!(
            "Classic Remove, hole {hole}x{hole}: median {:.1} ms, p95 {:.1} ms ({runs} runs, {} threads)",
            ms[runs / 2],
            ms[(runs * 95).div_ceil(100) - 1],
            rayon::current_num_threads()
        );
    }
}
