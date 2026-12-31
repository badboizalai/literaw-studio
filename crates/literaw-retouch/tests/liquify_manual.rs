//! SPEC-R05: liquify tay (`U_m`, dab Push/Pucker/Bloat/Reconstruct, kẹp 0,15·cạnh ngắn,
//! Jacobian cục bộ, codec `f16q64+zstd+base64url`, ghép `b_faces ∘ b_manual`) — T-R05-06.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::float_cmp,
    clippy::many_single_char_names
)]

use literaw_ai::face::{LANDMARK_COUNT, Point3N};
use literaw_retouch::liquify::{
    Derived, FaceFrame, LiquifyBrushTool, LiquifyDab, LiquifyFaceParams, LiquifyManualParams,
    MANUAL_CODEC, MANUAL_LIMIT_BYTES, MANUAL_WARN_BYTES, ManualGrid, ManualGridError, MlsMode, V2,
    compose_faces_and_manual, compose_inverse, controls, dab_footprint, sample_field_grid, solve,
    validate_layer,
};
use proptest::prelude::*;
use serde_json::json;

#[allow(dead_code)]
#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

/// Bộ sinh giả ngẫu nhiên tất định (xorshift64*) cho test biên dung lượng zstd.
struct Rng64(u64);

impl Rng64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_signed(&mut self, amp: f32) -> f32 {
        let unit = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        (unit * 2.0 - 1.0) * amp
    }
}

fn fill_noisy_rows(grid: &mut ManualGrid, rows: usize, amp: f32, seed: u64) {
    let mut rng = Rng64(seed);
    let w = usize::from(grid.w);
    let count = rows.min(usize::from(grid.h)) * w;
    for cell in &mut grid.u[..count] {
        *cell = [rng.next_signed(amp), rng.next_signed(amp)];
    }
}

// TC-UNIT-LIQ-010: kích thước lưới ⌈cạnh/8⌉ và giới hạn 1..=2048.
#[test]
fn tc_unit_liq_010_grid_dimensions_for_image() {
    let g24 = ManualGrid::for_image(6000, 4000).expect("24MP grid");
    assert_eq!((g24.w, g24.h), (750, 500));
    assert_eq!(g24.u.len(), 750 * 500);
    assert!(g24.is_zero());
    assert!(g24.jacobian_ok());

    let g61 = ManualGrid::for_image(9504, 6336).expect("61MP grid");
    assert_eq!((g61.w, g61.h), (1188, 792));

    let odd = ManualGrid::for_image(1001, 505).expect("odd image");
    assert_eq!((odd.w, odd.h), (126, 64));

    let huge = ManualGrid::for_image(24_000, 16_000).expect("huge image capped to 2048");
    assert_eq!((huge.w, huge.h), (2048, 1366));

    assert!(matches!(
        ManualGrid::for_image(0, 100),
        Err(ManualGridError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        ManualGrid::new(0, 10),
        Err(ManualGridError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        ManualGrid::new(2049, 10),
        Err(ManualGridError::InvalidDimensions { .. })
    ));
}

// TC-UNIT-LIQ-010: quy ước dấu ngược b = v + U_m cho Push và phạm vi r_b.
#[test]
fn tc_unit_liq_010_push_sign_and_footprint() {
    let (w, h) = (128u16, 96u16);
    let center = V2::new(0.5, 0.375);
    let radius = 0.12_f32;
    let pressure = 80.0_f32;
    let p_prime = f64::from(pressure) / 100.0;

    // Push sang phải (+Δm): nội dung dịch phải ⇒ lấy mẫu từ bên trái ⇒ U_m.x < 0.
    let mut push = ManualGrid::new(w, h).expect("grid");
    let dm = V2::new(0.02, -0.01);
    let out = push.apply_dab(
        LiquifyBrushTool::Push,
        LiquifyDab {
            x: center.x as f32,
            y: center.y as f32,
            dx: dm.x as f32,
            dy: dm.y as f32,
        },
        radius,
        pressure,
    );
    assert_eq!(out.scale, 1.0);
    assert!(!out.fold_limited);
    assert!(!out.clamped);
    let mut touched = 0usize;
    for j in 0..h {
        for i in 0..w {
            let pos = push.node_pos(i, j);
            let dist = (pos - center).norm();
            let u = push.u[usize::from(j) * usize::from(w) + usize::from(i)];
            if dist >= f64::from(radius) {
                assert_eq!(u, [0.0, 0.0], "ngoài bán kính r_b phải bằng 0");
            } else {
                touched += 1;
                let k = dab_footprint(dist, f64::from(radius));
                let expected = dm * (-p_prime * 0.5 * k);
                assert!((f64::from(u[0]) - expected.x).abs() < 1e-6);
                assert!((f64::from(u[1]) - expected.y).abs() < 1e-6);
                assert!(u[0] < 0.0 && u[1] > 0.0, "dấu ngược với Δm");
            }
        }
    }
    assert!(touched > 50);
}

// TC-UNIT-LIQ-010: quy ước dấu ngược b = v + U_m cho Pucker (+hướng tâm ra ngoài) và Bloat (-vào tâm).
#[test]
fn tc_unit_liq_010_pucker_and_bloat_signs() {
    let (w, h) = (128u16, 96u16);
    let center = V2::new(0.5, 0.375);
    let radius = 0.12_f32;
    let dab = LiquifyDab {
        x: center.x as f32,
        y: center.y as f32,
        dx: 0.0,
        dy: 0.0,
    };

    for (tool, sign) in [
        (LiquifyBrushTool::Pucker, 1.0_f64),
        (LiquifyBrushTool::Bloat, -1.0_f64),
    ] {
        let mut grid = ManualGrid::new(w, h).expect("grid");
        let out = grid.apply_dab(tool, dab, radius, 100.0);
        assert_eq!(out.scale, 1.0);
        let mut checked = 0usize;
        for j in 0..h {
            for i in 0..w {
                let pos = grid.node_pos(i, j);
                let rel = pos - center;
                let dist = rel.norm();
                let [ux, uy] = grid.u[usize::from(j) * usize::from(w) + usize::from(i)];
                let u = V2::new(f64::from(ux), f64::from(uy));
                if dist >= f64::from(radius) {
                    assert_eq!([ux, uy], [0.0, 0.0]);
                } else if dist > 1e-6 {
                    checked += 1;
                    let k = dab_footprint(dist, f64::from(radius));
                    let expected = rel * (sign * 0.05 * k);
                    assert!((u - expected).norm() < 1e-6);
                    assert!(sign * rel.dot(u) > 0.0);
                    let src_dist = (grid.map_inverse(pos) - center).norm();
                    assert!(sign * (src_dist - dist) > 0.0);
                }
            }
        }
        assert!(checked > 50);
    }
}

// TC-UNIT-LIQ-010 (AC-R05-11): Reconstruct đúng công thức 1 - p'·0,35·K và giảm ≥ 95 %.
#[test]
fn tc_unit_liq_010_reconstruct_reduces_by_at_least_95_percent() {
    // Kiểm công thức 1 dab và 7 dab tại chỗ ở tâm (0,65^7 ≈ 4,90 % ≤ 5 %).
    let mut single = ManualGrid::new(96, 96).expect("grid");
    let c = single.node_pos(48, 48);
    let idx = 48 * 96 + 48;
    single.apply_dab(
        LiquifyBrushTool::Push,
        LiquifyDab {
            x: c.x as f32,
            y: c.y as f32,
            dx: 0.03,
            dy: 0.0,
        },
        0.15,
        100.0,
    );
    let before = single.u[idx][0];
    assert!(before.abs() > 0.01);
    single.apply_dab(
        LiquifyBrushTool::Reconstruct,
        LiquifyDab {
            x: c.x as f32,
            y: c.y as f32,
            dx: 0.0,
            dy: 0.0,
        },
        0.15,
        100.0,
    );
    assert!((single.u[idx][0] - before * 0.65).abs() < 1e-6);
    for _ in 0..6 {
        single.apply_dab(
            LiquifyBrushTool::Reconstruct,
            LiquifyDab {
                x: c.x as f32,
                y: c.y as f32,
                dx: 0.0,
                dy: 0.0,
            },
            0.15,
            100.0,
        );
    }
    assert!(single.u[idx][0].abs() <= before.abs() * 0.05);

    // Kịch bản AC-R05-11 trên lưới 24MP (750×500): 50 dab Push/Pucker/Bloat rồi 5 lượt quét
    // Reconstruct áp lực 100 qua cùng vùng ⇒ ‖U_m‖ giảm ≥ 95 % (còn ≤ 5 %).
    let mut grid = ManualGrid::for_image(6000, 4000).expect("24MP grid");
    let r = 0.08_f32;
    for k in 0..50usize {
        let t = k as f32 / 49.0;
        let x = 0.42 + 0.16 * t;
        let y = 0.30 + 0.04 * (t * std::f32::consts::TAU).sin();
        let (tool, dx, dy) = match k % 3 {
            0 => (LiquifyBrushTool::Push, 0.006, -0.003),
            1 => (LiquifyBrushTool::Pucker, 0.0, 0.0),
            _ => (LiquifyBrushTool::Bloat, 0.0, 0.0),
        };
        grid.apply_dab(tool, LiquifyDab { x, y, dx, dy }, r, 85.0);
    }
    assert!(grid.jacobian_ok());
    let max_norm = |g: &ManualGrid| -> f64 {
        g.u.iter()
            .map(|&[x, y]| f64::from(x).hypot(f64::from(y)))
            .fold(0.0, f64::max)
    };
    let before_max = max_norm(&grid);
    assert!(before_max > 0.005, "50 dab phải tạo dịch chuyển đáng kể");

    // 5 lượt quét Reconstruct (bước 0,25·r) phủ kín vùng vẽ.
    let step = r * 0.25;
    for _pass in 0..5 {
        let mut y = 0.22_f32;
        while y <= 0.42 {
            let mut x = 0.34_f32;
            while x <= 0.66 {
                grid.apply_dab(
                    LiquifyBrushTool::Reconstruct,
                    LiquifyDab {
                        x,
                        y,
                        dx: 0.0,
                        dy: 0.0,
                    },
                    r,
                    100.0,
                );
                x += step;
            }
            y += step;
        }
    }
    let after_max = max_norm(&grid);
    assert!(
        after_max <= before_max * 0.05,
        "Reconstruct 5 lượt phải giảm ≥ 95 %: trước {before_max}, sau {after_max}"
    );
    assert!(grid.jacobian_ok());
}

// TC-UNIT-LIQ-010: kẹp biên độ 0,15·cạnh ngắn trên cả lưới ngang, dọc và vuông.
#[test]
fn tc_unit_liq_010_clamps_displacement_to_15_percent_short_edge() {
    for (w, h, expected_cap) in [
        (120u16, 80u16, 0.15 * 80.0 / 120.0), // 3:2 ngang → 0,10
        (80u16, 120u16, 0.15 * 80.0 / 120.0), // 2:3 dọc → 0,10
        (100u16, 100u16, 0.15),               // 1:1 vuông → 0,15
    ] {
        let mut grid = ManualGrid::new(w, h).expect("grid");
        assert!((grid.max_displacement() - expected_cap).abs() < 1e-12);
        let center = grid.node_pos(w / 2, h / 2);
        let mut any_clamped = false;
        // Đẩy lặp nhiều dab bán kính rộng theo hướng chéo (3, 4) để đạt trần mà không gập.
        for _ in 0..80 {
            let out = grid.apply_dab(
                LiquifyBrushTool::Push,
                LiquifyDab {
                    x: center.x as f32,
                    y: center.y as f32,
                    dx: 0.006,
                    dy: 0.008,
                },
                0.85,
                100.0,
            );
            any_clamped |= out.clamped;
        }
        assert!(any_clamped, "phải chạm kẹp 0,15·cạnh ngắn cho {w}×{h}");
        let peak = grid
            .u
            .iter()
            .map(|&[x, y]| f64::from(x).hypot(f64::from(y)))
            .fold(0.0, f64::max);
        assert!(peak <= expected_cap + 1e-6, "peak {peak} > {expected_cap}");
        assert!(
            peak >= expected_cap - 1e-4,
            "peak {peak} phải đạt sát trần {expected_cap}"
        );
        // Hướng vector tại tâm phải giữ tỷ lệ (-3, -4).
        let [ux, uy] = grid.u[usize::from(h / 2) * usize::from(w) + usize::from(w / 2)];
        let ratio = (f64::from(ux) / f64::from(uy) - 0.75).abs();
        assert!(ratio < 1e-4, "kẹp phải giữ hướng vector: {ux}, {uy}");
        assert!(grid.jacobian_ok());
    }
}

// TC-UNIT-LIQ-010: kiểm Jacobian cục bộ mỗi dab giữ det J ∈ [0,25; 4] kể cả dab cực mạnh.
#[test]
fn tc_unit_liq_010_local_jacobian_guard_prevents_folding() {
    let mut grid = ManualGrid::new(96, 96).expect("grid");
    let center = grid.node_pos(48, 48);

    // 1. Push cực mạnh ở bán kính nhỏ sẽ gây gập nếu không có bộ giữ cục bộ.
    let push_out = grid.apply_dab(
        LiquifyBrushTool::Push,
        LiquifyDab {
            x: center.x as f32,
            y: center.y as f32,
            dx: 0.25,
            dy: 0.0,
        },
        0.06,
        100.0,
    );
    assert!(push_out.fold_limited, "dab quá mạnh phải bị giảm biên độ");
    assert!(push_out.scale < 1.0);
    assert!(grid.jacobian_ok());

    // 2. Pucker lặp rất nhiều lần: det J tiến sát 4 và bị chặn không vượt 4.
    let mut pucker_grid = ManualGrid::new(96, 96).expect("grid");
    let mut pucker_limited = false;
    for _ in 0..80 {
        let out = pucker_grid.apply_dab(
            LiquifyBrushTool::Pucker,
            LiquifyDab {
                x: center.x as f32,
                y: center.y as f32,
                dx: 0.0,
                dy: 0.0,
            },
            0.12,
            100.0,
        );
        pucker_limited |= out.fold_limited;
        assert!(pucker_grid.jacobian_ok());
    }
    assert!(pucker_limited, "Pucker lặp 80 lần phải chạm trần det J ≤ 4");

    // 3. Bloat lặp rất nhiều lần: det J tiến sát 0,25 và bị chặn không xuống dưới 0,25.
    let mut bloat_grid = ManualGrid::new(96, 96).expect("grid");
    let mut bloat_limited = false;
    for _ in 0..80 {
        let out = bloat_grid.apply_dab(
            LiquifyBrushTool::Bloat,
            LiquifyDab {
                x: center.x as f32,
                y: center.y as f32,
                dx: 0.0,
                dy: 0.0,
            },
            0.12,
            100.0,
        );
        bloat_limited |= out.fold_limited;
        assert!(bloat_grid.jacobian_ok());
    }
    assert!(bloat_limited, "Bloat lặp 80 lần phải chạm sàn det J ≥ 0,25");
}

fn any_dab() -> impl Strategy<Value = (LiquifyBrushTool, LiquifyDab, f32, f32)> {
    let tool = prop_oneof![
        Just(LiquifyBrushTool::Push),
        Just(LiquifyBrushTool::Pucker),
        Just(LiquifyBrushTool::Bloat),
        Just(LiquifyBrushTool::Reconstruct),
    ];
    (
        tool,
        0.0f32..=1.0,
        0.0f32..=0.75,
        -0.2f32..=0.2,
        -0.2f32..=0.2,
        0.02f32..=0.25,
        1.0f32..=100.0,
    )
        .prop_map(|(tool, x, y, dx, dy, r, p)| (tool, LiquifyDab { x, y, dx, dy }, r, p))
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    // TC-UNIT-LIQ-010: mọi chuỗi dab ngẫu nhiên đều giữ ‖U_m‖ ≤ 0,15·cạnh ngắn và det J ∈ [0,25; 4].
    #[test]
    fn tc_unit_liq_010_random_dab_sequence_preserves_invariants(
        dabs in proptest::collection::vec(any_dab(), 1..25)
    ) {
        let mut grid = ManualGrid::new(48, 36).expect("grid");
        let cap = grid.max_displacement();
        for (tool, dab, r, p) in dabs {
            grid.apply_dab(tool, dab, r, p);
            prop_assert!(grid.jacobian_ok());
            for &[ux, uy] in &grid.u {
                prop_assert!(ux.is_finite() && uy.is_finite());
                prop_assert!(f64::from(ux).hypot(f64::from(uy)) <= cap + 1e-6);
            }
        }
    }
}

// TC-UNIT-LIQ-010 (REQ-R05-17, AC-R05-11): codec f16q64+zstd+base64url round-trip ≤ 1/64 px chuẩn hóa,
// tất định và hợp lệ với schema `liquify_manual`.
#[test]
fn tc_unit_liq_010_codec_round_trip_precision_and_idempotence() {
    // Phủ toàn dải hợp lệ [-0,15; +0,15] kể cả sát trần 0,15, giá trị nhỏ và 0.
    let mut grid = ManualGrid::new(64, 64).expect("grid");
    for (idx, cell) in grid.u.iter_mut().enumerate() {
        let t = idx as f64 / f64::from(64 * 64 - 1);
        let ux = ((t * 2.0 - 1.0) * 0.15) as f32;
        let uy = (((t * 17.0).sin()) * 0.149_99) as f32;
        *cell = [ux, uy];
    }
    grid.u[0] = [0.0, 0.0];
    grid.u[1] = [0.15, -0.15];
    grid.u[2] = [1e-5, -1e-5];

    let encoded = grid.encode().expect("encode");
    assert_eq!(encoded.params.codec, MANUAL_CODEC);
    assert!(!encoded.size_warning);
    assert!(encoded.compressed_bytes <= MANUAL_LIMIT_BYTES);
    encoded.params.validate().expect("params validate");

    // Hợp lệ với `validate_layer` của SPEC-R05 / P13.
    let layer = json!({
        "id": "liq-m-1",
        "type": "liquify_manual",
        "enabled": true,
        "opacity": 1.0,
        "params": encoded.params,
    });
    assert!(validate_layer(&layer).is_ok());

    let decoded = ManualGrid::decode(&encoded.params).expect("decode");
    assert_eq!((decoded.w, decoded.h), (grid.w, grid.h));
    let mut max_err_norm_px = 0.0_f64;
    for (&[ox, oy], &[dx, dy]) in grid.u.iter().zip(&decoded.u) {
        let ex = (f64::from(ox) - f64::from(dx)).abs() * 1024.0;
        let ey = (f64::from(oy) - f64::from(dy)).abs() * 1024.0;
        max_err_norm_px = max_err_norm_px.max(ex).max(ey);
    }
    assert!(
        max_err_norm_px <= 1.0 / 64.0,
        "sai số round-trip {max_err_norm_px} px chuẩn hóa > 1/64"
    );
    assert_eq!(decoded.u[0], [0.0, 0.0]);

    // Tái mã hóa phải giống hệt từng byte (tất định + lũy đẳng).
    let reencoded = decoded.encode().expect("re-encode");
    assert_eq!(reencoded.params, encoded.params);

    // Lưới 24MP (750×500) sau 50 dab phải gọn ≪ 1 MiB.
    let mut g24 = ManualGrid::for_image(6000, 4000).expect("24MP");
    for k in 0..50usize {
        let t = k as f32 / 49.0;
        g24.apply_dab(
            LiquifyBrushTool::Push,
            LiquifyDab {
                x: 0.35 + 0.3 * t,
                y: 0.33,
                dx: 0.005,
                dy: -0.002,
            },
            0.07,
            75.0,
        );
    }
    let enc24 = g24.encode().expect("encode 24MP");
    assert!(!enc24.size_warning);
    assert!(enc24.compressed_bytes < MANUAL_WARN_BYTES);
    let dec24 = ManualGrid::decode(&enc24.params).expect("decode 24MP");
    let max_24 = g24
        .u
        .iter()
        .zip(&dec24.u)
        .map(|(&[ax, ay], &[bx, by])| {
            ((f64::from(ax) - f64::from(bx)).abs()).max((f64::from(ay) - f64::from(by)).abs())
                * 1024.0
        })
        .fold(0.0, f64::max);
    assert!(max_24 <= 1.0 / 64.0, "24MP round-trip {max_24} > 1/64");
}

// TC-UNIT-LIQ-010 (REQ-R05-17): cảnh báo > 0,75 MiB, từ chối > 1 MiB, và từ chối payload hỏng.
#[test]
fn tc_unit_liq_010_codec_size_warning_limit_and_rejection() {
    // 600×600×4 = 1,44 MB raw; nhiễu biên độ đủ lớn tạo dữ liệu zstd khó nén để kiểm hai mốc.
    // Mốc cảnh báo: (0,75 MiB, 1,0 MiB].
    let mut warn_grid = ManualGrid::new(600, 600).expect("grid");
    fill_noisy_rows(&mut warn_grid, 390, 0.14, 0x51A7_0001);
    let warned = warn_grid
        .encode()
        .expect("payload giữa 0,75 và 1 MiB vẫn mã hóa được");
    assert!(
        warned.compressed_bytes > MANUAL_WARN_BYTES
            && warned.compressed_bytes <= MANUAL_LIMIT_BYTES,
        "cần nằm trong (0,75 MiB, 1 MiB], thực tế {} B",
        warned.compressed_bytes
    );
    assert!(warned.size_warning);
    assert_eq!(
        ManualGrid::decode(&warned.params).expect("decode warned").w,
        600
    );

    // Mốc vượt trần > 1 MiB phải bị từ chối.
    let mut huge_grid = ManualGrid::new(600, 600).expect("grid");
    fill_noisy_rows(&mut huge_grid, 600, 0.14, 0x51A7_0002);
    assert!(matches!(
        huge_grid.encode(),
        Err(ManualGridError::TooLarge { bytes, limit })
            if bytes > MANUAL_LIMIT_BYTES && limit == MANUAL_LIMIT_BYTES
    ));

    // Từ chối codec sai, base64url có đệm `=` hoặc bit đệm khác 0, zstd hỏng, lệch kích thước.
    let valid = ManualGrid::new(8, 8).expect("8x8").encode().expect("ok");
    let mut bad_codec = valid.params.clone();
    bad_codec.codec = "raw".to_owned();
    assert!(matches!(
        ManualGrid::decode(&bad_codec),
        Err(ManualGridError::InvalidCodec(_))
    ));

    let mut padded = valid.params.clone();
    padded.data.push('=');
    assert!(matches!(
        ManualGrid::decode(&padded),
        Err(ManualGridError::InvalidBase64)
    ));

    let bad_pad_bits = LiquifyManualParams {
        grid_w: 8,
        grid_h: 8,
        codec: MANUAL_CODEC.to_owned(),
        data: "AB".to_owned(), // 2 ký tự base64url có 4 bit đệm; 'B' đặt bit đệm khác 0
    };
    assert!(matches!(
        ManualGrid::decode(&bad_pad_bits),
        Err(ManualGridError::InvalidBase64)
    ));

    let bad_zstd = LiquifyManualParams {
        grid_w: 8,
        grid_h: 8,
        codec: MANUAL_CODEC.to_owned(),
        data: "AAAA".to_owned(),
    };
    assert!(matches!(
        ManualGrid::decode(&bad_zstd),
        Err(ManualGridError::InvalidZstd)
    ));

    let mut wrong_dims = valid.params.clone();
    wrong_dims.grid_w = 9;
    assert!(matches!(
        ManualGrid::decode(&wrong_dims),
        Err(ManualGridError::InvalidZstd)
    ));

    let mut nan_grid = ManualGrid::new(4, 4).expect("4x4");
    nan_grid.u[0][0] = f32::NAN;
    assert!(matches!(nan_grid.encode(), Err(ManualGridError::NonFinite)));
}

// TC-UNIT-LIQ-010 (REQ-R05-18): ghép `b = b_faces ∘ b_manual` đúng thứ tự và nghịch đảo thuận.
#[test]
fn tc_unit_liq_010_compose_faces_after_manual_and_forward_inverse() {
    let raw = syn_face::canonical(0.0);
    let width_px = 2400_u32;
    let height_px = 1600_u32;
    let img_w = f64::from(width_px);
    let img_h = f64::from(height_px);
    let long_edge = img_w;
    // Đặt mặt chuẩn vào giữa ảnh 2400×1600.
    let px: Vec<V2> = raw
        .iter()
        .map(|p| V2::new(p[0] + img_w * 0.5, p[1] + img_h * 0.5))
        .collect();
    let pts: Vec<Point3N> = raw
        .iter()
        .map(|p| Point3N {
            x: p[0] as f32,
            y: p[1] as f32,
            z: p[2] as f32,
        })
        .collect();
    let pts: &[Point3N; LANDMARK_COUNT] = pts.as_slice().try_into().expect("478");
    let frame = FaceFrame::new(&px).expect("frame");
    let derived = Derived::new(&frame, &px, pts).expect("derived");
    let face_params = LiquifyFaceParams {
        eye_size: 80,
        face_width: -90,
        ..LiquifyFaceParams::default()
    };
    let c = controls(&frame, &px, &derived, &face_params);
    let face_grid = solve(&frame, &c, MlsMode::Similarity);

    let mut manual = ManualGrid::for_image(width_px, height_px).expect("manual");
    let cheek = frame.to_px(V2::new(0.45, 0.25));
    manual.apply_dab(
        LiquifyBrushTool::Push,
        LiquifyDab {
            x: (cheek.x / long_edge) as f32,
            y: (cheek.y / long_edge) as f32,
            dx: 0.04,
            dy: -0.02,
        },
        0.15,
        100.0,
    );

    // b(v) = b_faces(b_manual(v)) khác với b_manual(b_faces(v)).
    let v = cheek;
    let composed = compose_faces_and_manual(
        v,
        long_edge,
        std::slice::from_ref(&face_grid),
        Some(&manual),
    );
    let w_manual = manual.map_inverse_px(v, long_edge);
    let expected = w_manual + sample_field_grid(&face_grid, w_manual);
    assert!((composed - expected).norm() < 1e-12);

    let reversed_w = v + sample_field_grid(&face_grid, v);
    let reversed = manual.map_inverse_px(reversed_w, long_edge);
    assert!(
        (composed - reversed).norm() > 0.1,
        "b_faces∘b_manual phải khác thứ tự ngược lại tại điểm có gradient"
    );

    // Ghép qua closure tổng quát khớp hệt.
    let via_closure = compose_inverse(v, long_edge, Some(&manual), |p| {
        sample_field_grid(&face_grid, p)
    });
    assert_eq!(composed, via_closure);

    // Lưới 0 + không mặt ⇒ đồng nhất tuyệt đối.
    let zero = ManualGrid::new(32, 24).expect("zero");
    assert_eq!(compose_faces_and_manual(v, long_edge, &[], Some(&zero)), v);
    assert_eq!(compose_faces_and_manual(v, long_edge, &[], None), v);

    // Ánh xạ thuận map_forward là nghịch đảo của map_inverse.
    let src_norm = V2::new(cheek.x / long_edge, cheek.y / long_edge);
    let dst_norm = manual.map_forward(src_norm);
    let back = manual.map_inverse(dst_norm);
    assert!(
        (back - src_norm).norm() < 1e-6,
        "b_manual(f_manual(s)) phải khớp s: sai {}",
        (back - src_norm).norm()
    );
}
