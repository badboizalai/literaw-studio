//! SPEC-P08 T-P08-07, T-P08-16 — TC-UNIT-PRF-005 & TC-UNIT-PRF-008: `LookResolved::apply`,
//! `apply_with_color_stack`, cache key N13 và dirty N11 (`skin_protect_scope = color_stack`).
#![allow(clippy::unwrap_used, clippy::float_cmp)]
use std::sync::Arc;

use literaw_color::drt::DRT_V1;
use literaw_color::lut::{CubeFile, Lut1d, Lut3d, lerp1d, tetra};
use literaw_color::skin::protect_weight;
use literaw_core::graph::cache::{AdapterClass, CacheKey, Quality, RenderCtx, Roi, cache_key};
use literaw_core::graph::graph::{PipelineGraph, Purpose};
use literaw_core::graph::path_map::PathToNodeMap;
use literaw_core::graph::registry::{NodeId, default_registry};
use literaw_core::nodes::look::encode::{Codec, InputSpace};
use literaw_core::nodes::look::{LookResolved, effective_dirty, input_nodes, key_ext};
use literaw_core::params::{
    DevelopParams, SkinProtectScope, SourceKind, params_hash, params_schema,
};

const SPACES: [InputSpace; 3] = [
    InputSpace::DisplaySrgb,
    InputSpace::DisplayRec709G24,
    InputSpace::SceneLogLiteraw,
];
/// Trung tính, da, bão hòa, HDR, ngoài gamut 709.
const PIXELS: [[f32; 3]; 6] = [
    [0.18, 0.18, 0.18],
    [0.35, 0.2, 0.13],
    [0.6, 0.1, 0.05],
    [4.0, 2.0, 1.0],
    [0.0, 0.5, 0.0],
    [0.9, 0.02, 0.4],
];

/// LUT 3D 2³ của hàm affine `f` (tetrahedral tái tạo chính xác).
fn lut3d(f: impl Fn([f32; 3]) -> [f32; 3]) -> Lut3d {
    let bit = |i: u32, c: u32| ((i >> c) & 1) as u8;
    Lut3d {
        size: 2,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data: (0..8)
            .map(|i| f([0, 1, 2].map(|c| f32::from(bit(i, c)))))
            .collect(),
    }
}

fn cube(shaper: Option<Lut1d>, lut3d: Option<Lut3d>) -> Arc<CubeFile> {
    Arc::new(CubeFile {
        title: None,
        shaper,
        lut3d,
    })
}

/// Đảo kênh + nén, đầu ra nằm trong [0, 1].
fn swap() -> Arc<CubeFile> {
    cube(None, Some(lut3d(|[r, g, b]| [b, 0.8 * g + 0.1, r])))
}

/// Khử bão hòa về phía trong.
fn flat() -> Arc<CubeFile> {
    cube(
        None,
        Some(lut3d(|e| {
            e.map(|v| 0.6 * v + 0.4 * (e[0] + e[1] + e[2]) / 3.0)
        })),
    )
}

fn look(chain: &[(&Arc<CubeFile>, InputSpace)], amount: f32, skin_protect: f32) -> LookResolved {
    look_scoped(chain, amount, skin_protect, SkinProtectScope::Lut)
}

fn look_scoped(
    chain: &[(&Arc<CubeFile>, InputSpace)],
    amount: f32,
    skin_protect: f32,
    skin_scope: SkinProtectScope,
) -> LookResolved {
    LookResolved {
        chain: chain.iter().map(|(c, s)| (Arc::clone(c), *s)).collect(),
        amount,
        skin_protect,
        skin_scope,
    }
}

#[track_caller]
fn close(a: [f32; 3], b: [f32; 3], tol: f32) {
    let scale = b.iter().fold(1.0f32, |m, v| m.max(v.abs()));
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() <= tol * scale, "{a:?} != {b:?}");
    }
}

// TC-UNIT-PRF-005: amount 0 hoặc chuỗi rỗng ⇒ skipped, giữ nguyên bit
#[test]
fn identity_is_bit_exact() {
    let lut = swap();
    let off = look(&[(&lut, InputSpace::DisplaySrgb)], 0.0, 1.0);
    let empty = look(&[], 1.0, 0.0);
    for l in [off, empty] {
        assert!(l.is_identity());
        for x in PIXELS.into_iter().chain([[f32::NAN, -0.0, -1.0]]) {
            assert_eq!(
                l.apply(x, None).map(f32::to_bits),
                x.map(f32::to_bits),
                "{x:?}"
            );
        }
    }
    assert!(!look(&[(&lut, InputSpace::DisplaySrgb)], 0.01, 0.0).is_identity());
}

// TC-UNIT-PRF-005: 50/100/200 % trong không gian mã hóa; 200 % kẹp [0, 1]
#[test]
fn amount_in_encoded_space() {
    let codec = Codec::new(DRT_V1).unwrap();
    let lut = swap();
    for space in SPACES {
        for x in PIXELS {
            let (e, by) = codec.encode(space, x);
            let o = tetra(lut.lut3d.as_ref().unwrap(), e);
            for a in [0.5f32, 1.0, 2.0] {
                let mut want = [0, 1, 2].map(|c| e[c] + a * (o[c] - e[c]));
                if a > 1.0 {
                    want = want.map(|v| v.clamp(0.0, 1.0));
                }
                let got = look(&[(&lut, space)], a, 0.0).apply(x, None);
                close(got, codec.decode(space, want, by), 1e-6);
            }
        }
    }
}

// TC-UNIT-PRF-005: LUT 1D và shaper 1D → 3D
#[test]
fn shaper_runs_before_3d() {
    let codec = Codec::new(DRT_V1).unwrap();
    let shaper = Lut1d {
        size: 2,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data: vec![[0.1; 3], [0.7; 3]],
    };
    let both = cube(Some(shaper.clone()), swap().lut3d.clone());
    let only1d = cube(Some(shaper.clone()), None);
    let space = InputSpace::DisplaySrgb;
    for x in PIXELS {
        let (e, by) = codec.encode(space, x);
        let s = lerp1d(&shaper, e);
        let want = tetra(both.lut3d.as_ref().unwrap(), s);
        close(
            look(&[(&both, space)], 1.0, 0.0).apply(x, None),
            codec.decode(space, want, by),
            1e-6,
        );
        close(
            look(&[(&only1d, space)], 1.0, 0.0).apply(x, None),
            codec.decode(space, s, by),
            1e-6,
        );
    }
}

// TC-UNIT-PRF-005: chuỗi film_sim → lut = áp tuần tự (± 1e-6)
#[test]
fn chain_equals_sequential() {
    let (film, user) = (flat(), swap());
    for s0 in SPACES {
        for s1 in SPACES {
            for x in PIXELS {
                let mid = look(&[(&film, s0)], 1.0, 0.0).apply(x, None);
                let want = look(&[(&user, s1)], 1.0, 0.0).apply(mid, None);
                let got = look(&[(&film, s0), (&user, s1)], 1.0, 0.0).apply(x, None);
                close(got, want, 1e-6);
            }
        }
    }
}

// TC-UNIT-PRF-005: Amount trên cả chuỗi, liên tục khi a → 0; chuỗi a = 0 ⇒ đầu vào
#[test]
fn chain_amount_is_continuous_at_zero() {
    let (film, user) = (flat(), swap());
    for s0 in SPACES {
        for s1 in SPACES {
            for x in PIXELS {
                let got = look(&[(&film, s0), (&user, s1)], 1e-6, 0.0).apply(x, None);
                close(got, x, 1e-3);
            }
        }
    }
}

// TC-UNIT-PRF-005: skin_protect kéo về đầu vào theo w(x), nhân mask; w = 0 giữ nguyên bit
#[test]
fn skin_protect_blends_toward_input() {
    let codec = Codec::new(DRT_V1).unwrap();
    let (lut, space) = (swap(), InputSpace::DisplaySrgb);
    let skin = PIXELS[1];
    let w = protect_weight(skin, None);
    assert!(w > 0.5, "{w}");
    let (e, by) = codec.encode(space, skin);
    let o = tetra(lut.lut3d.as_ref().unwrap(), e);
    let want = [0, 1, 2].map(|c| o[c] + (e[c] - o[c]) * 0.6 * w);
    let protected = look(&[(&lut, space)], 1.0, 0.6);
    close(
        protected.apply(skin, None),
        codec.decode(space, want, by),
        1e-6,
    );
    let plain = look(&[(&lut, space)], 1.0, 0.0);
    for (x, mask) in [(skin, Some(0.0)), (PIXELS[0], None)] {
        assert_eq!(protected.apply(x, mask), plain.apply(x, mask), "{x:?}");
    }
}

// TC-UNIT-PRF-005: REQ-P08-16 — NaN/±Inf coi = 0, đầu ra hữu hạn
#[test]
fn non_finite_input_gives_finite_output() {
    let lut = swap();
    for space in SPACES {
        let l = look(&[(&lut, space), (&lut, space)], 2.0, 1.0);
        let got = l.apply([f32::NAN, f32::INFINITY, f32::NEG_INFINITY], None);
        assert!(got.iter().all(|v| v.is_finite()), "{got:?}");
    }
}

// TC-UNIT-PRF-008: REQ-P08-30 — `color_stack` trộn ở working về đầu vào N11:
// x_out = x13 + (x11 - x13) * (P/100) * w(x11); không áp thêm trộn không gian mã hóa (REQ-P08-10).
#[test]
fn color_stack_blends_toward_n11_input_without_double_protection() {
    let lut = swap();
    let x11 = PIXELS[1]; // màu da trong dải DEC-037
    let x13_in = [0.22, 0.28, 0.24]; // giả lập N11+N12 kéo da lệch sang xanh/lục
    let w11 = protect_weight(x11, None);
    assert!(w11 > 0.5, "x11 phải nằm trong dải da: {w11}");

    for space in SPACES {
        for (a, k, mask) in [
            (1.0, 0.6, None),
            (1.0, 1.0, None),
            (0.5, 0.6, Some(0.5)),
            (2.0, 0.8, None),
            (0.0, 0.6, None), // không áp LUT (chỉ HSL/grading), vẫn bảo vệ về x11
        ] {
            let cs = look_scoped(&[(&lut, space)], a, k, SkinProtectScope::ColorStack);
            assert!(
                !cs.is_identity(),
                "color_stack k={k} > 0 không thể identity"
            );
            let x13_no_skin = look(&[(&lut, space)], a, 0.0).apply(x13_in, mask);
            let w = protect_weight(x11, mask);
            let want = [0, 1, 2].map(|c| x13_no_skin[c] + (x11[c] - x13_no_skin[c]) * k * w);
            let got = cs.apply_with_color_stack(x13_in, x11, mask);
            close(got, want, 1e-6);
        }
    }

    // Chuỗi rỗng + color_stack + k > 0 (preset chỉ có nhóm color, không LUT): vẫn trộn về x11.
    let no_lut = look_scoped(&[], 0.0, 0.6, SkinProtectScope::ColorStack);
    assert!(!no_lut.is_identity());
    let want = [0, 1, 2].map(|c| x13_in[c] + (x11[c] - x13_in[c]) * 0.6 * w11);
    close(no_lut.apply_with_color_stack(x13_in, x11, None), want, 1e-6);

    // Chuỗi rỗng + color_stack + k = 0 ⇒ identity.
    assert!(look_scoped(&[], 0.0, 0.0, SkinProtectScope::ColorStack).is_identity());
}

// TC-UNIT-PRF-008: `lut` giữ bit-identical với `apply`; nền (w = 0 hoặc mask = 0) bit-identical.
#[test]
fn lut_scope_and_background_are_bit_identical() {
    let lut = swap();
    let x11_skin = PIXELS[1];
    let x11_bg = PIXELS[0]; // trung tính: w = 0
    assert_eq!(protect_weight(x11_bg, None), 0.0);

    for space in SPACES {
        // scope = Lut: apply_with_color_stack bit-identical với apply, bất kể x11.
        let l_lut = look_scoped(&[(&lut, space)], 1.0, 0.6, SkinProtectScope::Lut);
        for x in PIXELS {
            assert_eq!(
                l_lut
                    .apply_with_color_stack(x, x11_bg, None)
                    .map(f32::to_bits),
                l_lut.apply(x, None).map(f32::to_bits)
            );
        }

        // scope = ColorStack: nền (w(x11) = 0) và mask = 0 bit-identical giữa k = 0 / 0.6 / 1.0.
        let cs = |k| look_scoped(&[(&lut, space)], 1.0, k, SkinProtectScope::ColorStack);
        for (x13_in, x11, mask) in [(PIXELS[2], x11_bg, None), (PIXELS[2], x11_skin, Some(0.0))] {
            let b0 = cs(0.0)
                .apply_with_color_stack(x13_in, x11, mask)
                .map(f32::to_bits);
            let b6 = cs(0.6)
                .apply_with_color_stack(x13_in, x11, mask)
                .map(f32::to_bits);
            let b1 = cs(1.0)
                .apply_with_color_stack(x13_in, x11, mask)
                .map(f32::to_bits);
            assert_eq!(b0, b6);
            assert_eq!(b0, b1);
        }
    }

    // REQ-P08-16: NaN/±Inf ở x13_in hoặc x11_in trong color_stack ⇒ đầu ra hữu hạn.
    let cs = look_scoped(&[], 0.0, 0.6, SkinProtectScope::ColorStack);
    let got = cs.apply_with_color_stack(
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        [f32::INFINITY, 0.2, f32::NAN],
        None,
    );
    assert!(got.iter().all(|v| v.is_finite()), "{got:?}");
}

// TC-UNIT-PRF-008: cache key N13 (plan §2.11) gồm `skin_protect_scope` và mọi thành phần N13;
// ở `color_stack` phụ thuộc đầu vào N11 (N10D) và dirty từ N11 (REQ-P08-30).
#[test]
fn cache_key_and_dirty_from_n11_follow_skin_protect_scope() {
    let reg = default_registry();
    let n13 = reg.get(NodeId("N13")).unwrap();
    let ctx = RenderCtx {
        source_fast_hash: "b3:test".into(),
        decoder_version: "libraw-0.21".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Gpu,
    };
    let roi = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    let n12_k = CacheKey([1; 32]);
    let n10d_a = CacheKey([2; 32]);
    let n10d_b = CacheKey([3; 32]);

    let make_key = |p: &DevelopParams, mask_gen: u64, n10d_k: CacheKey| {
        let inputs: Vec<CacheKey> = match p.look.skin_protect_scope {
            SkinProtectScope::Lut => vec![n12_k],
            SkinProtectScope::ColorStack => vec![n12_k, n10d_k],
        };
        cache_key(
            n13,
            &params_hash(p, n13.sections),
            &inputs,
            &key_ext(&p.look, mask_gen),
            roi,
            0,
            Quality::Settled,
            &ctx,
        )
    };

    let mut base = DevelopParams::default();
    base.look.lut_id = Some("u_0123456789abcdef".into());
    base.look.amount = 80;
    base.look.skin_protect = 60;
    base.look.skin_protect_scope = SkinProtectScope::Lut;

    let mut cs = base.clone();
    cs.look.skin_protect_scope = SkinProtectScope::ColorStack;

    // `LookResolved::from_look` đọc đúng `look.skin_protect_scope` từ `DevelopParams.look`.
    let lut = swap();
    let (resolved, missing) = LookResolved::from_look(&cs.look, |_| {
        Some((Arc::clone(&lut), InputSpace::DisplaySrgb))
    });
    assert!(missing.is_empty());
    assert_eq!(resolved.skin_scope, SkinProtectScope::ColorStack);
    assert_eq!(resolved.amount, 0.8);
    assert_eq!(resolved.skin_protect, 0.6);

    // Đổi skin_protect_scope ⇒ key_ext và cache_key N13 khác nhau.
    assert_ne!(key_ext(&base.look, 0), key_ext(&cs.look, 0));
    assert_ne!(make_key(&base, 0, n10d_a), make_key(&cs, 0, n10d_a));

    // Các thành phần khác trong plan §2.11: lut_id, film_sim, amount, skin_protect, mask_gen.
    assert_ne!(key_ext(&base.look, 0), key_ext(&base.look, 1));
    for mutate in [
        |p: &mut DevelopParams| p.look.lut_id = Some("u_fedcba9876543210".into()),
        |p: &mut DevelopParams| p.look.film_sim = Some("b_test_neg".into()),
        |p: &mut DevelopParams| p.look.amount = 50,
        |p: &mut DevelopParams| p.look.skin_protect = 40,
    ] {
        let mut alt = base.clone();
        mutate(&mut alt);
        assert_ne!(key_ext(&base.look, 0), key_ext(&alt.look, 0));
    }

    // Ở `color_stack`, đổi đầu vào N11 (N10D) đổi khóa N13; ở `lut` chỉ phụ thuộc N12.
    assert_eq!(input_nodes(SkinProtectScope::Lut), &[NodeId("N12")]);
    assert_eq!(
        input_nodes(SkinProtectScope::ColorStack),
        &[NodeId("N12"), NodeId("N10D")]
    );
    assert_ne!(make_key(&cs, 0, n10d_a), make_key(&cs, 0, n10d_b));
    assert_eq!(make_key(&base, 0, n10d_a), make_key(&base, 0, n10d_b));

    // Dirty từ N11: đổi `/look/*` (hoặc `/grading/*`) khi `color_stack` ⇒ dirty từ N11.
    let schema = params_schema();
    let map = PathToNodeMap::from_schema(&schema);
    let graph = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview).unwrap();

    let d_scope = graph.first_dirty(&["/look/skin_protect_scope".into()], &map);
    assert_eq!(d_scope, Some(NodeId("N13")));
    assert_eq!(
        effective_dirty(d_scope, SkinProtectScope::Lut),
        Some(NodeId("N13"))
    );
    assert_eq!(
        effective_dirty(d_scope, SkinProtectScope::ColorStack),
        Some(NodeId("N11"))
    );

    let d_grading = graph.first_dirty(&["/grading/mids/s".into()], &map);
    assert_eq!(
        effective_dirty(d_grading, SkinProtectScope::ColorStack),
        Some(NodeId("N11"))
    );

    // Node trước N11 hay sau N13 không bị kéo sai.
    let d_tone = graph.first_dirty(&["/tone/shadows".into()], &map);
    assert_eq!(
        effective_dirty(d_tone, SkinProtectScope::ColorStack),
        Some(NodeId("N08"))
    );
    let d_fx = graph.first_dirty(&["/effects/grain/amount".into()], &map);
    assert_eq!(
        effective_dirty(d_fx, SkinProtectScope::ColorStack),
        Some(NodeId("N16"))
    );
}
