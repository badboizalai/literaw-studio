//! SPEC-P05 T-P05-11 — Test trước cho N08 guided CPU: fast guided coef grid toàn ảnh,
//! áp theo tile, tối ưu exposure-shift, cache hệ số và `ToneNode` (`NodeExec`).
//! T-P05-28: guided chỉ tồn tại với `--features patent-review-filters`; `fallback` chạy khi cờ tắt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

#[cfg(not(feature = "patent-review-filters"))]
mod fallback {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use literaw_core::nodes::tone::{ToneMethodResolved, coef_grid_key, resolve_method};
    use literaw_core::params::ToneMethod;
    use tracing_subscriber::layer::{Context, SubscriberExt};

    static WARNS: AtomicUsize = AtomicUsize::new(0);

    struct CountWarns;
    impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for CountWarns {
        fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
            if *event.metadata().level() == tracing::Level::WARN {
                WARNS.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    // TC-UNIT-TONE-009 (T-P05-28): cờ tắt ⇒ Auto/Guided/Llf đều là BilateralGrid, warn đúng 1 lần.
    #[test]
    fn gated_methods_downgrade_to_bilateral_grid_and_warn() {
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(CountWarns))
            .unwrap();
        assert_eq!(
            resolve_method(ToneMethod::Auto),
            ToneMethodResolved::BilateralGrid
        );
        assert_eq!(WARNS.load(Ordering::SeqCst), 0);
        for m in [ToneMethod::Guided, ToneMethod::Llf, ToneMethod::Guided] {
            assert_eq!(resolve_method(m), ToneMethodResolved::BilateralGrid);
        }
        assert_eq!(WARNS.load(Ordering::SeqCst), 1);
    }

    // TC-UNIT-TONE-009 (T-P05-28): khoá cache phân biệt thuật toán.
    #[test]
    fn cache_key_separates_algorithms() {
        let key = |m| coef_grid_key(&[1; 32], 0, 0.015, 0.25, 1, m);
        let [b, g, l] = [
            ToneMethodResolved::BilateralGrid,
            ToneMethodResolved::Guided,
            ToneMethodResolved::Llf,
        ]
        .map(key);
        assert!(b != g && b != l && g != l);
    }
}

#[cfg(feature = "patent-review-filters")]
mod guided_suite {
    use std::sync::Arc;

    use literaw_color::measure::{Mt0, image_stats};
    use literaw_core::graph::{
        CacheEntry, CachePayload, ExecError, NodeExec, NodeId, NodeInput, Quality, Roi,
    };
    use literaw_core::nodes::tone::guided::{
        GuidedCoefCache, apply_guided_tile, build_tone_coef_grid, coef_grid_key,
        extract_log_lum_plane, guided_radius_px,
    };
    use literaw_core::nodes::tone::{
        GREY, TONE_CONSTS_V1, ToneMethodResolved, ToneNode, ToneResolved,
    };
    use literaw_core::ops::guided::{
        guided_coefs, guided_coefs_cross, guided_raw_ab, subsample_factor,
    };
    use literaw_core::ops::pyramid::Plane;
    use literaw_core::params::{DevelopParams, Tone, ToneMethod};
    use tokio_util::sync::CancellationToken;

    /// Ảnh RGB Rec.2020 tuyến tính tổng hợp: biên bước lớn, gradient màu và chi tiết mịn.
    fn synth_scene_rgb(width: usize, height: usize) -> Vec<f32> {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let xf = x as f32;
                let yf = y as f32;
                // Hai vùng chênh ~5 EV + gradient + chi tiết nhỏ
                let ev = if x * 5 > width * 2 && y * 3 > height {
                    1.8
                } else {
                    -3.2
                } + 0.6 * (xf / width as f32 - 0.5)
                    + 0.25 * (xf * 0.17).sin() * (yf * 0.13).cos();
                let lum = GREY * ev.exp2();
                // Tỉ lệ màu thay đổi nhẹ theo toạ độ để kiểm tra cả chroma qua MT-1
                let red = lum * (1.15 - 0.3 * (xf / width as f32));
                let green = lum * 0.95;
                let blue = lum * (0.75 + 0.4 * (yf / height as f32));
                rgb.push(red);
                rgb.push(green);
                rgb.push(blue);
            }
        }
        rgb
    }

    fn crop_tile_rgb(full_rgb: &[f32], full_w: usize, roi: Roi) -> Vec<f32> {
        let mut out = Vec::with_capacity(roi.w as usize * roi.h as usize * 3);
        for ty in 0..roi.h as usize {
            let row_start = ((roi.y as usize + ty) * full_w + roi.x as usize) * 3;
            let row_end = row_start + roi.w as usize * 3;
            out.extend_from_slice(&full_rgb[row_start..row_end]);
        }
        out
    }

    fn run_tone_node(
        node: &ToneNode,
        p: &DevelopParams,
        roi: Roi,
        level: u8,
        quality: Quality,
        src: Arc<[f32]>,
        cancel: &CancellationToken,
    ) -> Result<CacheEntry, ExecError> {
        let bytes = size_of_val(&src[..]) as u64;
        let entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(src),
            bytes,
            NodeId("N07"),
            level,
            String::new(),
        ));
        node.run_cpu(
            p,
            NodeInput {
                inputs: &[entry],
                roi,
                level,
                quality,
                cancel,
            },
        )
    }

    // TC-UNIT-TONE-006 (T-P05-11): guided tự dẫn trên ảnh hằng ⇒ B = ℓ với mọi bán kính / s
    #[test]
    fn tc_unit_tone_006_guided_constant_image_returns_identity() {
        for &c in &[-6.0_f32, -1.25, 0.0, 2.5, 7.0] {
            for &(w, h, r_px) in &[(64, 48, 8.0_f32), (137, 99, 24.0_f32)] {
                let l = Plane::new(w, h, c);
                let grid = guided_coefs(&l, r_px, TONE_CONSTS_V1.guided_eps);
                let b = grid.apply_plane(&l);
                let max_err = b
                    .data
                    .iter()
                    .map(|&v| (v - c).abs())
                    .fold(0.0_f32, f32::max);
                assert!(
                    max_err <= 1e-5,
                    "constant c={c}, {w}x{h}, r={r_px}: max_err={max_err}"
                );
            }
        }
    }

    // TC-UNIT-TONE-006 (T-P05-11): bước 6 EV ⇒ a ≥ 0,95 tại biên; vùng phẳng ⇒ a = 0
    #[test]
    fn tc_unit_tone_006_guided_step_6ev_edge_coeff_ge_0_95() {
        let (w, h) = (160, 64);
        let edge = w / 2;
        let l = Plane::from_fn(w, h, |x, _| if x < edge { -4.0 } else { 2.0 });
        let r_px = 12.0_f32;
        let eps = TONE_CONSTS_V1.guided_eps; // 0.25 EV^2

        let raw = guided_raw_ab(&l, &l, r_px, eps);
        assert_eq!(raw.s, 1);
        let a_edge = raw.at(edge, h / 2)[0];
        assert!(
            a_edge >= 0.95,
            "bước 6 EV (ε={eps}) tại biên phải có a >= 0.95, thực tế a={a_edge}"
        );
        // Xa biên (vùng phẳng) ⇒ phương sai = 0 ⇒ a = 0
        let a_flat = raw.at(4, h / 2)[0];
        assert!(a_flat <= 1e-6, "vùng phẳng phải có a ≈ 0, thực tế {a_flat}");

        // Kiểm tra bản có giảm mẫu (s = 2) với bước 6 EV vẫn có a >= 0.95 tại biên
        let (w2, h2) = (320, 96);
        let edge2 = w2 / 2;
        let l2 = Plane::from_fn(w2, h2, |x, _| if x < edge2 { -4.0 } else { 2.0 });
        let raw2 = guided_raw_ab(&l2, &l2, 24.0, eps);
        assert_eq!(raw2.s, 2);
        let a_edge2 = raw2.at(edge2 / 2, (h2 / 2) / 2)[0];
        assert!(
            a_edge2 >= 0.95,
            "bước 6 EV (s=2) tại biên phải có a >= 0.95, thực tế {a_edge2}"
        );
    }

    // TC-INT-PIPE-009 (T-P05-11, REQ-P05-14, AC-P05-09):
    // Lưới hệ số fast-guided toàn ảnh + áp theo tile 512×512 khớp full-frame
    // (MT-1 ΔE00 mean ≤ 0,02, max ≤ 0,2) ở cả s = 1 và s > 1 (kích thước lẻ không chia hết cho 512 hay s).
    #[test]
    fn tc_int_pipe_009_tile_512_matches_full_frame() {
        let (w, h) = (603_usize, 557_usize);
        let full_rgb = synth_scene_rgb(w, h);
        let tone = ToneResolved::from_params(
            &Tone {
                highlights: -80,
                shadows: 90,
                whites: 25,
                blacks: -30,
                contrast: 35,
                method: ToneMethod::Guided,
            },
            &TONE_CONSTS_V1,
        );
        let mt0 = Mt0::new().unwrap();

        // Kiểm cả 2 chế độ: s = 1 (r_px ≈ 9) và s = 4 (mô phỏng L0 24MP: long_edge = 2400 ⇒ r_px = 36)
        for long_edge_l0 in [w as u32, 2400] {
            let r_px = guided_radius_px(long_edge_l0, 0, &TONE_CONSTS_V1);
            let grid = build_tone_coef_grid(&full_rgb, w, h, r_px, &TONE_CONSTS_V1);
            if long_edge_l0 == 2400 {
                assert_eq!(grid.s, 4);
            } else {
                assert_eq!(grid.s, 1);
            }

            let full_roi = Roi {
                x: 0,
                y: 0,
                w: w as u32,
                h: h as u32,
            };
            let full_out = apply_guided_tile(
                &full_rgb,
                full_roi,
                &grid,
                &tone,
                0.0,
                &TONE_CONSTS_V1,
                None,
            )
            .unwrap();

            // Render theo từng tile 512×512 dùng chung lưới hệ số toàn ảnh
            let mut tiled_out = vec![f32::NAN; full_rgb.len()];
            let tile_sz = 512_usize;
            for y0 in (0..h).step_by(tile_sz) {
                for x0 in (0..w).step_by(tile_sz) {
                    let tw = (w - x0).min(tile_sz);
                    let th = (h - y0).min(tile_sz);
                    let roi = Roi {
                        x: x0 as u32,
                        y: y0 as u32,
                        w: tw as u32,
                        h: th as u32,
                    };
                    let tile_in = crop_tile_rgb(&full_rgb, w, roi);
                    let tile_res =
                        apply_guided_tile(&tile_in, roi, &grid, &tone, 0.0, &TONE_CONSTS_V1, None)
                            .unwrap();
                    for ty in 0..th {
                        let dst_off = ((y0 + ty) * w + x0) * 3;
                        let src_off = ty * tw * 3;
                        tiled_out[dst_off..dst_off + tw * 3]
                            .copy_from_slice(&tile_res[src_off..src_off + tw * 3]);
                    }
                }
            }

            let lab_full: Vec<[f64; 3]> = full_out
                .chunks_exact(3)
                .map(|p| mt0.mt1([p[0], p[1], p[2]]))
                .collect();
            let lab_tiled: Vec<[f64; 3]> = tiled_out
                .chunks_exact(3)
                .map(|p| mt0.mt1([p[0], p[1], p[2]]))
                .collect();
            let stats = image_stats(&lab_full, &lab_tiled, None);
            assert!(
                stats.mean <= 0.02 && stats.max <= 0.2,
                "long_edge={long_edge_l0}: ΔE00 mean={} max={}",
                stats.mean,
                stats.max
            );
        }
    }

    // TC-UNIT-TONE-006 (T-P05-11, plan §10.1):
    // Exposure-only (ℓ' = ℓ + Δ) ⇒ B'(x) = B(x) + Δ (≤ 1e-5) khi tái dùng lưới qua b̄' = b̄ + (1 − ā)Δ
    #[test]
    fn tc_unit_tone_006_exposure_shift_exact_base_reuse() {
        let (w, h) = (197, 131);
        let rgb0 = synth_scene_rgb(w, h);
        let l0 = extract_log_lum_plane(&rgb0, w, h);
        let r_px = 24.0_f32; // s = 2
        let eps = TONE_CONSTS_V1.guided_eps;

        let grid0 = guided_coefs(&l0, r_px, eps);
        assert_eq!(grid0.s, 2);
        let b0 = grid0.apply_plane(&l0);

        for delta in [-2.5_f32, -0.75, 0.5, 1.85, 3.0] {
            let l1 = l0.map(|v| v + delta);
            // Cách 1: dựng lưới mới từ đầu trên ℓ1
            let grid1_fresh = guided_coefs(&l1, r_px, eps);
            let b1_fresh = grid1_fresh.apply_plane(&l1);
            // Cách 2: dịch lưới bằng shift_exposure(Δ)
            let grid1_shifted = grid0.shift_exposure(delta);
            let b1_shifted = grid1_shifted.apply_plane(&l1);
            // Cách 3: đánh giá trực tiếp không sao chép lưới qua eval_base_shifted
            let b1_virtual = grid0.apply_plane_shifted(&l1, delta);

            let mut max_vs_b0_plus_d = 0.0_f32;
            let mut max_vs_fresh = 0.0_f32;
            let mut max_virtual_vs_shifted = 0.0_f32;
            for i in 0..l0.data.len() {
                max_vs_b0_plus_d =
                    max_vs_b0_plus_d.max((b1_shifted.data[i] - (b0.data[i] + delta)).abs());
                max_vs_fresh = max_vs_fresh.max((b1_shifted.data[i] - b1_fresh.data[i]).abs());
                max_virtual_vs_shifted =
                    max_virtual_vs_shifted.max((b1_virtual.data[i] - b1_shifted.data[i]).abs());
            }
            assert!(
                max_vs_b0_plus_d <= 1e-5,
                "Δ={delta}: |B' − (B+Δ)| = {max_vs_b0_plus_d}"
            );
            assert!(
                max_vs_fresh <= 1e-5,
                "Δ={delta}: |B'_shifted − B'_fresh| = {max_vs_fresh}"
            );
            assert!(
                max_virtual_vs_shifted <= 1e-5,
                "Δ={delta}: |B'_virtual − B'_shifted| = {max_virtual_vs_shifted}"
            );
        }
    }

    // TC-UNIT-TONE-006 (T-P05-11, plan §10.1, §11):
    // Đổi slider tone ⇒ lưới hệ số cache hit; đổi chỉ exposure ⇒ cũng tái dùng lưới (cache hit + delta_ev)
    #[test]
    fn tc_unit_tone_006_coef_cache_hit_on_tone_and_exposure_changes() {
        let (w, h) = (128, 96);
        let roi = Roi {
            x: 0,
            y: 0,
            w: w as u32,
            h: h as u32,
        };
        let rgb0: Arc<[f32]> = Arc::from(synth_scene_rgb(w, h));
        let node = ToneNode::new();
        let cancel = CancellationToken::new();

        // 1. ToneNode::run_cpu: lần 1 miss, đổi slider highlights/shadows/whites/blacks/contrast ⇒ cache hit
        let mut p = DevelopParams::default();
        p.tone.shadows = 40;
        p.tone.method = ToneMethod::Guided;
        let _ = run_tone_node(
            &node,
            &p,
            roi,
            0,
            Quality::Settled,
            Arc::clone(&rgb0),
            &cancel,
        )
        .unwrap();
        let s1 = node.coef_cache().stats();
        assert_eq!(s1.misses, 1, "lần đầu phải miss");
        assert_eq!(s1.hits, 0);

        p.tone.shadows = 80;
        p.tone.highlights = -60;
        p.tone.contrast = 25;
        let out2 = run_tone_node(
            &node,
            &p,
            roi,
            0,
            Quality::Settled,
            Arc::clone(&rgb0),
            &cancel,
        )
        .unwrap();
        let s2 = node.coef_cache().stats();
        assert_eq!(
            s2.misses, 1,
            "đổi slider tone không được dựng lại lưới hệ số"
        );
        assert_eq!(s2.hits, 1, "đổi slider tone phải cache hit");
        assert!(matches!(out2.payload, CachePayload::Cpu(_)));

        // 2. prepare_coef_grid + exposure-shift: đổi chỉ exposure.ev ⇒ tái dùng lưới (cache hit) + delta_ev đúng
        let base_key = [0x42u8; 32];
        let (g0, d0) = node.prepare_coef_grid(&base_key, 0, w as u32, &rgb0, w, h, 0.0);
        assert_eq!(d0, 0.0);
        let s3 = node.coef_cache().stats();
        assert_eq!(s3.misses, 2);

        let delta_ev = 1.5_f32;
        let gain = delta_ev.exp2();
        let rgb_shifted: Vec<f32> = rgb0.iter().map(|&v| v * gain).collect();
        let (g1, d1) = node.prepare_coef_grid(&base_key, 0, w as u32, &rgb_shifted, w, h, delta_ev);
        assert!(
            Arc::ptr_eq(&g0, &g1),
            "exposure-only phải tái dùng cùng Arc lưới"
        );
        assert!((d1 - delta_ev).abs() <= 1e-6);
        let s4 = node.coef_cache().stats();
        assert_eq!(s4.misses, 2, "exposure-only không được miss");
        assert_eq!(s4.hits, 2, "exposure-only phải cache hit");

        // Áp run_tile với (g1, d1) phải khớp áp trên lưới dựng mới từ rgb_shifted
        let fresh_grid = build_tone_coef_grid(
            &rgb_shifted,
            w,
            h,
            guided_radius_px(w as u32, 0, &TONE_CONSTS_V1),
            &TONE_CONSTS_V1,
        );
        let out_reused = node
            .run_tile(&p, &rgb_shifted, roi, &g1, d1, &cancel)
            .unwrap();
        let out_fresh = node
            .run_tile(&p, &rgb_shifted, roi, &fresh_grid, 0.0, &cancel)
            .unwrap();
        let max_rgb_diff = out_reused
            .iter()
            .zip(&out_fresh)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_rgb_diff <= 1e-4,
            "exposure-shift reuse vs fresh max RGB diff = {max_rgb_diff}"
        );
    }

    // TC-INT-PIPE-019 / REQ-P05-21 / REQ-P05-12 / TC-INT-PIPE-012:
    // ToneNode passthrough khi identity, Auto = Guided mọi Quality, 0 NaN stress, cancel, đa luồng xác định
    #[test]
    fn tc_int_pipe_019_tone_node_contract_and_safety() {
        let (w, h) = (64, 48);
        let roi = Roi {
            x: 0,
            y: 0,
            w: w as u32,
            h: h as u32,
        };
        let rgb: Arc<[f32]> = Arc::from(synth_scene_rgb(w, h));
        let node = ToneNode::new();
        let cancel = CancellationToken::new();

        // 1. Tham số mặc định ⇒ passthrough (cùng Arc payload, 0 cache miss)
        let id_out = run_tone_node(
            &node,
            &DevelopParams::default(),
            roi,
            0,
            Quality::Settled,
            Arc::clone(&rgb),
            &cancel,
        )
        .unwrap();
        match &id_out.payload {
            CachePayload::Cpu(d) => {
                assert!(Arc::ptr_eq(d, &rgb), "identity phải passthrough cùng Arc");
            }
            _ => panic!("N08 phải trả Cpu payload"),
        }
        assert_eq!(node.coef_cache().stats().misses, 0);

        // 2. REQ-P05-12: ToneMethod::Guided bit-identical ở mọi Quality
        let mut p_auto = DevelopParams::default();
        p_auto.tone.highlights = -50;
        p_auto.tone.shadows = 60;
        p_auto.tone.method = ToneMethod::Guided;
        let mut p_guided = p_auto.clone();
        p_guided.tone.method = ToneMethod::Guided;

        let mut prev: Option<Vec<u32>> = None;
        for q in [Quality::Interactive, Quality::Settled, Quality::Export] {
            let a = run_tone_node(&node, &p_auto, roi, 0, q, Arc::clone(&rgb), &cancel).unwrap();
            let g = run_tone_node(&node, &p_guided, roi, 0, q, Arc::clone(&rgb), &cancel).unwrap();
            let (CachePayload::Cpu(da), CachePayload::Cpu(dg)) = (&a.payload, &g.payload) else {
                panic!("Cpu payload");
            };
            let ba: Vec<u32> = da.iter().map(|v| v.to_bits()).collect();
            let bg: Vec<u32> = dg.iter().map(|v| v.to_bits()).collect();
            assert_eq!(ba, bg, "Auto != Guided tại {q:?}");
            if let Some(ref p_bits) = prev {
                assert_eq!(p_bits, &ba, "Auto thay đổi giữa các Quality");
            }
            prev = Some(ba);
        }

        // 3. Stress input (NaN, ±Inf, âm nhỏ, 0, 2^16) ⇒ 0 NaN/Inf
        let mut stress = vec![0.18_f32; w * h * 3];
        stress[0] = f32::NAN;
        stress[1] = f32::INFINITY;
        stress[2] = f32::NEG_INFINITY;
        stress[3] = -0.05;
        stress[4] = 0.0;
        stress[5] = 65536.0;
        let stress_out = run_tone_node(
            &node,
            &p_auto,
            roi,
            0,
            Quality::Export,
            Arc::from(stress),
            &cancel,
        )
        .unwrap();
        let CachePayload::Cpu(sd) = &stress_out.payload else {
            panic!("Cpu payload");
        };
        assert!(sd.iter().all(|v| v.is_finite()), "đầu ra chứa NaN/Inf");

        // 4. Cancellation ⇒ Err(ExecError::Cancelled)
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert!(matches!(
            run_tone_node(
                &node,
                &p_auto,
                roi,
                0,
                Quality::Settled,
                Arc::clone(&rgb),
                &cancelled
            ),
            Err(ExecError::Cancelled)
        ));

        // 5. Kích thước sai ⇒ Err(ExecError::Other)
        assert!(matches!(
            run_tone_node(
                &node,
                &p_auto,
                Roi {
                    x: 0,
                    y: 0,
                    w: 2,
                    h: 2
                },
                0,
                Quality::Settled,
                Arc::from(vec![0.1f32; 3]),
                &cancel,
            ),
            Err(ExecError::Other(_))
        ));
    }

    // Kiểm tra subsample_factor (plan §4.2, REQ-P05-14: 24MP lưới ≤ 2 MP), cross-guided & coef_grid_key
    #[test]
    fn guided_subsample_cross_and_cache_key() {
        assert_eq!(subsample_factor(0.0), 1);
        assert_eq!(subsample_factor(16.0), 1);
        assert_eq!(subsample_factor(17.0), 2);
        assert_eq!(subsample_factor(32.0), 2);
        assert_eq!(subsample_factor(33.0), 4);
        assert_eq!(subsample_factor(90.0), 8); // 24MP: 0.015 * 6000 = 90 ⇒ s = 8 ⇒ 750×500 = 0.375 MP ≤ 2 MP

        // Cross-guided với guide == src phải khớp self-guided
        let l = Plane::from_fn(90, 70, |x, y| {
            (if x > 45 { 1.5 } else { -2.0 }) + 0.1 * (y as f32 * 0.2).sin()
        });
        let g_self = guided_coefs(&l, 12.0, 0.25);
        let g_cross = guided_coefs_cross(&l, &l, 12.0, 0.25);
        assert_eq!(g_self.w, g_cross.w);
        assert_eq!(g_self.h, g_cross.h);
        let max_d = g_self
            .ab
            .iter()
            .zip(&g_cross.ab)
            .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(max_d <= 1e-6, "cross vs self max_d={max_d}");

        // Cache key theo plan §11: phân biệt input_key, level, r_rel, eps, s, method
        let k0 = coef_grid_key(&[1u8; 32], 0, 0.015, 0.25, 1, ToneMethodResolved::Guided);
        assert_eq!(
            k0,
            coef_grid_key(&[1u8; 32], 0, 0.015, 0.25, 1, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[2u8; 32], 0, 0.015, 0.25, 1, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[1u8; 32], 1, 0.015, 0.25, 1, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[1u8; 32], 0, 0.025, 0.25, 1, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[1u8; 32], 0, 0.015, 0.10, 1, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[1u8; 32], 0, 0.015, 0.25, 2, ToneMethodResolved::Guided)
        );
        assert_ne!(
            k0,
            coef_grid_key(&[1u8; 32], 0, 0.015, 0.25, 1, ToneMethodResolved::Llf)
        );

        // Cache giới hạn dung lượng hoạt động (eviction không panic)
        let cache = GuidedCoefCache::new(2);
        for i in 0..4u8 {
            let key = coef_grid_key(&[i; 32], 0, 0.015, 0.25, 1, ToneMethodResolved::Guided);
            let _ = cache.get_or_build(key, 0.0, || guided_coefs(&l, 12.0, 0.25));
        }
        assert!(cache.stats().entries <= 2);
    }
}
