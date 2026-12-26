//! SPEC-P04 T-P04-07 — N05+N06 CPU: layout uniform, trắng → trắng, chuỗi node = hàm fused, stress, key.
#![allow(clippy::unwrap_used)]
use std::mem::{offset_of, size_of};
use std::sync::Arc;

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::primaries::Mat3;
use literaw_core::graph::cache::{CacheEntry, CachePayload, Quality, Roi};
use literaw_core::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::color_base::{
    ColorBaseNode, ColorBaseParamsGpu as P, ColorBaseSource, WhiteBalanceNode, color_base_px,
};
use literaw_core::params::{DevelopParams, Wb, WbMode};
use tokio_util::sync::CancellationToken;

const CM: Mat3 = [
    [0.6722, -0.0635, -0.0963],
    [-0.4287, 1.2460, 0.2028],
    [-0.0908, 0.2162, 0.5668],
];

fn source(cm: Mat3) -> ColorBaseSource {
    ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm))
            .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
    }
}

fn custom(temp_k: u16, tint: i16) -> DevelopParams {
    DevelopParams {
        wb: Wb {
            mode: WbMode::Custom,
            temp_k,
            tint,
        },
        ..DevelopParams::default()
    }
}

fn run(
    node: &dyn NodeExec,
    p: &DevelopParams,
    input: Vec<f32>,
    cancel: bool,
) -> Result<Vec<f32>, ExecError> {
    let entry = CacheEntry::new(
        CachePayload::Cpu(Arc::from(input)),
        0,
        NodeId("N04"),
        0,
        String::new(),
    );
    let token = CancellationToken::new();
    if cancel {
        token.cancel();
    }
    let out = node.run_cpu(
        p,
        NodeInput {
            inputs: &[Arc::new(entry)],
            roi: Roi {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            level: 0,
            quality: Quality::Export,
            cancel: &token,
        },
    )?;
    match &out.payload {
        CachePayload::Cpu(d) => Ok(d.to_vec()),
        _ => unreachable!("N05/N06 trả f32"),
    }
}

/// Màu stress của REQ-P04-19: 0, âm nhỏ, > 1 tới 2¹⁶, laser một kênh.
fn stress() -> Vec<[f32; 3]> {
    let v = [0.0, -1e-3, -1.0, 1e-40, 1.0, 65536.0];
    let mut out = Vec::new();
    for r in v {
        for g in v {
            out.extend(v.map(|b| [r, g, b]));
        }
    }
    out
}

// TC-UNIT-COLOR-024: ColorBaseParamsGpu = 224 B, offset khớp naga reflect từ color/common.wgsl
#[test]
fn uniform_layout_matches_naga() {
    let src = format!(
        "{}\n@group(0) @binding(0) var<uniform> CB : ColorBaseParams;\n",
        include_str!("../../literaw-gpu/shaders/color/common.wgsl")
    );
    let module = naga::front::wgsl::parse_str(&src).unwrap();
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, t)| match (&t.name, &t.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "ColorBaseParams" => {
                Some((members, *span))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!((size_of::<P>(), span), (224, 224));
    let got: Vec<_> = members
        .iter()
        .map(|m| (m.name.as_deref().unwrap(), m.offset as usize))
        .collect();
    let want = [
        ("wb_mul", offset_of!(P, wb_mul)),
        ("cam_to_work", offset_of!(P, cam_to_work)),
        ("work_to_prophoto", offset_of!(P, work_to_prophoto)),
        ("prophoto_to_work", offset_of!(P, prophoto_to_work)),
        ("hsm_dims", offset_of!(P, hsm_dims)),
        ("look_dims", offset_of!(P, look_dims)),
        ("hsm_blend", offset_of!(P, hsm_blend)),
        ("intensity", offset_of!(P, intensity)),
        ("gc_t", offset_of!(P, gc_t)),
        ("gc_l", offset_of!(P, gc_l)),
        ("gc_p", offset_of!(P, gc_p)),
        ("gc_s", offset_of!(P, gc_s)),
        ("flags", offset_of!(P, flags)),
        ("exposure_gain", offset_of!(P, exposure_gain)),
    ];
    assert_eq!(got, want);
}

// REQ-P04-06: neutral camera (1/wb_mul) ↦ (1,1,1) ± 1e-5 ở as-shot và WB tùy chọn
#[test]
fn camera_neutral_maps_to_working_white() {
    let src = source(CM);
    for p in [
        DevelopParams::default(),
        custom(2850, 0),
        custom(5500, 20),
        custom(12000, -30),
    ] {
        let u = src.resolve(&p).unwrap();
        let neutral = [0, 1, 2].map(|c| 1.0 / u.wb_mul[c]);
        let out = color_base_px(neutral, &u);
        assert!(out.iter().all(|c| (c - 1.0).abs() <= 1e-5), "{out:?}");
    }
    let as_shot = src.resolve(&DevelopParams::default()).unwrap();
    assert_eq!(
        as_shot.wb_mul.map(f32::to_bits),
        [1.9f32, 1.0, 1.6, 0.0].map(f32::to_bits)
    );
}

// N05 rồi N06 cho đúng bit của hàm fused (kernel GPU gộp hai node); N05 bỏ kênh clip của N04
#[test]
fn node_chain_equals_fused_pixel() {
    let src = Arc::new(source(CM));
    let p = custom(4300, 10);
    let u = src.resolve(&p).unwrap();
    let px = [
        [0.2, 0.4, 0.1],
        [0.9, 0.05, 0.01],
        [0.0, 0.0, 0.7],
        [0.5, 0.5, 0.5],
    ];
    let rgba: Vec<f32> = px.iter().flat_map(|c| [c[0], c[1], c[2], 7.0]).collect();
    let n05 = run(&WhiteBalanceNode(Arc::clone(&src)), &p, rgba, false).unwrap();
    let n06 = run(&ColorBaseNode(src), &p, n05, false).unwrap();
    let want: Vec<u32> = px
        .iter()
        .flat_map(|&c| color_base_px(c, &u))
        .map(f32::to_bits)
        .collect();
    let got: Vec<u32> = n06.into_iter().map(f32::to_bits).collect();
    assert_eq!(got, want);
}

// TC-INT-PIPE-019 (N05+N06 CPU): đầu ra hữu hạn, không âm, chứa được trong binary16
#[test]
fn stress_inputs_stay_finite() {
    let src = source(CM);
    for p in [
        DevelopParams::default(),
        custom(2000, 150),
        custom(50000, -150),
    ] {
        let u = src.resolve(&p).unwrap();
        for c in stress() {
            let out = color_base_px(c, &u);
            assert!(
                out.iter().all(|v| (0.0..=65504.0).contains(v)),
                "{c:?} -> {out:?}"
            );
        }
    }
}

#[test]
fn rejects_bad_input_and_cancels() {
    let src = Arc::new(source(CM));
    let p = DevelopParams::default();
    let n05 = WhiteBalanceNode(Arc::clone(&src));
    assert!(matches!(
        run(&n05, &p, vec![0.0; 6], false),
        Err(ExecError::Other(_))
    ));
    assert!(matches!(
        run(&ColorBaseNode(src), &p, vec![0.0; 3], true),
        Err(ExecError::Cancelled)
    ));
}

// REQ-P04-22: key ext N06 đổi theo ma trận camera và illuminant
#[test]
fn camera_model_hash_tracks_matrices() {
    let base = source(CM);
    let mut cm = CM;
    cm[2][1] += 1e-9;
    let mut illum = source(CM);
    illum.model.mats.illum_cct[0] = Some(5003.0);
    let mut fm = source(CM);
    fm.model.mats.fm[0] = Some(CM);
    let mut second = source(CM);
    second.model.mats.cm[1] = Some(CM);
    assert_eq!(base.camera_model_hash(), source(CM).camera_model_hash());
    let all = [base, source(cm), illum, fm, second].map(|s| s.camera_model_hash());
    for (i, a) in all.iter().enumerate() {
        assert!(!all[..i].contains(a), "trùng hash #{i}");
    }
}
