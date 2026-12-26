// TC-UNIT-SEG-003, TC-UNIT-SEG-001: Kiểm thử CPU tham chiếu `classic_sky` (SPEC-M05 T-M05-03,
// `contracts/sky-classic.md` §2 & §4) và đánh giá sớm spike S-M05-1 trên 50 cảnh phong cảnh tổng hợp.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use literaw_ai::{
    face::{AnalysisImage, AnalysisSpace},
    parsing::{LOW_CONFIDENCE_THRESHOLD, MaskPlane, MaskSource, ParseError},
};
use literaw_core::analysis::seg::{
    CLASSIC_SKY_IMPL_VERSION, classic_sky, classic_sky_from_analysis,
};
use tokio_util::sync::CancellationToken;

/// PRNG xác định (SplitMix64) sinh nhiễu/kết cấu tổng hợp.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// IoU nhị phân tại ngưỡng `α >= 0,5` (`v >= 128` trong R8).
fn binary_iou(plane: &MaskPlane, gt: &[bool]) -> f64 {
    assert_eq!(plane.data.len(), gt.len());
    let mut inter = 0u64;
    let mut union = 0u64;
    for (&v, &g) in plane.data.iter().zip(gt.iter()) {
        let p = v >= 128;
        if p && g {
            inter += 1;
        }
        if p || g {
            union += 1;
        }
    }
    if union == 0 {
        1.0
    } else {
        inter as f64 / union as f64
    }
}

/// Fixture tổng hợp theo `contracts/sky-classic.md` §4:
/// gradient trời + đường chân trời răng cưa + "cây" kết cấu cao có lỗ trời liên thông với trời.
const OPEN_BRANCH_END: f32 = 0.86;

fn make_landscape_with_tree_hole(
    w: u32,
    h: u32,
    seed: u64,
    branch_end: f32,
) -> (Vec<u8>, Vec<bool>, Vec<bool>) {
    let mut rng = Rng::new(seed);
    let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
    let mut gt_sky = vec![false; (w as usize) * (h as usize)];
    let mut gt_hole = vec![false; (w as usize) * (h as usize)];

    let wf = w as f32;
    let hf = h as f32;

    // Đường chân trời răng cưa (núi + đồi) quanh 52% chiều cao ảnh.
    let horizon: Vec<f32> = (0..w)
        .map(|x| {
            let xn = x as f32 / wf;
            let jagged = 0.05 * (xn * std::f32::consts::TAU * 3.0).sin()
                + 0.025 * (xn * std::f32::consts::TAU * 7.0 + 0.7).cos()
                + 0.015 * ((xn * 17.0).fract() - 0.5).abs();
            (0.52 + jagged) * hf
        })
        .collect();

    // Cây có tán nhô lên vùng trời ở bên phải, gồm nhánh vươn ra tạo "lỗ/hốc trời" bên dưới tán
    // (liên thông 4-hướng với vùng trời mở bên trái tán) + thân cây chạm mặt đất.
    let trunk_x0 = (0.72 * wf) as u32;
    let trunk_x1 = (0.78 * wf) as u32;
    let canopy_top = (0.20 * hf) as u32;
    let canopy_mid = (0.31 * hf) as u32;
    let canopy_left = (0.52 * wf) as u32;
    let canopy_right = (0.90 * wf) as u32;
    // Khối nhánh dưới tạo hốc trời giữa `canopy_mid..lower_branch_top` ở `x ∈ [canopy_left, trunk_x0]`
    let lower_branch_top = (0.41 * hf) as u32;
    let lower_branch_bot = (0.48 * hf) as u32;
    let lower_branch_left = (0.58 * wf) as u32;
    // Chừa lối nối 4 hướng với trời mở ở dưới nhánh phải.
    let lower_branch_right = (branch_end * wf) as u32;

    for y in 0..h {
        let yn = y as f32 / hf;
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let horiz_y = horizon[x as usize];

            let in_trunk = x >= trunk_x0 && x <= trunk_x1 && y >= canopy_top;
            let in_upper_canopy =
                x >= canopy_left && x <= canopy_right && y >= canopy_top && y <= canopy_mid;
            let in_lower_branch = x >= lower_branch_left
                && x <= lower_branch_right
                && y >= lower_branch_top
                && y <= lower_branch_bot;
            let in_tree = in_trunk || in_upper_canopy || in_lower_branch;

            let is_sky = (y as f32) < horiz_y && !in_tree;
            let is_hole = is_sky
                && x >= lower_branch_left
                && x < trunk_x0
                && y > canopy_mid
                && y < lower_branch_top;

            gt_sky[idx] = is_sky;
            gt_hole[idx] = is_hole;

            let px = if is_sky {
                // Gradient trời xanh mượt từ đỉnh xuống đường chân trời
                let gradient = (yn / 0.60).clamp(0.0, 1.0);
                let red = 68.0 + 95.0 * gradient;
                let green = 132.0 + 78.0 * gradient;
                let blue = 212.0 + 30.0 * gradient;
                [clamp_u8(red), clamp_u8(green), clamp_u8(blue)]
            } else if in_tree {
                // Tán cây kết cấu cao màu xanh đậm/nâu
                let n = rng.signed() * 28.0;
                if in_trunk && y > canopy_mid {
                    [
                        clamp_u8(62.0 + n),
                        clamp_u8(44.0 + n * 0.8),
                        clamp_u8(30.0 + n * 0.6),
                    ]
                } else {
                    [
                        clamp_u8(34.0 + n * 0.7),
                        clamp_u8(68.0 + n),
                        clamp_u8(30.0 + n * 0.6),
                    ]
                }
            } else {
                // Mặt đất kết cấu cao (đất, cỏ, đá)
                let n = rng.signed() * 32.0;
                let patch = ((x / 11 + y / 13) % 3) as f32 * 14.0;
                [
                    clamp_u8(78.0 + patch + n),
                    clamp_u8(84.0 + patch * 0.7 + n),
                    clamp_u8(52.0 + n * 0.7),
                ]
            };
            rgb[idx * 3] = px[0];
            rgb[idx * 3 + 1] = px[1];
            rgb[idx * 3 + 2] = px[2];
        }
    }
    (rgb, gt_sky, gt_hole)
}

/// Fixture không có trời: cảnh trong nhà / bức tường kết cấu tối đến tận mép trên.
fn make_no_sky_indoor(w: u32, h: u32, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 3;
            // Gạch/tường tối + kệ đồ nhiều cạnh ngay từ hàng đầu
            let brick = if (y / 12 + x / 24).is_multiple_of(2) {
                20.0
            } else {
                -15.0
            };
            let n = rng.signed() * 18.0;
            let base_l = if y < h / 2 { 45.0 } else { 85.0 };
            rgb[idx] = clamp_u8(base_l + brick + n);
            rgb[idx + 1] = clamp_u8(base_l * 0.85 + brick * 0.8 + n);
            rgb[idx + 2] = clamp_u8(base_l * 0.70 + brick * 0.6 + n);
        }
    }
    rgb
}

// TC-UNIT-SEG-003
#[test]
fn synthetic_sky_jagged_horizon_and_tree_hole_achieves_high_iou() {
    let (w, h) = (2048, 1536);
    let (rgb, gt_sky, gt_hole) = make_landscape_with_tree_hole(w, h, 0x1234_5678, OPEN_BRANCH_END);
    let cancel = CancellationToken::new();

    let plane = classic_sky(&rgb, w, h, &cancel).expect("classic_sky should succeed");

    assert_eq!(plane.w, w);
    assert_eq!(plane.h, h);
    assert_eq!(plane.source, MaskSource::Classic);
    assert_eq!(CLASSIC_SKY_IMPL_VERSION, 1);
    assert!(
        plane.confidence >= LOW_CONFIDENCE_THRESHOLD,
        "expected confident sky, got conf={}",
        plane.confidence
    );
    assert!(!plane.low_confidence);

    let iou = binary_iou(&plane, &gt_sky);
    assert!(
        iou >= 0.97,
        "TC-UNIT-SEG-003 requires synthetic sky IoU >= 0.97, got {iou:.4}"
    );

    // Kiểm tra lỗ trời dưới tán cây được phục hồi nhờ liên thông 4-hướng (S = 0,6).
    let hole_total = gt_hole.iter().filter(|&&b| b).count();
    let hole_hit = plane
        .data
        .iter()
        .zip(gt_hole.iter())
        .filter(|&(&v, &is_hole)| is_hole && v >= 128)
        .count();
    assert!(hole_total > 0);
    let hole_recall = hole_hit as f64 / hole_total as f64;
    println!("TC-UNIT-SEG-003: IoU={iou:.4}; hole recall={hole_recall:.4}");
    assert!(
        hole_recall >= 0.85,
        "expected sky hole under canopy recall >= 0.85, got {hole_recall:.4} ({hole_hit}/{hole_total})"
    );
}

// TC-UNIT-SEG-003
#[test]
fn no_sky_indoor_and_flat_scenes_return_empty_low_confidence() {
    let cancel = CancellationToken::new();

    // 1. Ảnh trong nhà không có trời
    let (w, h) = (256, 192);
    let indoor = make_no_sky_indoor(w, h, 0xCAFE_BABE);
    let plane = classic_sky(&indoor, w, h, &cancel).expect("classic_sky indoor");
    assert_eq!(plane.source, MaskSource::Classic);
    assert!(
        plane.data.iter().all(|&v| v == 0),
        "no-sky scene must return empty mask"
    );
    assert_eq!(plane.confidence.to_bits(), 0);
    assert!(plane.low_confidence);

    // 2. Ảnh đồng nhất một màu (không có mẫu trời/đất hợp lệ, §4)
    let flat = vec![180u8; (w as usize) * (h as usize) * 3];
    let plane_flat = classic_sky(&flat, w, h, &cancel).expect("classic_sky flat");
    assert!(
        plane_flat.data.iter().all(|&v| v == 0),
        "uniform image without horizon must return empty mask"
    );
    assert_eq!(plane_flat.confidence.to_bits(), 0);
    assert!(plane_flat.low_confidence);
}

// TC-UNIT-SEG-003, TC-UNIT-SEG-001
#[test]
fn classic_sky_is_bit_identical_across_1_4_8_threads() {
    let (w, h) = (1024, 683);
    let (rgb, _, _) = make_landscape_with_tree_hole(w, h, 0xABCD_EF01, OPEN_BRANCH_END);
    let cancel = CancellationToken::new();

    let run_with_threads = |threads: usize| -> MaskPlane {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("rayon pool");
        pool.install(|| classic_sky(&rgb, w, h, &cancel).expect("classic_sky"))
    };

    let p1 = run_with_threads(1);
    let p4 = run_with_threads(4);
    let p8 = run_with_threads(8);

    assert_eq!(p1.data, p4.data, "1 vs 4 threads must be bit-identical");
    assert_eq!(p1.data, p8.data, "1 vs 8 threads must be bit-identical");
    assert_eq!(
        p1.confidence.to_bits(),
        p4.confidence.to_bits(),
        "confidence 1 vs 4 threads must be bit-identical"
    );
    assert_eq!(
        p1.confidence.to_bits(),
        p8.confidence.to_bits(),
        "confidence 1 vs 8 threads must be bit-identical"
    );
    assert!(
        p1.data.iter().any(|&v| v >= 128),
        "determinism test must exercise non-trivial sky output"
    );
}

// TC-UNIT-SEG-003
#[test]
fn cancellation_and_analysis_image_entrypoint_behave_cleanly() {
    let (w, h) = (2048, 1536);
    let (rgb, gt_sky, _) = make_landscape_with_tree_hole(w, h, 42, OPEN_BRANCH_END);

    // Hủy trước khi chạy
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let err = classic_sky(&rgb, w, h, &cancelled)
        .err()
        .expect("cancelled token must return Err");
    assert!(matches!(err, ParseError::Cancelled));

    // Entrypoint `AnalysisImage`
    let img = AnalysisImage {
        w,
        h,
        rgb8: rgb,
        space: AnalysisSpace {
            width_px_full: w,
            height_px_full: h,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        exposure_gain: 1.0,
        ctx_hash: [0; 32],
    };
    let plane = classic_sky_from_analysis(&img, &CancellationToken::new())
        .expect("classic_sky_from_analysis");
    assert!(
        binary_iou(&plane, &gt_sky) >= 0.97,
        "IoU {}",
        binary_iou(&plane, &gt_sky)
    );
}

// S-M05-1: kiểm chứng sớm với dữ liệu sinh tại chỗ. Ảnh eval thật còn chờ BLK-002.
#[test]
#[ignore = "spike S-M05-1, chạy riêng để báo cáo IoU theo lát cắt"]
fn synthetic_landscape_spike() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .expect("rayon pool");
    let cancel = CancellationToken::new();
    let slices = ["trời xanh", "lỗ kín", "sương", "hoàng hôn", "đêm"];
    let mut all = 0.0;
    for (slice, name) in slices.into_iter().enumerate() {
        let mut sum = 0.0;
        let mut min = 1.0_f64;
        for i in 0..10_u32 {
            let (w, h) = (480 + 16 * i, 320 + 16 * (i % 4));
            let branch_end = if slice == 1 { 0.90 } else { OPEN_BRANCH_END };
            let (mut rgb, sky, _) =
                make_landscape_with_tree_hole(w, h, (10 * slice) as u64 + u64::from(i), branch_end);
            for (px, &is_sky) in rgb.chunks_exact_mut(3).zip(&sky) {
                match slice {
                    2 => px.iter_mut().for_each(|v| *v = *v / 2 + 106),
                    3 if is_sky => px.copy_from_slice(&[px[2], px[1] / 2 + 48, px[0] / 2 + 40]),
                    4 => px.iter_mut().for_each(|v| *v /= 24),
                    _ => (),
                }
            }
            let plane = pool
                .install(|| classic_sky(&rgb, w, h, &cancel))
                .expect("classic_sky spike");
            let iou = binary_iou(&plane, &sky);
            sum += iou;
            min = min.min(iou);
        }
        println!(
            "S-M05-1 tổng hợp, {name} (n=10): IoU TB={:.4}, min={min:.4}",
            sum / 10.0
        );
        all += sum;
    }
    println!("S-M05-1 tổng hợp (n=50): IoU TB={:.4}", all / 50.0);
}
