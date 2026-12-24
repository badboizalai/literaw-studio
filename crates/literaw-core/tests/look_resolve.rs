//! SPEC-P08 T-P08-10 — TC-INT-PRF-001: LUT thiếu ⇒ passthrough, báo JSON Pointer, params không đổi.
#![allow(clippy::unwrap_used, clippy::float_cmp)]
use std::sync::Arc;

use literaw_color::lut::{CubeFile, Lut3d};
use literaw_core::nodes::look::encode::InputSpace;
use literaw_core::nodes::look::resolve::{FILM_SIM_PTR, LUT_ID_PTR, resolve_look};

fn identity_cube() -> Arc<CubeFile> {
    let bit = |i: u32, c: u32| f32::from(u8::try_from((i >> c) & 1).unwrap());
    Arc::new(CubeFile {
        title: None,
        shaper: None,
        lut3d: Some(Lut3d {
            size: 2,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data: (0..8).map(|i| [0, 1, 2].map(|c| bit(i, c))).collect(),
        }),
    })
}

// TC-INT-PRF-001: lut_id không có trong thư viện ⇒ bỏ qua, báo "/look/lut_id"
#[test]
fn missing_lut_id_is_passthrough_and_reported() {
    let (look, missing) = resolve_look(None, Some("u_gone"), 100, 0, |_| None);
    assert_eq!(missing, vec![LUT_ID_PTR]);
    assert!(look.chain.is_empty());
    assert!(look.is_identity());
    let x = [0.2, 0.4, 0.6];
    assert_eq!(look.apply(x, None), x);
}

// TC-INT-PRF-001: film_sim thiếu, lut_id còn ⇒ chỉ báo film_sim, giữ LUT còn lại
#[test]
fn missing_film_sim_keeps_user_lut() {
    let cube = identity_cube();
    let (look, missing) = resolve_look(Some("b_gone"), Some("u_ok"), 100, 0, |id| {
        (id == "u_ok").then(|| (Arc::clone(&cube), InputSpace::DisplaySrgb))
    });
    assert_eq!(missing, vec![FILM_SIM_PTR]);
    assert_eq!(look.chain.len(), 1);
    assert!(!look.is_identity());
}

// TC-INT-PRF-001: cả hai có sẵn ⇒ chuỗi film_sim → lut_id, không báo thiếu
#[test]
fn both_present_builds_chain_in_order_without_missing() {
    let cube = identity_cube();
    let (look, missing) = resolve_look(Some("b_a"), Some("u_b"), 80, 30, |_| {
        Some((Arc::clone(&cube), InputSpace::DisplaySrgb))
    });
    assert!(missing.is_empty());
    assert_eq!(look.chain.len(), 2);
    assert_eq!(look.amount, 0.8);
    assert_eq!(look.skin_protect, 0.3);
}

// TC-INT-PRF-001: không chọn look ⇒ không báo, identity
#[test]
fn no_look_selected_reports_nothing() {
    let (look, missing) = resolve_look(None, None, 100, 0, |_| None);
    assert!(missing.is_empty());
    assert!(look.is_identity());
}
