use literaw_retouch::heal::{
    CancelToken, HealError, PoissonParams, RoiAlpha, RoiImage, clone, poisson,
};

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

// TC-UNIT-HEAL-004
#[test]
fn clone_blends_linear_rgb_with_the_supplied_alpha() {
    let image = RoiImage {
        w: 5,
        h: 2,
        px: vec![
            0.1, 0.2, 0.3, 0.5, 0.25, -0.125, 0.25, 0.5, 0.25, 1.5, 0.75, -0.25, 1.25, 0.5, 0.375,
            0.5, 0.25, 0.75, 0.75, 0.25, 0.5, 1.0, 0.0, 0.25, 2.0, 0.25, -0.5, 1.0, 0.25, 0.5,
        ],
    };
    let alpha = RoiAlpha {
        w: 5,
        h: 2,
        a: vec![0.0, 0.25, 0.005, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
    };
    let out = clone::clone(&image, &alpha, [1.5, 0.0]).unwrap();
    let mut max_error: f32 = 0.0;
    for (i, &a) in alpha.a.iter().enumerate() {
        for c in 0..3 {
            let target = image.px[3 * i + c];
            let actual = out.px[3 * i + c];
            if a == 0.0 {
                assert_eq!(actual.to_bits(), target.to_bits());
            } else {
                let source = 0.5 * (image.px[3 * (i + 1) + c] + image.px[3 * (i + 2) + c]);
                max_error = max_error.max((actual - (target + a * (source - target))).abs());
            }
        }
    }
    println!("Clone max absolute error: {max_error:.3e}");
    assert!(max_error <= 1e-6);
    assert_eq!(out, clone::clone(&image, &alpha, [1.5, 0.0]).unwrap());
}

fn heal_scene(side: u16, exposure: f32) -> (RoiImage, RoiAlpha, RoiImage, [f32; 2]) {
    let w = 2 * side;
    let w_u32 = u32::from(w);
    let h_u32 = u32::from(side);
    let mut alpha = RoiAlpha {
        w: w_u32,
        h: h_u32,
        a: vec![0.0; usize::from(w) * usize::from(side)],
    };
    let mut input = RoiImage {
        w: w_u32,
        h: h_u32,
        px: Vec::new(),
    };
    let mut clean = input.clone();
    let side_f = f32::from(side);
    let last_f = f32::from(side - 1);
    for y in 0..side {
        for x in 0..w {
            let i = usize::from(y) * usize::from(w) + usize::from(x);
            let local_x = x % side;
            let dx = f32::from(local_x) - last_f * 0.49;
            let dy = f32::from(y) - last_f * 0.50;
            let r = dx.hypot(dy);
            if x < side && r < side_f * 0.41 && r > side_f * 0.1 {
                alpha.a[i] = if dy > 0.0 { 1.0 } else { 0.4 };
            } else if x < side && r <= side_f * 0.1 {
                alpha.a[i] = 0.01;
            }
            for c in [1.0, 1.4, 2.1] {
                let v = exposure
                    * c
                    * (0.58 + 0.07 * (dx * 0.33).sin() * (dy * 0.41).cos() + 0.003 * dx);
                clean.px.push(v);
                let input_value = if x >= side {
                    v - 0.15 * exposure
                } else if alpha.a[i] > 0.01 {
                    v + exposure * c * (0.19 + 0.06 * (dy * 0.3).cos())
                } else {
                    v
                };
                input.px.push(input_value);
            }
        }
    }
    (input, alpha, clean, [side_f, 0.0])
}

// TC-UNIT-HEAL-005
#[test]
fn poisson_recovers_clean_target_in_linear_rgb_at_normal_and_dark_exposures() {
    for (side, exposure) in [(7, 0.5), (130, 0.5), (137, 1e-5)] {
        let (input, alpha, clean, offset) = heal_scene(side, exposure);
        let params = PoissonParams::default();
        let (out, stats) = poisson::heal(&input, &alpha, offset, &params, &Running).unwrap();
        let mut max_error: f64 = 0.0;
        for (i, &a) in alpha.a.iter().enumerate() {
            for c in 0..3 {
                let ch = 3 * i + c;
                if a <= 0.01 {
                    assert_eq!(out.px[ch].to_bits(), input.px[ch].to_bits());
                    continue;
                }
                let expected = f64::from(clean.px[ch]);
                let target = f64::from(input.px[ch]);
                let solved = target + (f64::from(out.px[ch]) - target) / f64::from(a);
                max_error = max_error.max(((solved - expected) / expected).abs());
            }
        }
        println!(
            "Poisson {side}px, exposure {exposure:.0e}: relative error {max_error:.3e}, residual {:.3e}, {} V-cycles",
            stats.relative_residual, stats.vcycles
        );
        assert!(max_error <= 1e-3);
        assert!(stats.relative_residual <= 1e-4);
        assert!((1..=20).contains(&stats.vcycles));
        assert_eq!(
            (out, stats),
            poisson::heal(&input, &alpha, offset, &params, &Running).unwrap()
        );
    }
}

// TC-UNIT-HEAL-005
#[test]
fn poisson_obeys_the_cycle_limit_and_cancellation() {
    struct Cancelled;

    impl CancelToken for Cancelled {
        fn is_cancelled(&self) -> bool {
            true
        }
    }

    let (input, alpha, _, offset) = heal_scene(137, 0.5);
    let params = PoissonParams::default();
    assert_eq!(
        poisson::heal(&input, &alpha, offset, &params, &Cancelled),
        Err(HealError::Cancelled)
    );

    let single_cycle = PoissonParams {
        max_vcycles: 1,
        ..params
    };
    assert!(matches!(
        poisson::heal(&input, &alpha, offset, &single_cycle, &Running),
        Err(HealError::InvalidArg { reason, .. }) if reason == "did_not_converge"
    ));
}

// TC-UNIT-HEAL-005
#[test]
fn poisson_fixes_the_dirichlet_halo_at_the_image_edge() {
    let image = RoiImage {
        w: 5,
        h: 1,
        px: [4.0, 2.0, 1.0, 1.0, 1.0]
            .into_iter()
            .flat_map(|v| [v; 3])
            .collect(),
    };
    let alpha = RoiAlpha {
        w: 5,
        h: 1,
        a: vec![0.5, 0.0, 0.0, 0.0, 0.0],
    };
    let (out, _) = poisson::heal(
        &image,
        &alpha,
        [3.0, 0.0],
        &PoissonParams::default(),
        &Running,
    )
    .unwrap();
    // The source Laplacian is zero. The edge ghost samples fix three
    // neighbors at 4, and the fourth at 2, so f = 3.5 before blending.
    assert_eq!(&out.px[..3], &[3.75; 3]);
    assert_eq!(&out.px[3..], &image.px[3..]);
}

// TC-UNIT-HEAL-004
#[test]
fn clone_rejects_invalid_buffers_and_out_of_bounds_source() {
    let image = RoiImage {
        w: 1,
        h: 1,
        px: vec![0.0; 3],
    };
    let alpha = RoiAlpha {
        w: 1,
        h: 1,
        a: vec![1.0],
    };
    assert!(matches!(
        clone::clone(&image, &alpha, [0.5, 0.0]),
        Err(HealError::InvalidArg { reason, .. }) if reason == "source_outside_image"
    ));
    assert!(matches!(
        clone::clone(
            &image,
            &RoiAlpha {
                a: Vec::new(),
                ..alpha
            },
            [0.0, 0.0]
        ),
        Err(HealError::InvalidArg { .. })
    ));
}

// TC-UNIT-HEAL-005
#[test]
fn poisson_converges_on_even_rectangles_and_thin_strips() {
    // Even-width rectangle (128x128 active) and thin vertical strip (1x16 active).
    for (aw, ah) in [(128u16, 128u16), (1u16, 16u16)] {
        let side_w = aw + 2;
        let side_h = ah + 2;
        let w = 2 * side_w;
        let mut input = RoiImage {
            w: u32::from(w),
            h: u32::from(side_h),
            px: Vec::with_capacity(3 * usize::from(w) * usize::from(side_h)),
        };
        let mut clean = input.clone();
        let mut alpha = RoiAlpha {
            w: u32::from(w),
            h: u32::from(side_h),
            a: vec![0.0; usize::from(w) * usize::from(side_h)],
        };
        for y in 0..side_h {
            for x in 0..w {
                let lx = x % side_w;
                let active = x < side_w && lx >= 1 && lx <= aw && y >= 1 && y <= ah;
                if active {
                    alpha.a[usize::from(y) * usize::from(w) + usize::from(x)] = 1.0;
                }
                let base = 0.5 + 0.08 * (f32::from(lx) * 0.11).sin() * (f32::from(y) * 0.13).cos();
                for c in [0.9, 1.0, 1.1] {
                    let v = base * c;
                    clean.px.push(v);
                    let px = if x >= side_w {
                        v - 0.12
                    } else if active {
                        v + 0.25
                    } else {
                        v
                    };
                    input.px.push(px);
                }
            }
        }
        let (out, stats) = poisson::heal(
            &input,
            &alpha,
            [f32::from(side_w), 0.0],
            &PoissonParams::default(),
            &Running,
        )
        .unwrap();
        assert!(stats.relative_residual <= 1e-4);
        assert!((1..=20).contains(&stats.vcycles));
        let mut max_err: f64 = 0.0;
        for (i, _) in alpha.a.iter().enumerate().filter(|&(_, &a)| a > 0.01) {
            for c in 0..3 {
                let ch = 3 * i + c;
                let expected = f64::from(clean.px[ch]);
                let actual = f64::from(out.px[ch]);
                max_err = max_err.max(((actual - expected) / expected).abs());
            }
        }
        println!(
            "Poisson rect {aw}x{ah}: rel err {max_err:.3e}, residual {:.3e}, {} V-cycles",
            stats.relative_residual, stats.vcycles
        );
        assert!(max_err <= 1e-3);
    }
}

// TC-UNIT-HEAL-005
#[test]
fn poisson_converges_on_a_feathered_disk() {
    // Same smooth feather profile as benches/poisson.rs.
    let radius = 100u16;
    let side = 2 * radius + 3;
    let w = 2 * side;
    let center = f32::from(radius + 1);
    let radius_f = f32::from(radius);
    let mut input = RoiImage {
        w: u32::from(w),
        h: u32::from(side),
        px: Vec::with_capacity(3 * usize::from(w) * usize::from(side)),
    };
    let mut alpha = RoiAlpha {
        w: u32::from(w),
        h: u32::from(side),
        a: Vec::with_capacity(usize::from(w) * usize::from(side)),
    };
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
    let (_, stats) = poisson::heal(
        &input,
        &alpha,
        [f32::from(side), 0.0],
        &PoissonParams::default(),
        &Running,
    )
    .unwrap();
    println!(
        "Poisson feathered disk r={radius}: residual {:.3e}, {} V-cycles",
        stats.relative_residual, stats.vcycles
    );
    assert!(stats.relative_residual <= 1e-4);
    assert!((1..=20).contains(&stats.vcycles));
}
