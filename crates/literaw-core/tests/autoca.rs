//! T-P10-13 — TCA tự động trên SYN-CA tổng hợp (cạnh đen–trắng, TCA tuyến tính biết trước).
// shortcut: 10 ảnh G4 có viền chưa có trong testdata → chỉ SYN-CA (kèm nhiễu); thêm khi có bộ G4.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
#![allow(clippy::many_single_char_names)]

use literaw_core::optics::TcaModel;
use literaw_core::optics::autoca::{AutoTcaCache, estimate_tca, resolve_tca};
use literaw_core::pyramid::LinearImage;

const W: u32 = 900;
const H: u32 = 600;

/// Bàn cờ xoay, cạnh mềm ~1,5 px; `k` phóng kênh quanh tâm ảnh.
fn scene(x: f64, y: f64, k: f64) -> f64 {
    let (dx, dy) = ((x - f64::from(W) / 2.0) / k, (y - f64::from(H) / 2.0) / k);
    let (s, c) = 0.3_f64.sin_cos();
    let f = std::f64::consts::PI / 37.0;
    let a = ((c * dx + s * dy) * f).sin() / f;
    let b = ((c * dy - s * dx) * f).sin() / f;
    0.45 + 0.4 * a.tanh() * b.tanh()
}

fn syn_ca(k_r: f64, k_b: f64, noise: f64) -> LinearImage {
    let mut seed = 0x1234_5678_u64;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    let data = (0..H)
        .flat_map(|y| (0..W).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .map(|(x, y)| {
            let [r, g, b] = [k_r, 1.0, k_b].map(|k| (scene(x, y, k) + noise * rnd()) as f32);
            [r, g, b, 1.0]
        })
        .collect();
    LinearImage { w: W, h: H, data }
}

/// Tổng |kênh − G| sau khi khử bằng `k_est` — tỉ lệ với bề rộng viền.
fn fringe(k_true: f64, k_est: f64) -> f64 {
    let mut sum = 0.0;
    for y in 0..H {
        for x in 0..W {
            let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            sum += (scene(x, y, k_true / k_est) - scene(x, y, 1.0)).abs();
        }
    }
    sum
}

// TC-GOLD-OPT-001
#[test]
fn tc_gold_opt_001_syn_ca_recovers_k_and_removes_fringe() {
    for (k_r, k_b, noise) in [
        (1.0008, 0.9992, 0.0),
        (0.9992, 1.0008, 0.0),
        (1.00043, 0.99917, 0.02),
        (1.0, 1.0, 0.02),
    ] {
        let TcaModel::Linear { k_r: er, k_b: eb } =
            estimate_tca(&syn_ca(k_r, k_b, noise), [1.0; 3])
        else {
            panic!("expected linear model");
        };
        for (k, e) in [(k_r, er), (k_b, eb)] {
            assert!((e - k).abs() <= 1e-4, "k {k} est {e} noise {noise}");
            if (k - 1.0).abs() > 1e-6 {
                assert!(fringe(k, e) <= 0.3 * fringe(k, 1.0), "k {k} est {e}");
            }
        }
    }
}

// TC-GOLD-OPT-001: pixel clip bị loại, ảnh phẳng hoặc quá nhỏ không sinh hiệu chỉnh.
#[test]
fn tc_gold_opt_001_clipped_or_flat_gives_identity() {
    let identity = TcaModel::Linear { k_r: 1.0, k_b: 1.0 };
    let img = syn_ca(1.0008, 0.9992, 0.0);
    assert_eq!(estimate_tca(&img, [0.0; 3]), identity);
    let flat = LinearImage {
        w: W,
        h: H,
        data: vec![[0.5; 4]; (W * H) as usize],
    };
    assert_eq!(estimate_tca(&flat, [1.0; 3]), identity);
    let tiny = LinearImage {
        w: 3,
        h: 3,
        data: vec![[0.5; 4]; 9],
    };
    assert_eq!(estimate_tca(&tiny, [1.0; 3]), identity);
}

// TC-GOLD-OPT-001: ưu tiên profile, `lens.ca = false` tắt, cache theo ảnh.
#[test]
fn tc_gold_opt_001_profile_first_and_cached() {
    let profile = TcaModel::Linear {
        k_r: 1.001,
        k_b: 0.999,
    };
    let auto = TcaModel::Linear {
        k_r: 1.0005,
        k_b: 1.0,
    };
    let never = || -> TcaModel { panic!("auto must not run") };
    assert_eq!(resolve_tca(&profile, true, never), profile);
    assert_eq!(resolve_tca(&profile, false, never), TcaModel::None);
    assert_eq!(resolve_tca(&TcaModel::None, false, never), TcaModel::None);
    assert_eq!(resolve_tca(&TcaModel::None, true, || auto.clone()), auto);

    let mut cache = AutoTcaCache::default();
    assert_eq!(cache.get_or_estimate([1; 32], || auto.clone()), &auto);
    assert_eq!(cache.get_or_estimate([1; 32], never), &auto);
    assert_eq!(cache.get_or_estimate([2; 32], || profile.clone()), &profile);
}
