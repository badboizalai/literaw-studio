//! SPEC-M04 T-M04-02 — joint bilateral nhiều plane chung trọng số và đường tính lưới 1/4 (plan §2.6).
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)] // tests only
use literaw_core::mask::refine::{
    EdgeAwareSmoother, JointBilateral, joint_bilateral_multi, joint_bilateral_quarter,
};

const SKIN: [f32; 3] = [0.72, 0.05, 0.05];
/// Cách `SKIN` ~2σ_r: biên guide yếu, bộ lọc không tách hoàn toàn.
const WEAK_BACKDROP: [f32; 3] = [0.66, 0.03, 0.0];
const BACKDROP: [f32; 3] = [0.45, -0.02, -0.06];

/// Nhiễu [0,1) xác định theo toạ độ.
fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

fn grid<T>(w: usize, h: usize, f: impl Fn(usize, usize) -> T) -> Vec<T> {
    (0..w * h).map(|i| f(i % w, i / w)).collect()
}

/// Guide có vân mượt + nhiễu cỡ σ_r để trọng số màu trải khắp (0, 1].
fn textured(w: usize, h: usize) -> Vec<[f32; 3]> {
    grid(w, h, |x, y| {
        let s = 0.08 * ((x * 5 + y * 3) as f32 * 0.07).sin();
        [
            0.5 + s + 0.05 * noise(x, y, 1),
            0.5 * s + 0.03 * noise(x, y, 2),
            0.03 * noise(x, y, 3) - s,
        ]
    })
}

fn multi(planes: &mut [Vec<f32>], guide: &[[f32; 3]], w: usize, h: usize, sigma: f32) {
    let mut refs: Vec<&mut [f32]> = planes.iter_mut().map(Vec::as_mut_slice).collect();
    joint_bilateral_multi(&mut refs, guide, w as u32, h as u32, sigma);
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

// TC-UNIT-PARSE-004: từng plane = `JointBilateral::smooth` ≤ 1e-6, kể cả ảnh nhỏ hơn nhân
#[test]
fn each_plane_matches_single_plane_reference() {
    for (w, h) in [(97usize, 61usize), (5, 3), (1, 40)] {
        let guide = textured(w, h);
        let src: Vec<Vec<f32>> = (10..13)
            .map(|s| grid(w, h, |x, y| noise(x, y, s)))
            .collect();
        for o_long in [50u32, 375, 1000, 4000] {
            let jb = JointBilateral::at_level(o_long, 0);
            let mut got = src.clone();
            let sigma = JointBilateral::SIGMA_S * o_long as f32;
            multi(&mut got, &guide, w, h, sigma);
            for (got, src) in got.iter().zip(&src) {
                let mut want = src.clone();
                jb.smooth(&mut want, &guide, w as u32, h as u32, 1.0);
                let d = max_diff(got, &want);
                assert!(d <= 1e-6, "{w}x{h} sigma={sigma}: {d}");
            }
        }
    }
}

// TC-UNIT-PARSE-004: guide hằng ⇒ Gauss thường (tách được, chuẩn hóa trên phần nhân nằm trong ảnh)
#[test]
fn constant_guide_is_plain_gaussian() {
    let (w, h, sigma, r) = (80usize, 50usize, 3.0f32, 6usize);
    let src = grid(w, h, |x, y| noise(x, y, 7));
    let conv = |c: usize, n: usize, f: &dyn Fn(usize) -> f32| -> f32 {
        let (mut sum, mut norm) = (0.0, 0.0);
        for i in c.saturating_sub(r)..=(c + r).min(n - 1) {
            let k = (-0.5 * (i.abs_diff(c) as f32 / sigma).powi(2)).exp();
            sum += k * f(i);
            norm += k;
        }
        sum / norm
    };
    let tmp = grid(w, h, |x, y| conv(x, w, &|i| src[y * w + i]));
    let want = grid(w, h, |x, y| conv(y, h, &|i| tmp[i * w + x]));
    let mut got = [src];
    multi(&mut got, &vec![SKIN; w * h], w, h, sigma);
    let d = max_diff(&got[0], &want);
    assert!(d <= 2e-6, "{d}");
}

// TC-UNIT-PARSE-004: mask hằng giữ nguyên ở cả hai đường, kích thước không chia hết cho 4
#[test]
fn constant_mask_is_unchanged() {
    let (w, h) = (75usize, 46usize);
    let guide = textured(w, h);
    for v in [0.0f32, 0.3, 1.0] {
        let want = vec![v; w * h];
        let mut full = [want.clone(), want.clone()];
        multi(&mut full, &guide, w, h, 4.0);
        let (mut a, mut b) = (want.clone(), want.clone());
        joint_bilateral_quarter(
            &mut [(&mut a, 32.0), (&mut b, 3.0)],
            &guide,
            w as u32,
            h as u32,
        );
        for got in full.iter().chain([&a, &b]) {
            assert!(max_diff(got, &want) <= 1e-6, "v={v}");
        }
    }
}

// TC-UNIT-PARSE-004: tile + halo `⌈2σ_s⌉` = toàn khung, bit-identical
#[test]
fn tile_with_halo_matches_full_frame() {
    let (w, h, sigma, halo) = (220usize, 150usize, 3.7f32, 8usize);
    let (x0, y0, n) = (90usize, 53usize, 41usize);
    let guide = textured(w, h);
    let mut full = [
        grid(w, h, |x, y| noise(x, y, 20)),
        grid(w, h, |x, y| noise(x, y, 21)),
    ];
    let side = n + 2 * halo;
    let at = |x: usize, y: usize| (y0 - halo + y) * w + x0 - halo + x;
    let mut tile = full
        .each_ref()
        .map(|p| grid(side, side, |x, y| p[at(x, y)]));
    let tile_guide = grid(side, side, |x, y| guide[at(x, y)]);
    multi(&mut full, &guide, w, h, sigma);
    multi(&mut tile, &tile_guide, side, side, sigma);
    for (full, tile) in full.iter().zip(&tile) {
        for y in halo..halo + n {
            for x in halo..halo + n {
                assert_eq!(full[at(x, y)].to_bits(), tile[y * side + x].to_bits());
            }
        }
    }
}

fn iou(a: &[f32], truth: &[f32]) -> f32 {
    let count = |f: &dyn Fn(bool, bool) -> bool| {
        let hit = a
            .iter()
            .zip(truth)
            .filter(|(a, t)| f(**a >= 0.5, **t >= 0.5));
        hit.count() as f32
    };
    count(&|a, t| a && t) / count(&|a, t| a || t)
}

// TC-UNIT-PARSE-004: lưới 1/4 so với tính đầy đủ, ΔIoU ≤ 0,005 so với biên thật của guide.
// Mask vào thô như model 256²: biên lệch vài px và dốc mềm. Mặt rộng `fw` px, r = 0,02·fw (plan §2.6).
// Ở sàn r = 4, bước nâng (σ_s = 1 px lưới = 4 px mask) lọc mạnh hơn bản đầy đủ (σ_s = 2 px) nên IoU
// cao hơn quá 0,005: chỉ đòi không kém hơn (verification.md §8).
#[test]
fn quarter_grid_matches_full_resolution() {
    let cases = [(200usize, 4.0f32), (400, 8.0)]
        .into_iter()
        .flat_map(|c| [(c, WEAK_BACKDROP), (c, BACKDROP)]);
    for ((fw, r), backdrop) in cases {
        let side = fw + 60;
        // khoảng cách có dấu tới biên lượn sóng quanh tâm, > 0 ở trong
        let depth = |x: usize, y: usize, wave: f32| {
            let c = side as f32 / 2.0;
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            fw as f32 / 2.0 + wave * (7.0 * dy.atan2(dx)).sin() - dx.hypot(dy)
        };
        let inside = |x, y| depth(x, y, 6.0) > 0.0;
        let truth = grid(side, side, |x, y| f32::from(u8::from(inside(x, y))));
        let guide = grid(side, side, |x, y| {
            let base = if inside(x, y) { SKIN } else { backdrop };
            std::array::from_fn(|c| base[c] + 0.06 * (noise(x, y, 30 + c as u32) - 0.5))
        });
        let coarse = grid(side, side, |x, y| {
            (0.5 + depth(x, y, 3.0) / 16.0).clamp(0.0, 1.0)
        });
        let (mut quarter, mut full) = (coarse.clone(), [coarse.clone()]);
        let n = side as u32;
        joint_bilateral_quarter(&mut [(&mut quarter, r)], &guide, n, n);
        multi(&mut full, &guide, side, side, r / 2.0);
        let [before, q, f] = [&coarse, &quarter, &full[0]].map(|p| iou(p, &truth));
        assert!(f - q <= 0.005, "fw={fw}: 1/4 {q} vs full {f}");
        assert!(r < 8.0 || q - f <= 0.005, "fw={fw}: 1/4 {q} vs full {f}");
        assert!(q > before, "fw={fw}: {q} <= {before}");
        assert!(quarter.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}

// TC-UNIT-PARSE-004: plane khác `r` trong một lần gọi = gọi riêng từng plane, lệch ≤ 1/2 bước R8
// (khối phẳng ở plane này vẫn được lọc khi plane kia có biên)
#[test]
fn quarter_grid_planes_are_independent() {
    let (w, h) = (203usize, 118usize);
    let guide = textured(w, h);
    let edge = |at: f32| grid(w, h, |x, _| ((x as f32 - at) / 12.0).clamp(0.0, 1.0));
    let src = [
        (edge(40.0), 32.0f32),
        (edge(150.0), 24.0),
        (edge(90.0), 32.0),
    ];
    let run = |planes: &mut [(&mut [f32], f32)]| {
        joint_bilateral_quarter(planes, &guide, w as u32, h as u32);
    };
    let mut all = src.clone();
    let mut refs: Vec<_> = all
        .iter_mut()
        .map(|(p, r)| (p.as_mut_slice(), *r))
        .collect();
    run(&mut refs);
    for ((got, _), (mut want, r)) in all.iter().zip(src) {
        run(&mut [(&mut want, r)]);
        let d = max_diff(got, &want);
        assert!(d <= 0.5 / 255.0, "r={r}: {d}");
    }
}
