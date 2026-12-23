//! TC-UNIT-CRV-006 (IPC part): `curve_sample` returns 4 × 257 samples, or `E_INVALID_ARG`.
#![allow(clippy::unwrap_used)]

use literaw_app::develop::curve_commands::curve_sample;
use literaw_core::params::Curve;

// TC-UNIT-CRV-006
#[tokio::test]
async fn curve_sample_ok_and_invalid_arg() {
    let ok = curve_sample(Curve::default()).await.unwrap();
    assert_eq!(ok.rgb.len(), 257);
    assert_eq!(ok.r.len(), 257);
    assert_eq!(ok.g.len(), 257);
    assert_eq!(ok.b.len(), 257);

    let bad = Curve {
        r: vec![[0.0, 0.0], [0.6, 0.5], [0.4, 0.9]],
        ..Curve::default()
    };
    let err = curve_sample(bad).await.unwrap_err();
    assert_eq!(err.code.as_str(), "E_INVALID_ARG");
}
