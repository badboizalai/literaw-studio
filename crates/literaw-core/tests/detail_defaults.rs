//! SPEC-P09 T-P09-06 — mặc định RAW/non-RAW và `SharpenResolved::from_params` theo level (REQ-P09-10/11, AC-P09-06).
// TC-UNIT-DET-004

use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::params::{DevelopParams, SourceKind};

#[test]
fn raw_defaults_run_capture_sharpen_and_chroma() {
    let p = DevelopParams::defaults_for(SourceKind::Raw);
    assert_eq!(p.sharpen.amount, 40);
    assert!((p.sharpen.radius - 1.0).abs() < f32::EPSILON);
    assert_eq!(p.sharpen.detail, 25);
    assert_eq!(p.sharpen.mask, 0);
    assert_eq!(p.denoise.chroma, 25);

    // RAW mặc định N10D chạy (không skipped) ở L0.
    let s = SharpenResolved::from_params(40, 1.0, 25, 0, 0);
    assert!(s.is_some());
}

#[test]
fn rgb_defaults_disable_sharpen_and_chroma() {
    let p = DevelopParams::defaults_for(SourceKind::Rgb);
    assert_eq!(p.sharpen.amount, 0);
    assert_eq!(p.denoise.chroma, 0);
    // amount 0 ⇒ N10D skipped.
    assert!(SharpenResolved::from_params(0, 1.0, 25, 0, 0).is_none());
}

#[test]
fn sharpen_skipped_when_sigma_below_preview_threshold() {
    // σ/2^L < 0,5 ⇒ skipped (REQ-P09-10).
    assert!(SharpenResolved::from_params(40, 1.0, 25, 0, 1).is_some());
    assert!(SharpenResolved::from_params(40, 1.0, 25, 0, 2).is_none());
    // σ_L = σ/2^L khi ≥ 0,5.
    let s = SharpenResolved::from_params(40, 1.0, 25, 0, 1).unwrap();
    assert!((s.sigma - 0.5).abs() < 1e-6);
}
