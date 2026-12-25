// TC-UNIT-PARSE-006: Skin cổ điển (Mahalanobis Oklab theo mẫu landmark), YCbCr dự phòng (< 200 mẫu,
// conf ≤ 0,5), và cấp Reduced (Segmenter × classic → face/body skin) theo SPEC-M04 T-M04-05.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use literaw_ai::{
    face::{LANDMARK_COUNT, Point3N, RectN},
    parsing::{
        ClassicSkinModel, LOW_CONFIDENCE_THRESHOLD, ParseError, PersonSegmenter,
        upsample_prob_bilinear,
    },
};
use literaw_core::analysis::parsing::{
    DET_SIGMA_LOW_CONFIDENCE, MIN_SKIN_SAMPLES, OklabClassicSkin, YCBCR_MAX_CONFIDENCE,
    estimate_classic_skin, is_low_confidence, reduced_skin_probs, sample_skin_patches,
    srgb8_image_to_oklab, srgb8_to_oklab, ycbcr_skin_prob_in_bbox,
};
use tokio_util::sync::CancellationToken;

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");

/// Bảng 10 tông da Monk Skin Tone (CC BY 4.0) dạng sRGB8 tham chiếu cho test công bằng tổng hợp.
const MONK_SRGB8: [[u8; 3]; 10] = [
    [0xF6, 0xED, 0xE4], // Monk 1
    [0xF3, 0xE7, 0xDB], // Monk 2
    [0xF7, 0xEA, 0xD0], // Monk 3
    [0xEA, 0xDA, 0xBA], // Monk 4
    [0xD7, 0xBD, 0x96], // Monk 5
    [0xA0, 0x7E, 0x56], // Monk 6
    [0x82, 0x5C, 0x43], // Monk 7
    [0x60, 0x41, 0x34], // Monk 8
    [0x3A, 0x31, 0x2A], // Monk 9
    [0x29, 0x24, 0x20], // Monk 10
];

/// Bộ sinh số ngẫu nhiên xác định (LCG) + Box-Muller cho dữ liệu tổng hợp Gauss.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        // Tránh 0 chính xác cho ln(u)
        let v = ((self.0 >> 11) as f64 + 0.5) / ((1u64 << 53) as f64);
        v.clamp(1e-12, 1.0 - 1e-12)
    }

    fn normal(&mut self) -> (f64, f64) {
        let u1 = self.next_f64();
        let u2 = self.next_f64();
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * std::f64::consts::PI * u2;
        (r * theta.cos(), r * theta.sin())
    }
}

/// Dựng 478 landmark chuẩn hóa trong khung O từ canonical face model.
fn canonical_landmarks_norm() -> Box<[Point3N; LANDMARK_COUNT]> {
    let verts: Vec<[f32; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l
                .split_whitespace()
                .map(|s| s.parse::<f32>().expect("obj float"));
            let x = n.next().expect("x");
            let y = -n.next().expect("y");
            let z = n.next().expect("z");
            [x, y, z]
        })
        .collect();
    assert_eq!(verts.len(), 468);

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in &verts {
        min_x = min_x.min(v[0]);
        max_x = max_x.max(v[0]);
        min_y = min_y.min(v[1]);
        max_y = max_y.max(v[1]);
    }
    let span = (max_x - min_x).max(max_y - min_y);
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);
    let scale = 0.45 / span;

    let mut pts = vec![
        Point3N {
            x: 0.0,
            y: 0.0,
            z: 0.0
        };
        LANDMARK_COUNT
    ];
    for (i, v) in verts.iter().enumerate() {
        pts[i] = Point3N {
            x: 0.5 + (v[0] - cx) * scale,
            y: 0.5 + (v[1] - cy) * scale,
            z: v[2] * scale,
        };
    }
    pts.into_boxed_slice()
        .try_into()
        .ok()
        .expect("478 landmarks")
}

// TC-UNIT-PARSE-006
#[test]
fn fit_recovers_known_gaussian_and_prob_matches_mahalanobis() {
    let mut rng = Rng::new(0x5EED_0405);
    let mu_true = [0.065_f64, 0.055_f64];
    // Cholesky factor L sao cho Σ = L · Lᵀ = [[1.6e-4, 4.8e-5], [4.8e-5, 1.0e-4]]
    let l00 = 0.012_649_111_f64; // sqrt(1.6e-4)
    let l10 = 4.8e-5 / l00;
    let l11 = (1.0e-4 - l10 * l10).sqrt();

    let mut samples = Vec::with_capacity(2400);
    // 2000 mẫu chuẩn quanh L ∈ [0.55, 0.75]
    for _ in 0..2000 {
        let (z0, z1) = rng.normal();
        let l = 0.55 + 0.20 * rng.next_f64();
        let a = mu_true[0] + l00 * z0;
        let b = mu_true[1] + l10 * z0 + l11 * z1;
        samples.push([l as f32, a as f32, b as f32]);
    }
    // Thêm 200 mẫu ngoại lai quá sáng (bóng dầu specular) và 200 mẫu quá tối (bóng đổ)
    // với sắc độ lệch hẳn — bước loại 10% hai đầu theo L phải loại sạch chúng.
    for _ in 0..200 {
        samples.push([0.99, -0.20, -0.20]);
        samples.push([0.02, 0.25, -0.25]);
    }

    let classic = OklabClassicSkin::default();
    let model = classic.fit(&samples).expect("đủ mẫu để fit");

    assert!(!model.from_fixed_ycbcr);
    assert!((model.k - 2.5).abs() < 1e-6);
    assert!(
        !is_low_confidence(&model),
        "da bình thường không được low_confidence"
    );

    assert!(
        (f64::from(model.mu_ab[0]) - mu_true[0]).abs() < 2e-3,
        "mu_a lệch: {} vs {}",
        model.mu_ab[0],
        mu_true[0]
    );
    assert!(
        (f64::from(model.mu_ab[1]) - mu_true[1]).abs() < 2e-3,
        "mu_b lệch: {} vs {}",
        model.mu_ab[1],
        mu_true[1]
    );
    // Σ gồm λ = 1e-5 trên đường chéo
    assert!((f64::from(model.sigma_ab[0][0]) - (1.6e-4 + 1e-5)).abs() < 3e-5);
    assert!((f64::from(model.sigma_ab[0][1]) - 4.8e-5).abs() < 3e-5);
    assert!((f64::from(model.sigma_ab[1][0]) - 4.8e-5).abs() < 3e-5);
    assert!((f64::from(model.sigma_ab[1][1]) - (1.0e-4 + 1e-5)).abs() < 3e-5);

    // Kiểm tra công thức Mahalanobis mềm tại các khoảng cách d = 0, 1, 2, 4 σ
    let l_mid = 0.5 * (model.l_lo + model.l_hi);
    let sigma_a = model.sigma_ab[0][0].sqrt();
    let queries = [
        [l_mid, model.mu_ab[0], model.mu_ab[1]],
        [l_mid, model.mu_ab[0] + sigma_a, model.mu_ab[1]],
        [l_mid, model.mu_ab[0] + 2.5 * sigma_a, model.mu_ab[1]],
        [l_mid, model.mu_ab[0] + 6.0 * sigma_a, model.mu_ab[1]],
        // Ngoài khoảng L
        [model.l_lo - 0.10, model.mu_ab[0], model.mu_ab[1]],
        [model.l_hi + 0.10, model.mu_ab[0], model.mu_ab[1]],
    ];
    let probs = classic.prob(&model, &queries);
    assert!((probs[0] - 1.0).abs() < 1e-5, "tại μ xác suất phải = 1");
    assert!(probs[0] > probs[1] && probs[1] > probs[2] && probs[2] > probs[3]);
    assert!(probs[3] < 0.1, "xa 6σ xác suất phải rất nhỏ: {}", probs[3]);
    assert!(probs[4] < 1e-5, "dưới L_lo - 0.05 phải = 0");
    assert!(probs[5] < 1e-5, "trên L_hi + 0.05 phải = 0");
}

// TC-UNIT-PARSE-006
#[test]
fn monk_1_to_10_synthetic_skin_recall_ge_95_percent() {
    let landmarks = canonical_landmarks_norm();
    let (w, h) = (384u32, 384u32);
    let classic = OklabClassicSkin::default();

    for (idx, &base_rgb) in MONK_SRGB8.iter().enumerate() {
        let mut rng = Rng::new(0x1000 + idx as u64);
        let base_lab = srgb8_to_oklab(base_rgb);

        // Vẽ ảnh tổng hợp 256×256: nền xanh dương đậm (không phải da), vùng mặt ellipse ở giữa có
        // tông da Monk (idx + 1) kèm nhiễu chiếu sáng tự nhiên.
        let mut rgb8 = vec![0u8; (w * h * 3) as usize];
        let mut is_skin_gt = vec![false; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let nx = (x as f32 + 0.5) / w as f32;
                let ny = (y as f32 + 0.5) / h as f32;
                let dx = (nx - 0.5) / 0.22;
                let dy = (ny - 0.5) / 0.28;
                let i = (y * w + x) as usize;
                let px = if dx * dx + dy * dy <= 1.0 {
                    is_skin_gt[i] = true;
                    let (n0, n1) = rng.normal();
                    let jitter = |c: u8, d: f64| -> u8 {
                        (f64::from(c) + d).clamp(0.0, 255.0).round() as u8
                    };
                    // Biến thiên ánh sáng nhẹ ±5 cấp sRGB8
                    [
                        jitter(base_rgb[0], n0 * 4.0),
                        jitter(base_rgb[1], n0 * 3.5 + n1 * 1.5),
                        jitter(base_rgb[2], n0 * 3.0 - n1 * 1.5),
                    ]
                } else {
                    // Nền xanh dương / xám đậm khác hẳn da
                    [20, 60, 140]
                };
                rgb8[3 * i..3 * i + 3].copy_from_slice(&px);
            }
        }

        let oklab = srgb8_image_to_oklab(&rgb8);
        let patch_samples = sample_skin_patches(&oklab, w, h, &landmarks);
        assert!(
            patch_samples.len() >= MIN_SKIN_SAMPLES,
            "Monk {}: patch mẫu quá ít ({})",
            idx + 1,
            patch_samples.len()
        );

        let model = classic.fit(&patch_samples).expect("Monk fit");
        assert!(
            !is_low_confidence(&model),
            "Monk {} chiếu sáng chuẩn không được low_confidence",
            idx + 1
        );
        assert!(
            (model.mu_ab[0] - base_lab[1]).abs() < 0.02
                && (model.mu_ab[1] - base_lab[2]).abs() < 0.02
        );

        let prob = classic.prob(&model, &oklab);
        let mut tp = 0usize;
        let mut total_skin = 0usize;
        let mut fp = 0usize;
        let mut total_bg = 0usize;
        for (&p, &gt) in prob.iter().zip(is_skin_gt.iter()) {
            if gt {
                total_skin += 1;
                if p >= 0.5 {
                    tp += 1;
                }
            } else {
                total_bg += 1;
                if p >= 0.5 {
                    fp += 1;
                }
            }
        }
        let recall = tp as f64 / total_skin as f64;
        let fpr = fp as f64 / total_bg as f64;
        assert!(
            recall >= 0.95,
            "Monk {} recall quá thấp: {:.4} (< 0.95)",
            idx + 1,
            recall
        );
        assert!(
            fpr < 0.02,
            "Monk {} false positive trên nền quá cao: {:.4}",
            idx + 1,
            fpr
        );
    }
}

// TC-UNIT-PARSE-006 (DoD: không ngưỡng màu cố định ngoài nhánh YCbCr dự phòng)
#[test]
fn oklab_mahalanobis_has_no_fixed_color_thresholds() {
    // Tông màu hoàn toàn ngoài dải da chuẩn (xanh lục đậm) — nếu có ngưỡng màu cố định thì sẽ bị
    // loại bỏ; mô hình Mahalanobis phải thích nghi thuần túy theo mẫu.
    let mut rng = Rng::new(0xA11E_0001);
    let center = [0.62_f32, -0.14_f32, 0.10_f32];
    let samples: Vec<[f32; 3]> = (0..400)
        .map(|_| {
            let (z0, z1) = rng.normal();
            [
                center[0] + (z0 * 0.02) as f32,
                center[1] + (z0 * 0.006) as f32,
                center[2] + (z1 * 0.006) as f32,
            ]
        })
        .collect();
    let classic = OklabClassicSkin::default();
    let model = classic.fit(&samples).expect("fit mẫu xanh lục");
    let p = classic.prob(&model, &[center, [0.62, 0.08, 0.08]]);
    assert!(p[0] > 0.99, "phải thích nghi theo μ của mẫu: {}", p[0]);
    assert!(p[1] < 0.01, "màu khác mẫu phải có xác suất thấp: {}", p[1]);
}

// TC-UNIT-PARSE-006
#[test]
fn neon_cast_marks_low_confidence() {
    let mut rng = Rng::new(0xAE0A_C457);
    let mut samples = Vec::with_capacity(600);
    // Đèn neon hai màu mạnh: nửa mẫu bị ám tím-đỏ (magenta), nửa bị ám xanh lam (cyan).
    for _ in 0..300 {
        let (z0, z1) = rng.normal();
        samples.push([
            0.60 + (z0 * 0.03) as f32,
            0.18 + (z0 * 0.02) as f32,
            -0.08 + (z1 * 0.02) as f32,
        ]);
    }
    for _ in 0..300 {
        let (z0, z1) = rng.normal();
        samples.push([
            0.58 + (z0 * 0.03) as f32,
            -0.10 + (z0 * 0.02) as f32,
            0.09 + (z1 * 0.02) as f32,
        ]);
    }

    let classic = OklabClassicSkin::default();
    let model = classic.fit(&samples).expect("neon vẫn fit được");
    let det =
        model.sigma_ab[0][0] * model.sigma_ab[1][1] - model.sigma_ab[0][1] * model.sigma_ab[1][0];
    assert!(
        det > DET_SIGMA_LOW_CONFIDENCE,
        "det(Σ) neon phải vượt ngưỡng: {det:e} <= {DET_SIGMA_LOW_CONFIDENCE:e}"
    );
    assert!(
        is_low_confidence(&model),
        "neon cast phải bật low_confidence"
    );

    // Kiểm tra qua hàm mức cao estimate_classic_skin: confidence < 0.6 và low_confidence = true.
    let (w, h) = (16u32, 16u32);
    let rgb8 = vec![180u8; (w * h * 3) as usize];
    let oklab = srgb8_image_to_oklab(&rgb8);
    let bbox = RectN {
        x: 0.1,
        y: 0.1,
        w: 0.8,
        h: 0.8,
    };
    let est = estimate_classic_skin(&rgb8, &oklab, w, h, &samples, bbox, None);
    assert!(est.low_confidence);
    assert!(est.confidence < LOW_CONFIDENCE_THRESHOLD);
    assert!(!est.model.from_fixed_ycbcr);
}

// TC-UNIT-PARSE-006
#[test]
fn ycbcr_fallback_only_below_200_samples_and_caps_confidence() {
    let classic = OklabClassicSkin::default();
    let too_few = vec![[0.65_f32, 0.05, 0.05]; MIN_SKIN_SAMPLES - 1];
    assert!(classic.fit(&too_few).is_none());
    let just_enough = vec![[0.65_f32, 0.05, 0.05]; MIN_SKIN_SAMPLES];
    assert!(classic.fit(&just_enough).is_some());

    // Ảnh 64×64: toàn bộ mang màu da (Monk 4), trừ góc trên-trái màu xanh dương.
    // Hộp mặt chỉ nằm ở giữa [0.25..0.75]².
    let (w, h) = (64u32, 64u32);
    let mut rgb8 = vec![0u8; (w * h * 3) as usize];
    let skin_px = MONK_SRGB8[3];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let px = if x < 32 && y < 32 {
                [20, 40, 220] // không phải da
            } else {
                skin_px
            };
            rgb8[3 * i..3 * i + 3].copy_from_slice(&px);
        }
    }
    let oklab = srgb8_image_to_oklab(&rgb8);
    let bbox = RectN {
        x: 0.25,
        y: 0.25,
        w: 0.50,
        h: 0.50,
    };

    let est = estimate_classic_skin(&rgb8, &oklab, w, h, &too_few, bbox, None);
    assert!(est.model.from_fixed_ycbcr);
    assert!(est.confidence <= YCBCR_MAX_CONFIDENCE);
    assert!(est.low_confidence);

    // Ngoài hộp mặt phải = 0 ngay cả khi pixel mang màu da.
    let outside_skin = (60 * w + 60) as usize;
    assert!(est.prob[outside_skin] <= f32::EPSILON);
    // Trong hộp mặt, pixel xanh dương phải = 0.
    let inside_blue = (20 * w + 20) as usize;
    assert!(est.prob[inside_blue] <= f32::EPSILON);
    // Trong hộp mặt, pixel màu da phải = 1.
    let inside_skin = (40 * w + 40) as usize;
    assert!(est.prob[inside_skin] > 0.9);

    // Hàm YCbCr trực tiếp khớp với kết quả fallback.
    let direct = ycbcr_skin_prob_in_bbox(&rgb8, w, h, bbox);
    assert_eq!(direct, est.prob);
}

struct MockSegmenter;

impl PersonSegmenter for MockSegmenter {
    fn model_id(&self) -> &'static str {
        "mock-selfie-segmenter"
    }

    fn infer(
        &self,
        _rgb8: &[u8],
        _w: u32,
        _h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        // Người nằm ở nửa giữa theo x ∈ [0.25, 0.75], y ∈ [0.1, 0.95]
        let mut out = vec![0.0f32; 256 * 256];
        for y in 0..256u32 {
            for x in 0..256u32 {
                let nx = (x as f32 + 0.5) / 256.0;
                let ny = (y as f32 + 0.5) / 256.0;
                if (0.25..=0.75).contains(&nx) && (0.10..=0.95).contains(&ny) {
                    out[(y * 256 + x) as usize] = 1.0;
                }
            }
        }
        Ok(out)
    }
}

// TC-UNIT-PARSE-006 (cấp Reduced: Segmenter × classic → face/body skin)
#[test]
fn reduced_tier_combines_segmenter_and_classic_skin() {
    let (w, h) = (128u32, 128u32);
    let skin_px = MONK_SRGB8[4];
    let clothes_px = [30u8, 45, 95];

    // Ảnh 128×128: tường nền cũng có màu da (bẫy classic thuần), người ở giữa [0.25..0.75] gồm
    // đầu/cổ màu da (y < 0.6) và áo màu xanh (y >= 0.6).
    let mut rgb8 = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w as f32;
            let ny = (y as f32 + 0.5) / h as f32;
            let on_person = (0.25..=0.75).contains(&nx) && (0.10..=0.95).contains(&ny);
            let px = if on_person && ny >= 0.60 {
                clothes_px
            } else {
                skin_px
            };
            let i = (y * w + x) as usize;
            rgb8[3 * i..3 * i + 3].copy_from_slice(&px);
        }
    }

    let oklab = srgb8_image_to_oklab(&rgb8);
    let skin_lab = srgb8_to_oklab(skin_px);
    let samples = vec![skin_lab; 300];
    let classic = OklabClassicSkin::default();
    let model = classic.fit(&samples).expect("fit");
    let classic_prob = classic.prob(&model, &oklab);

    let cancel = CancellationToken::new();
    let person_256 = MockSegmenter
        .infer(&rgb8, w, h, &cancel)
        .expect("mock segmenter");
    let reduced = reduced_skin_probs(&person_256, &classic_prob, w, h).expect("reduced combine");

    // 1. Tường màu da ở góc trái (ngoài người): Segmenter triệt tiêu → ~0
    let bg_wall = (40 * w + 10) as usize;
    assert!(reduced.person[bg_wall] < 0.05);
    assert!(reduced.skin[bg_wall] < 0.05);

    // 2. Áo trên người (trong Segmenter nhưng không phải da): classic triệt tiêu → ~0
    let on_clothes = (100 * w + 64) as usize;
    assert!(reduced.person[on_clothes] > 0.95);
    assert!(reduced.skin[on_clothes] < 0.05);

    // 3. Da mặt/cổ trên người: cả hai đều cao → > 0.95
    let on_skin = (40 * w + 64) as usize;
    assert!(reduced.person[on_skin] > 0.95);
    assert!(reduced.skin[on_skin] > 0.95);

    // Kiểm tra hủy trên Segmenter
    cancel.cancel();
    assert!(matches!(
        MockSegmenter.infer(&rgb8, w, h, &cancel),
        Err(ParseError::Cancelled)
    ));

    // Kiểm tra upsample_prob_bilinear giữ hằng số
    let flat = vec![0.42f32; 16];
    let up = upsample_prob_bilinear(&flat, 4, 4, 10, 8);
    assert_eq!(up.len(), 80);
    assert!(up.iter().all(|&v| (v - 0.42).abs() < 1e-6));
}
