//! SPEC-P11 T-P11-03 — bảng chọn level (REQ-P11-06, AC-P11-05).
// TC-UNIT-PIPE-005 · TC-UNIT-PYR-002
// Kỳ vọng độc lập dùng ép kiểu số thực nhỏ; chấp nhận lint cast trong test.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use literaw_core::graph::Quality;
use literaw_core::pyramid::level::{
    GpuTier, LevelChoice, LevelInput, PreviewQuality, select_level,
};

const IMG_W: u32 = 6000;
const IMG_H: u32 = 4000;
const CANVAS_W: f32 = 1500.0;
const CANVAS_H: f32 = 1000.0;

fn input(zoom: f32, quality: Quality, pref: PreviewQuality, tier: GpuTier) -> LevelInput {
    LevelInput {
        image_w: IMG_W,
        image_h: IMG_H,
        canvas_css_w: CANVAS_W,
        canvas_css_h: CANVAS_H,
        dpr: 1.0,
        zoom,
        quality,
        pref,
        tier,
    }
}

/// Kỳ vọng độc lập: level₀ = clamp(floor(log2(1/zoom)) + q + pref, 0, 4), rồi hạ bậc
/// cho tới khi kích thước level ≥ min(ảnh·zoom, canvas) (REQ-P11-06). zoom ≥ 1 → L0Tiles.
fn expected(zoom: f32, quality: Quality, pref_adj: i32) -> LevelChoice {
    if zoom >= 1.0 {
        return LevelChoice::L0Tiles;
    }
    let q = i32::from(matches!(quality, Quality::Interactive));
    let base = (-zoom.log2()).floor() as i32;
    let mut level = (base + q + pref_adj).clamp(0, 4) as u32;
    let need_w = (IMG_W as f32 * zoom).min(CANVAS_W);
    let need_h = (IMG_H as f32 * zoom).min(CANVAS_H);
    while level > 0 {
        let w = IMG_W.div_ceil(1 << level) as f32;
        let h = IMG_H.div_ceil(1 << level) as f32;
        if w >= need_w && h >= need_h {
            break;
        }
        level -= 1;
    }
    LevelChoice::Pyramid(level as u8)
}

fn pref_adj(p: PreviewQuality) -> i32 {
    match p {
        PreviewQuality::Low => 1,
        PreviewQuality::Medium | PreviewQuality::Auto => 0,
        PreviewQuality::High => -1,
    }
}

// TC-UNIT-PYR-002 — bảng viết tay: ảnh 6000×4000, canvas 1500×1000, DPR 1, tier B.
// Fit zoom 0,25 → chỉ level ≤ 2 vừa canvas, nên các hàng Interactive/Low ở fit bị hạ bậc.
#[test]
fn table_handwritten_rows() {
    use LevelChoice::{L0Tiles, Pyramid};
    use PreviewQuality::{High, Low, Medium};
    let t = GpuTier::B;
    let rows: &[(f32, Quality, PreviewQuality, LevelChoice)] = &[
        // zoom 100 % trở lên → tile L0 (REQ-P11-07)
        (1.0, Quality::Settled, Medium, L0Tiles),
        (2.0, Quality::Interactive, Low, L0Tiles),
        (1.0, Quality::Export, High, L0Tiles),
        // fit 0,25 → s = 4 → floor(log2 4) = 2; L3 (750×500) < canvas → không chọn
        (0.25, Quality::Settled, Medium, Pyramid(2)),
        (0.25, Quality::Interactive, Medium, Pyramid(2)),
        (0.25, Quality::Settled, Low, Pyramid(2)),
        (0.25, Quality::Settled, High, Pyramid(1)),
        (0.25, Quality::Interactive, High, Pyramid(2)),
        (0.25, Quality::Interactive, Low, Pyramid(2)),
        (0.25, Quality::Export, Medium, Pyramid(2)),
        // zoom 0,5 → s = 2 → level 1; L2 (1500×1000) vừa canvas
        (0.5, Quality::Settled, Medium, Pyramid(1)),
        (0.5, Quality::Interactive, Low, Pyramid(2)),
        (0.5, Quality::Settled, High, Pyramid(0)),
        // zoom 0,75 → floor(log2(1,33)) = 0
        (0.75, Quality::Settled, Medium, Pyramid(0)),
        (0.75, Quality::Interactive, Medium, Pyramid(1)),
        // kẹp dưới: High + Settled gần 1 → 0
        (0.99, Quality::Settled, High, Pyramid(0)),
        // kẹp trên: zoom rất nhỏ + Low + Interactive → 4
        (0.01, Quality::Interactive, Low, Pyramid(4)),
    ];
    for &(zoom, q, p, want) in rows {
        let got = select_level(&input(zoom, q, p, t));
        assert_eq!(got, want, "zoom={zoom} q={q:?} pref={p:?}");
    }
}

// TC-UNIT-PIPE-005 — lưới đầy đủ: mọi zoom × quality × pref khớp kỳ vọng độc lập
#[test]
fn table_full_grid_matches_formula() {
    let zooms = [
        0.0625_f32, 0.125, 0.2, 0.25, 0.4, 0.5, 0.6, 0.8, 0.99, 1.0, 1.5,
    ];
    let qualities = [Quality::Interactive, Quality::Settled, Quality::Export];
    let prefs = [
        PreviewQuality::Low,
        PreviewQuality::Medium,
        PreviewQuality::High,
    ];
    let mut n = 0;
    for &z in &zooms {
        for &q in &qualities {
            for &p in &prefs {
                let got = select_level(&input(z, q, p, GpuTier::B));
                let want = expected(z, q, pref_adj(p));
                assert_eq!(got, want, "zoom={z} q={q:?} p={p:?}");
                n += 1;
            }
        }
    }
    assert!(n >= 60, "bảng phải có ≥ 60 hàng, có {n}");
}

// TC-UNIT-PIPE-005 — Auto: tier A/B → Med, tier C → Low (REQ-P11-13)
#[test]
fn auto_resolves_by_tier() {
    let s = |tier| select_level(&input(0.5, Quality::Settled, PreviewQuality::Auto, tier));
    assert_eq!(
        s(GpuTier::A),
        select_level(&input(
            0.5,
            Quality::Settled,
            PreviewQuality::Medium,
            GpuTier::A
        ))
    );
    assert_eq!(s(GpuTier::B), LevelChoice::Pyramid(1));
    assert_eq!(s(GpuTier::C), LevelChoice::Pyramid(2));
}

// TC-UNIT-PIPE-005 — không phóng to mờ: lùi bậc khi level nhỏ hơn canvas
#[test]
fn never_pick_level_smaller_than_canvas() {
    // Ảnh 1000×800, canvas 900×700, zoom 0,25 → cần 250×200. Low → base 2+1 = 3 (125×100) bị hạ về 2.
    let small = LevelInput {
        image_w: 1000,
        image_h: 800,
        canvas_css_w: 900.0,
        canvas_css_h: 700.0,
        dpr: 1.0,
        zoom: 0.25,
        quality: Quality::Settled,
        pref: PreviewQuality::Low,
        tier: GpuTier::B,
    };
    assert_eq!(select_level(&small), LevelChoice::Pyramid(2));
}
