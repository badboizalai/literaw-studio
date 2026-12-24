//! N04N CPU hoàn chỉnh: `DenoiseResolved`, theo level, `DenoiseBackend` + fallback AI (T-P09-04).
#![allow(
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::many_single_char_names
)]

use literaw_core::nodes::denoise::atrous::{decompose, from_opp, reconstruct, shrink, to_opp};
use literaw_core::nodes::denoise::{
    AiUnavailable, DENOISE_IMPL, DenoiseBackend, DenoiseFallback, DenoiseResolved, NoiseModel,
    run_denoise,
};
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::{Denoise, DenoiseMode};

const N: usize = 64;
const SIDE: u32 = 64;
const WB: [f32; 3] = [2.0, 1.0, 1.5];
const VAR: f32 = 4e-4;

fn noisy() -> Vec<[f32; 3]> {
    let mut s = 1_u32;
    let mut next = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        0.4 + ((s >> 16) as f32 / 65_536.0 - 0.5) * 0.07
    };
    (0..N * N)
        .map(|_| std::array::from_fn(|_| next()))
        .collect()
}

fn model() -> NoiseModel {
    NoiseModel {
        a: [0.0; 3],
        b: [VAR; 3],
        wb: WB,
        valid_bins: [32; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    }
}

fn resolved(luma: i16, chroma: i16, level: u32) -> DenoiseResolved {
    let p = Denoise {
        luma,
        chroma,
        ..Denoise::default()
    };
    DenoiseResolved::from_params(&p, level, model(), None)
}

fn bits(img: &[[f32; 3]]) -> Vec<[u32; 3]> {
    img.iter().map(|p| p.map(f32::to_bits)).collect()
}

fn applied(r: &DenoiseResolved, src: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = src.to_vec();
    r.apply_cpu(&mut out, SIDE, SIDE);
    out
}

/// Backend AI giả: ghi `ai_strength` vào ảnh rồi trả kết quả theo `ok`.
struct FakeAi {
    ok: bool,
}

impl DenoiseBackend for FakeAi {
    fn run(
        &self,
        _resolved: &DenoiseResolved,
        ai_strength: i16,
        img: &mut [[f32; 3]],
        _w: u32,
        _h: u32,
    ) -> Result<(), AiUnavailable> {
        img.fill([f32::from(ai_strength); 3]);
        if self.ok { Ok(()) } else { Err(AiUnavailable) }
    }
}

// TC-INT-DET-002: mode = ai không có model / chạy lỗi ⇒ bit-identical với classic, có cờ fallback.
#[test]
fn ai_fallback_is_bit_identical_to_classic() {
    let src = noisy();
    let r = resolved(50, 50, 0);
    let classic = applied(&r, &src);
    assert_ne!(bits(&classic), bits(&src));

    let run = |mode, ai: Option<&dyn DenoiseBackend>| {
        let mut out = src.clone();
        let flag = run_denoise(mode, ai, &r, 70, &mut out, SIDE, SIDE);
        (flag, out)
    };
    let broken = FakeAi { ok: false };
    for ai in [None, Some(&broken as &dyn DenoiseBackend)] {
        let (flag, out) = run(DenoiseMode::Ai, ai);
        assert_eq!(flag, Some(DenoiseFallback::AiUnavailable));
        assert_eq!(bits(&out), bits(&classic));
    }

    let working = FakeAi { ok: true };
    let (flag, out) = run(DenoiseMode::Classic, Some(&working));
    assert_eq!(flag, None);
    assert_eq!(bits(&out), bits(&classic));

    let (flag, out) = run(DenoiseMode::Ai, Some(&working));
    assert_eq!(flag, None);
    assert!(out.iter().all(|p| *p == [70.0; 3]));
}

#[test]
fn zero_luma_and_chroma_is_skipped() {
    let mut src = noisy();
    src[0] = [f32::NAN, -0.1, 2.0];
    let r = resolved(0, 0, 0);
    assert!(r.is_identity());
    assert_eq!(bits(&applied(&r, &src)), bits(&src));
}

#[test]
fn luma_and_chroma_act_on_their_own_planes() {
    let src = noisy();
    let opp = |img: &[[f32; 3]]| -> Vec<[f32; 3]> { img.iter().map(|&p| to_opp(p, WB)).collect() };
    let before = opp(&src);
    for (luma, chroma, touched) in [(0, 50, [false, true, true]), (50, 0, [true, false, false])] {
        let after = opp(&applied(&resolved(luma, chroma, 0), &src));
        for (c, &t) in touched.iter().enumerate() {
            let max = before
                .iter()
                .zip(&after)
                .map(|(a, b)| (a[c] - b[c]).abs())
                .fold(0.0, f32::max);
            let changed = if t { max > 1e-3 } else { max <= 1e-6 };
            assert!(changed, "luma={luma} chroma={chroma} c={c}: {max}");
        }
    }
}

// REQ-P09-06: mức L dùng σ/2^L, g/h dịch L thang (Y > 4, C > 6 bỏ), η theo thang tại mức,
// J_L = max(1, 4−L) cho Y, max(1, 6−L) cho C.
#[test]
fn level_shifts_thresholds_and_noise() {
    let src = noisy();
    let opp: Vec<[f32; 3]> = src.iter().map(|&p| to_opp(p, WB)).collect();
    let [vr, vg, vb] = WB.map(|d| d * d * VAR);
    let sigma = [
        (vr + vg + vb) / 3.0,
        f32::midpoint(vr, vb),
        (vr + 4.0 * vg + vb) / 6.0,
    ]
    .map(f32::sqrt);
    let eta = [0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102];
    let g = [1.0, 0.8, 0.5, 0.25];
    let h = [1.0, 1.5, 2.0, 2.5, 2.5, 2.5];
    let cases = [
        (0_u32, [4, 6]),
        (1, [3, 5]),
        (2, [2, 4]),
        (3, [1, 3]),
        (4, [1, 2]),
        (5, [1, 1]),
        (6, [1, 1]),
    ];
    for (level, scales) in cases {
        let planes: [Plane; 3] = std::array::from_fn(|c| {
            let p = Plane::from_fn(N, N, |x, y| opp[y * N + x][c]);
            let (mut details, residual) = decompose(&p, scales[c.min(1)]);
            for (j, w) in details.iter_mut().enumerate() {
                let i = j + level as usize;
                let (k, gain, keep) = if c == 0 {
                    (3.0, g.get(i), 0.25)
                } else {
                    (5.0, h.get(i), 0.0)
                };
                let Some(gain) = gain else { continue };
                let t = k * gain * eta[j] * sigma[c] * 0.5_f32.powi(level.cast_signed());
                *w = w.map(|v| shrink(v, t, keep));
            }
            reconstruct(&details, &residual)
        });
        let out = applied(&resolved(100, 100, level), &src);
        for (i, px) in out.iter().enumerate() {
            let want = from_opp(std::array::from_fn(|c| planes[c].data[i]), WB);
            for c in 0..3 {
                assert!((px[c] - want[c]).abs() <= 1e-6, "L={level} px={i} c={c}");
            }
        }
    }
}

#[test]
fn bad_input_does_not_panic() {
    let mut src = noisy();
    src[5] = [f32::NAN, f32::INFINITY, 0.4];
    let mut m = model();
    m.a = [f32::NAN; 3];
    m.wb = [0.0, -1.0, f32::NAN];
    let p = Denoise {
        luma: 50,
        ..Denoise::default()
    };
    let r = DenoiseResolved::from_params(&p, 40, m, None);
    assert!(applied(&r, &src).iter().flatten().all(|v| v.is_finite()));
    // Kích thước không khớp dữ liệu ⇒ giữ nguyên.
    let mut short = vec![[0.5; 3]; 3];
    r.apply_cpu(&mut short, SIDE, SIDE);
    assert_eq!(short, vec![[0.5; 3]; 3]);
}
