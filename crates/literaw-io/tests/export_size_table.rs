//! Output-size table and aspect-ratio properties for `output_size` (SPEC-P12 REQ-P12-12, AC-P12-10).
// TC-UNIT-EXP-003
use literaw_io::export::{ResizeMode, ResizeSpec, output_size};
use proptest::prelude::*;

fn spec(mode: ResizeMode, allow_upscale: bool) -> ResizeSpec {
    ResizeSpec {
        mode,
        allow_upscale,
        dpi: 300,
    }
}
fn le(px: u32) -> ResizeMode {
    ResizeMode::LongEdge { px }
}
fn se(px: u32) -> ResizeMode {
    ResizeMode::ShortEdge { px }
}
fn wh(w: u32, h: u32) -> ResizeMode {
    ResizeMode::WidthHeight { w, h }
}
fn pct(pct: f32) -> ResizeMode {
    ResizeMode::Percent { pct }
}
fn mp(mp: f32) -> ResizeMode {
    ResizeMode::Megapixels { mp }
}

#[test]
fn size_table() {
    #[rustfmt::skip]
    type Row = (u32, u32, ResizeMode, bool, (u32, u32));
    let rows: Vec<Row> = vec![
        // src 6000×4000 (landscape), none / long edge
        (6000, 4000, ResizeMode::None, false, (6000, 4000)),
        (6000, 4000, le(2048), false, (2048, 1365)),
        (6000, 4000, le(3000), false, (3000, 2000)),
        (6000, 4000, le(1000), false, (1000, 667)),
        (6000, 4000, le(6000), false, (6000, 4000)),
        (6000, 4000, le(8000), false, (6000, 4000)),
        (6000, 4000, le(8000), true, (8000, 5333)),
        (6000, 4000, le(4000), false, (4000, 2667)),
        (6000, 4000, le(3001), false, (3001, 2001)),
        (6000, 4000, le(1), false, (1, 1)),
        (6000, 4000, le(7), false, (7, 5)),
        (6000, 4000, le(9), false, (9, 6)),
        // short edge
        (6000, 4000, se(1000), false, (1500, 1000)),
        (6000, 4000, se(2000), false, (3000, 2000)),
        (6000, 4000, se(500), false, (750, 500)),
        (6000, 4000, se(4000), false, (6000, 4000)),
        (6000, 4000, se(4001), false, (6000, 4000)),
        (6000, 4000, se(5000), false, (6000, 4000)),
        (6000, 4000, se(5000), true, (7500, 5000)),
        (6000, 4000, se(3), false, (5, 3)),
        (6000, 4000, se(7), false, (11, 7)),
        // percent
        (6000, 4000, pct(50.0), false, (3000, 2000)),
        (6000, 4000, pct(25.0), false, (1500, 1000)),
        (6000, 4000, pct(10.0), false, (600, 400)),
        (6000, 4000, pct(12.5), false, (750, 500)),
        (6000, 4000, pct(100.0), false, (6000, 4000)),
        (6000, 4000, pct(100.0), true, (6000, 4000)),
        (6000, 4000, pct(150.0), false, (6000, 4000)),
        (6000, 4000, pct(150.0), true, (9000, 6000)),
        (6000, 4000, pct(200.0), true, (12000, 8000)),
        (7, 5, pct(50.0), false, (4, 3)),
        (5, 3, pct(50.0), false, (3, 2)),
        (1, 1, pct(10.0), false, (1, 1)),
        // megapixels
        (6000, 4000, mp(6.0), false, (3000, 2000)),
        (6000, 4000, mp(1.0), false, (1225, 816)),
        (6000, 4000, mp(0.5), false, (866, 577)),
        (6000, 4000, mp(24.0), false, (6000, 4000)),
        (6000, 4000, mp(96.0), false, (6000, 4000)),
        (6000, 4000, mp(96.0), true, (12000, 8000)),
        (4000, 4000, mp(4.0), false, (2000, 2000)),
        // width × height box (fit inside, keep ratio)
        (6000, 4000, wh(3000, 3000), false, (3000, 2000)),
        (6000, 4000, wh(1000, 1000), false, (1000, 667)),
        (6000, 4000, wh(2000, 3000), false, (2000, 1333)),
        (6000, 4000, wh(6000, 1000), false, (1500, 1000)),
        (6000, 4000, wh(600, 400), false, (600, 400)),
        (6000, 4000, wh(5999, 5999), false, (5999, 3999)),
        (6000, 4000, wh(1, 1), false, (1, 1)),
        (6000, 4000, wh(9000, 9000), false, (6000, 4000)),
        (6000, 4000, wh(9000, 9000), true, (9000, 6000)),
        (3000, 2000, wh(1500, 1000), false, (1500, 1000)),
        (3000, 2000, wh(1000, 2000), false, (1000, 667)),
        // portrait
        (4000, 6000, le(2048), false, (1365, 2048)),
        (4000, 6000, se(1000), false, (1000, 1500)),
        (4000, 6000, le(1000), false, (667, 1000)),
        (4000, 6000, wh(1000, 1000), false, (667, 1000)),
        (1, 2, se(1), false, (1, 2)),
        // odd crops and rounding
        (3001, 1999, le(1000), false, (1000, 666)),
        (3001, 1999, se(1000), false, (1501, 1000)),
        (1000, 1000, le(500), false, (500, 500)),
        (1000, 1000, pct(50.0), false, (500, 500)),
        (2, 1, le(1), false, (1, 1)),
        (4, 3, le(2), false, (2, 2)),
        (5, 3, le(2), false, (2, 1)),
        (6000, 1, wh(1, 1), false, (1, 1)),
        (7783, 1, le(1), false, (1, 1)),
    ];
    assert!(rows.len() >= 60, "table has {} rows", rows.len());
    for (i, (w, h, mode, allow, want)) in rows.into_iter().enumerate() {
        let got = output_size(w, h, &spec(mode.clone(), allow));
        assert_eq!(got, want, "row {i}: {w}x{h} {mode:?} allow_upscale={allow}");
    }
}

proptest! {
    // TC-UNIT-EXP-003: long edge is exact, the other side within half a pixel of the ratio.
    #[test]
    fn long_edge_keeps_ratio(sw in 1u32..20000, sh in 1u32..20000, px in 1u32..65000) {
        let r = spec(le(px), true);
        let (w, h) = output_size(sw, sh, &r);
        let landscape = sw >= sh;
        let (long, short) = if landscape { (sw, sh) } else { (sh, sw) };
        let (ol, os) = if landscape { (w, h) } else { (h, w) };
        prop_assert_eq!(ol, px);
        prop_assert!(os >= 1);
        // Sides are clamped to at least 1 px, which wins over the half-pixel bound.
        let exact = (f64::from(short) * f64::from(px) / f64::from(long)).max(1.0);
        prop_assert!((f64::from(os) - exact).abs() <= 0.5 + 1e-9);
    }

    // TC-UNIT-EXP-003: with upscale disabled, no mode ever grows the image.
    #[test]
    fn no_upscale_never_grows(sw in 1u32..20000, sh in 1u32..20000, v in 1u32..65000, which in 0u8..3) {
        let mode = match which {
            0 => le(v),
            1 => se(v),
            _ => wh(v, v / 2 + 1),
        };
        let (w, h) = output_size(sw, sh, &spec(mode, false));
        prop_assert!(w <= sw && h <= sh && w >= 1 && h >= 1);
    }

    // TC-UNIT-EXP-003: width×height box result always fits inside the box.
    #[test]
    fn box_fits_inside(sw in 1u32..20000, sh in 1u32..20000, bw in 1u32..65000, bh in 1u32..65000) {
        let (w, h) = output_size(sw, sh, &spec(wh(bw, bh), true));
        prop_assert!(w <= bw && h <= bh && w >= 1 && h >= 1);
    }
}
