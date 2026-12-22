//! SPEC-P05 T-P05-05 — WB resolve: temp/tint ↔ multipliers, as-shot, lerp mired.
#![allow(
    clippy::unwrap_used,
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use std::sync::{Arc, Mutex};

use literaw_color::cct::xy_from_cct_duv;
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::primaries::{D65_XY, Mat3};
use literaw_core::nodes::wb::{
    WbResolved, WbSource, lerp_temp_mired, multipliers_from_temp_tint, resolve,
    temp_tint_from_multipliers,
};
use literaw_core::params::{Wb, WbMode};
use proptest::prelude::*;
use tracing_subscriber::layer::{Context, SubscriberExt};

/// Camera ảo: ma trận XYZ → camera có crosstalk, scale từng hàng để neutral 5500 K/Duv 0 = (1,1,1).
fn camera() -> CameraColorModel {
    let base: Mat3 = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let w = xy_from_cct_duv(5500.0, 0.0).to_xyz().unwrap();
    let cm = base.map(|r| {
        let n = r[0] * w[0] + r[1] * w[1] + r[2] * w[2];
        r.map(|v| v / n)
    });
    CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm)).unwrap()
}

fn assert_rel(a: [f32; 3], b: [f32; 3], tol: f32) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= tol * y.abs(), "{a:?} != {b:?}");
    }
}

// TC-UNIT-COLOR-001: 5500 K / tint 0 trên camera D55 ⇒ identity ± 1e-4
#[test]
fn tc_unit_color_001_identity() {
    let m = multipliers_from_temp_tint(&camera(), 5500.0, 0.0);
    assert_rel(m, [1.0; 3], 1e-4);
}

// TC-UNIT-COLOR-002: temp tăng 2000 → 50000 K ⇒ m_B/m_R giảm đơn điệu; tint > 0 = magenta
#[test]
fn tc_unit_color_002_monotonic() {
    let cam = camera();
    let mut prev = f32::INFINITY;
    for t in (2000..=50000).step_by(50) {
        let m = multipliers_from_temp_tint(&cam, f64::from(t), 0.0);
        assert!(m[2] / m[0] < prev, "T = {t}");
        prev = m[2] / m[0];
    }
    // tint dương bù về magenta: nguồn sáng magenta hơn ⇒ G thấp hơn ⇒ m_R, m_B giảm
    let n = multipliers_from_temp_tint(&cam, 5500.0, 0.0);
    let p = multipliers_from_temp_tint(&cam, 5500.0, 50.0);
    assert!(p[0] < n[0] && p[2] < n[2], "{p:?} vs {n:?}");
}

proptest! {
    // TC-UNIT-COLOR-003: (temp, tint) → m → (temp, tint) sai ≤ 20 K, ≤ 1 tint
    #[test]
    fn tc_unit_color_003_round_trip(t in 2000.0f64..20000.0, tint in -150.0f64..150.0) {
        let cam = camera();
        let m = multipliers_from_temp_tint(&cam, t, tint);
        // bỏ tổ hợp không thực (neutral bị kẹp sàn), vd 2000 K + xanh lá mạnh
        prop_assume!(m.iter().all(|&c| c < 99.0));
        let (t2, tint2, converged) = temp_tint_from_multipliers(&cam, m);
        prop_assert!(converged);
        prop_assert!((t2 - t).abs() <= 20.0, "temp {} -> {}", t, t2);
        prop_assert!((tint2 - tint).abs() <= 1.0, "tint {} -> {}", tint, tint2);
    }
}

fn wb(mode: WbMode, temp_k: u16, tint: i16) -> Wb {
    Wb { mode, temp_k, tint }
}

// TC-UNIT-WB-001: as_shot dùng đúng bit, bỏ qua temp/tint; (temp, tint) trả về tái tạo m ≤ 0,5 %
#[test]
fn tc_unit_wb_001_as_shot_bit_exact() {
    let cam = camera();
    let p = wb(WbMode::AsShot, 3000, 40);
    // multipliers của một nguồn sáng thực với camera ảo (không tròn K/tint)
    let shot = multipliers_from_temp_tint(&cam, 3437.0, 12.4);
    let r = resolve(&p, Some(shot), &cam, None);
    assert_eq!(r.source, WbSource::AsShot);
    assert_eq!(r.mul.map(f32::to_bits), shot.map(f32::to_bits));
    // chuẩn hóa G = 1
    let n = resolve(&p, Some(shot.map(|c| c * 2000.0)), &cam, None);
    assert_rel(n.mul, r.mul, 1e-6);

    let custom = wb(
        WbMode::Custom,
        r.temp_k.round() as u16,
        r.tint.round() as i16,
    );
    assert_rel(resolve(&custom, None, &cam, None).mul, r.mul, 0.005);
}

#[derive(Clone, Default)]
struct Warns(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Warns {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        if *event.metadata().level() == tracing::Level::WARN {
            self.0.lock().unwrap().push(format!("{event:?}"));
        }
    }
}

// TC-UNIT-WB-001: as-shot hỏng (thiếu, 0, NaN, âm) ⇒ neutral D65 + warn `wb_as_shot_invalid`
#[test]
fn tc_unit_wb_001_fallback_d65_and_warn() {
    let cam = camera();
    let cn = cam.neutral_for_xy(D65_XY).unwrap();
    let want = cn.map(|c| (1.0 / c) as f32);
    let bad = [
        None,
        Some([0.0, 1.0, 1.5]),
        Some([2.0, f32::NAN, 1.5]),
        Some([2.0, 1.0, -1.5]),
        Some([f32::INFINITY, 1.0, 1.5]),
    ];
    let warns = Warns::default();
    let subscriber = tracing_subscriber::registry().with(warns.clone());
    tracing::subscriber::with_default(subscriber, || {
        for as_shot in bad {
            let r = resolve(&Wb::default(), as_shot, &cam, None);
            assert_eq!(r.source, WbSource::AsShotFallbackD65);
            assert_rel(r.mul, want, 1e-6);
        }
    });
    let got = warns.0.lock().unwrap();
    assert_eq!(got.len(), bad.len());
    assert!(
        got.iter().all(|w| w.contains("wb_as_shot_invalid")),
        "{got:?}"
    );
}

#[test]
fn resolve_custom_picker_and_auto() {
    let cam = camera();
    for (mode, source) in [
        (WbMode::Custom, WbSource::Custom),
        (WbMode::Picker, WbSource::Picker),
    ] {
        let r = resolve(&wb(mode, 4000, 10), Some([2.0, 1.0, 1.5]), &cam, None);
        assert_eq!((r.source, r.temp_k, r.tint), (source, 4000.0, 10.0));
        assert_eq!(r.mul, multipliers_from_temp_tint(&cam, 4000.0, 10.0));
    }
    // ngoài dải (sidecar hỏng) ⇒ kẹp
    let r = resolve(&wb(WbMode::Custom, 0, i16::MAX), None, &cam, None);
    assert_eq!((r.temp_k, r.tint), (2000.0, 150.0));

    let p = wb(WbMode::Auto, 4000, 10);
    let cached = WbResolved {
        mul: [1.8, 1.0, 1.6],
        temp_k: 5000.0,
        tint: 3.0,
        source: WbSource::Auto,
    };
    assert_eq!(resolve(&p, None, &cam, Some(cached)), cached);
    // chưa có kết quả auto ⇒ tạm dùng as-shot
    let r = resolve(&p, Some([2.0, 1.0, 1.5]), &cam, None);
    assert_eq!((r.source, r.mul), (WbSource::AsShot, [2.0, 1.0, 1.5]));
}

// TC-UNIT-TONE-004: Amount lerp temp theo mired: 1/T = (1−a)/T₀ + a/T₁
#[test]
fn tc_unit_tone_004_lerp_mired() {
    assert_eq!(lerp_temp_mired(2500, 10000, 0.0), 2500);
    assert_eq!(lerp_temp_mired(2500, 10000, 1.0), 10000);
    assert_eq!(lerp_temp_mired(2500, 10000, 0.5), 4000); // lerp K sẽ ra 6250
    // ngoại suy (Amount > 100 %) kẹp trong dải temp
    assert_eq!(lerp_temp_mired(5000, 40000, 2.0), 50000);
    assert_eq!(lerp_temp_mired(5000, 2500, 2.0), 2000);
}
