//! T-P03-19. Synthetic N04 regression and parity while the licensed G2 set is pending.

#![allow(clippy::expect_used)]

use literaw_color::measure::image_stats;
use literaw_core::nodes::demosaic::Quality;

#[test]
fn demosaic_nightly() {
    let Some(adapters) = nightly_adapters() else {
        eprintln!("SKIP demosaic_nightly: no wgpu adapter");
        return;
    };
    let primary = open_gpu(&adapters[0]);

    for fixture in fixtures() {
        let xtrans = fixture.xtrans();
        for quality in [Quality::Interactive, Quality::Settled] {
            let cpu = fixture.render_lab(quality, None);
            let gpu = fixture.render_lab(quality, Some(&primary));

            // TC-INT-PIPE-017 — all four full-resolution kernels must produce finite pixels on
            // the selected GPU, and the production GPU entry point must never fall back to CPU.
            let stats = image_stats(&gpu, &cpu, None);
            let (mean, p99) = if xtrans { (0.5, 1.5) } else { (0.3, 1.0) };
            let p95 = if xtrans {
                image_stats(&gpu, &cpu, Some(&non_edge_mask(&cpu))).p95
            } else {
                stats.p95
            };
            let factor = parity_factor(&adapters[0].get_info());
            eprintln!(
                "CPU/GPU {}/{quality:?}: {stats:?}, gated p95={p95:.6}",
                fixture.name
            );
            assert!(
                stats.count > 0
                    && stats.mean <= mean * factor
                    && p95 <= 0.5 * factor
                    && stats.p99 <= p99 * factor,
                "CPU/GPU {}/{quality:?}: {stats:?}, p95={p95:.6}, factor={factor}",
                fixture.name,
            );

            // TC-GOLD-DEMOS-004 — settled L0 regression proxy against an independent analytic
            // reference. Approved same-adapter-class G2 goldens are still required.
            if quality == Quality::Settled {
                let measured = interior(&gpu);
                let expected = interior(&fixture.reference);
                let stats = image_stats(&measured, &expected, None);
                let ssim = ssim_lstar(&measured, &expected);
                let (mean, p95, ssim_min) = if xtrans {
                    (0.10, 0.4, 0.998)
                } else {
                    (0.05, 0.2, 0.999)
                };
                eprintln!(
                    "TC-GOLD-DEMOS-004 synthetic {}: {stats:?}, SSIM={ssim:.6}",
                    fixture.name
                );
                assert!(stats.mean <= mean && stats.p95 <= p95 && ssim >= ssim_min);
            }
        }
    }

    // TC-INT-PIPE-016 — compare both backends on the same physical adapter with the fixed mean gate.
    if let Some(secondary) = adapters.get(1) {
        let vulkan = open_gpu(secondary);
        for fixture in fixtures() {
            for quality in [Quality::Interactive, Quality::Settled] {
                let dx = fixture.render_lab(quality, Some(&primary));
                let vk = fixture.render_lab(quality, Some(&vulkan));
                let stats = image_stats(&dx, &vk, None);
                eprintln!("TC-INT-PIPE-016 {}/{quality:?}: {stats:?}", fixture.name);
                assert!(stats.count > 0 && stats.mean <= 0.3);
            }
        }
    }
}
