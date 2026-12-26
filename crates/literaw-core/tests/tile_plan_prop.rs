//! TC-UNIT-PIPE-004 & TC-UNIT-PYR-005 — `plan_tiles` output-space tiling, halo rounding,
//! tile size selection, and N17 inverse mapping to source ROI (SPEC-P11 REQ-P11-14, AC-P11-12).

use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::Roi;
use literaw_core::memory::DegradeStep;
use literaw_core::params::Geometry;
use literaw_core::pyramid::level::GpuTier;
use literaw_core::tiles::{
    OpSourceRegion, TILE_SIZE_DEFAULT, TILE_SIZE_SMALL, Tile, TilePlan, choose_tile_size,
    map_tile_to_source, plan_export_tiles, plan_tiles, roundup16,
};
use proptest::prelude::*;

fn roi_contains(outer: Roi, inner: Roi) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x.saturating_add(inner.w) <= outer.x.saturating_add(outer.w)
        && inner.y.saturating_add(inner.h) <= outer.y.saturating_add(outer.h)
}

fn assert_plan_invariants(w: u32, h: u32, tile: u32, halo_needed: u32) -> (TilePlan, Vec<Tile>) {
    let (plan, tiles) = plan_tiles(w, h, tile, halo_needed);

    // Halo invariants: multiple of 16, >= halo_needed, tightest roundup.
    assert!(
        plan.halo >= halo_needed,
        "halo {} < needed {}",
        plan.halo,
        halo_needed
    );
    assert_eq!(
        plan.halo % 16,
        0,
        "halo {} is not a multiple of 16",
        plan.halo
    );
    assert!(
        plan.halo - halo_needed < 16,
        "halo {} over-padded for needed {}",
        plan.halo,
        halo_needed
    );

    if w == 0 || h == 0 {
        assert_eq!(plan.cols, 0);
        assert_eq!(plan.rows, 0);
        assert!(tiles.is_empty());
        return (plan, tiles);
    }

    assert_eq!(tiles.len(), plan.cols as usize * plan.rows as usize);

    // Band (row-major) partition invariants: exact cover, zero overlap, strict band order.
    let mut total_area = 0u64;
    let mut expected_y = 0u32;

    for band in 0..plan.rows {
        let row_start = band as usize * plan.cols as usize;
        let row_slice = &tiles[row_start..row_start + plan.cols as usize];
        let band_h = row_slice[0].core.h;
        assert!(band_h > 0);
        assert!(band_h <= plan.tile);

        let mut expected_x = 0u32;
        for t in row_slice {
            assert_eq!(t.band, band, "tile out of band order");
            assert_eq!(t.core.y, expected_y, "row y mismatch");
            assert_eq!(t.core.h, band_h, "row height mismatch within band");
            assert_eq!(t.core.x, expected_x, "col x gap or overlap");
            assert!(t.core.w > 0 && t.core.w <= plan.tile);

            // with_halo must contain core, stay in [0, w) x [0, h), and match exact clamped halo.
            assert!(roi_contains(t.with_halo, t.core));
            assert!(t.with_halo.x + t.with_halo.w <= w);
            assert!(t.with_halo.y + t.with_halo.h <= h);

            let left_margin = t.core.x - t.with_halo.x;
            let top_margin = t.core.y - t.with_halo.y;
            let right_margin = (t.with_halo.x + t.with_halo.w) - (t.core.x + t.core.w);
            let bottom_margin = (t.with_halo.y + t.with_halo.h) - (t.core.y + t.core.h);

            assert_eq!(left_margin, t.core.x.min(plan.halo));
            assert_eq!(top_margin, t.core.y.min(plan.halo));
            assert_eq!(right_margin, (w - (t.core.x + t.core.w)).min(plan.halo));
            assert_eq!(bottom_margin, (h - (t.core.y + t.core.h)).min(plan.halo));

            expected_x += t.core.w;
            total_area += u64::from(t.core.w) * u64::from(t.core.h);
        }
        assert_eq!(expected_x, w, "band did not span full width");
        expected_y += band_h;
    }

    assert_eq!(expected_y, h, "bands did not span full height");
    assert_eq!(total_area, u64::from(w) * u64::from(h));
    (plan, tiles)
}

// TC-UNIT-PIPE-004
proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn proptest_plan_tiles_1000_configs(
        w in prop_oneof![
            1u32..=12_000,
            Just(6000u32),
            Just(6001u32),
            Just(9504u32),
            Just(11_648u32),
        ],
        h in prop_oneof![
            1u32..=9_000,
            Just(4000u32),
            Just(3999u32),
            Just(6336u32),
            Just(8736u32),
        ],
        tile in prop_oneof![
            Just(512u32),
            Just(1024u32),
            64u32..=2048,
        ],
        halo_needed in 0u32..=128,
    ) {
        let _ = assert_plan_invariants(w, h, tile, halo_needed);
    }
}

// TC-UNIT-PIPE-004
#[test]
fn plan_tiles_standard_megapixels_and_odd_sizes() {
    let cases = [
        (11_648, 8736, 1024, 126), // 102MP + NR N04N halo (126 -> 128)
        (11_648, 8736, 512, 128),  // 102MP small tile
        (9504, 6336, 1024, 64),    // 61MP
        (6000, 4000, 1024, 0),     // 24MP zero halo
        (6001, 3999, 512, 17),     // odd dimensions, unaligned halo (17 -> 32)
        (6001, 3999, 1024, 1),     // odd dimensions, 1 -> 16
        (1, 1, 512, 128),          // single pixel
        (7, 13, 1024, 16),         // smaller than one tile
        (0, 4000, 1024, 16),       // empty width
        (6000, 0, 1024, 16),       // empty height
    ];
    for (w, h, tile, halo_needed) in cases {
        let _ = assert_plan_invariants(w, h, tile, halo_needed);
    }
    assert_eq!(roundup16(0), 0);
    assert_eq!(roundup16(1), 16);
    assert_eq!(roundup16(16), 16);
    assert_eq!(roundup16(17), 32);
    assert_eq!(roundup16(126), 128);
    assert_eq!(roundup16(128), 128);
}

// TC-UNIT-PIPE-004
#[test]
fn choose_tile_size_respects_vram_tier_and_degrade() {
    const ONE_GIB: u64 = 1 << 30;
    assert_eq!(
        choose_tile_size(ONE_GIB, GpuTier::A, DegradeStep::None),
        TILE_SIZE_DEFAULT
    );
    assert_eq!(
        choose_tile_size(2 * ONE_GIB, GpuTier::B, DegradeStep::ShrinkInactive),
        TILE_SIZE_DEFAULT
    );
    // VRAM < 1 GiB -> 512
    assert_eq!(
        choose_tile_size(ONE_GIB - 1, GpuTier::A, DegradeStep::None),
        TILE_SIZE_SMALL
    );
    // Tier C -> 512
    assert_eq!(
        choose_tile_size(4 * ONE_GIB, GpuTier::C, DegradeStep::None),
        TILE_SIZE_SMALL
    );
    // Degrade >= LowerLevel (step 3) -> 512
    assert_eq!(
        choose_tile_size(4 * ONE_GIB, GpuTier::A, DegradeStep::LowerLevel),
        TILE_SIZE_SMALL
    );
    assert_eq!(
        choose_tile_size(4 * ONE_GIB, GpuTier::A, DegradeStep::CpuExecutor),
        TILE_SIZE_SMALL
    );
}

fn make_map(
    src_size: (u32, u32),
    out_size: (u32, u32),
    angle_deg: f32,
    crop_inset: f32,
    persp_v: i16,
    exif: u8,
) -> GeomMap {
    let mut geom = Geometry::default();
    geom.crop.x = crop_inset;
    geom.crop.y = crop_inset;
    geom.crop.w = 1.0 - 2.0 * crop_inset;
    geom.crop.h = 1.0 - 2.0 * crop_inset;
    geom.crop.angle = angle_deg;
    geom.perspective.v = persp_v;
    let source = SourceFrame {
        size: src_size,
        exif,
        focal_35mm: Some(35.0),
    };
    let mut map = GeomMap::of_image(&geom, &source, None);
    map.out_size = out_size;
    map.out_scale = f64::from(out_size.0) / f64::from(src_size.0.max(1));
    map
}

// TC-UNIT-PYR-005
#[test]
fn inverse_map_downscale_scales_output_halo_and_expands_pre_n17_halo() {
    // 6000x4000 source exported at 3000x2000 (2x downscale: 1 out px = 2 src px).
    let map = make_map((6000, 4000), (3000, 2000), 0.0, 0.0, 0, 1);
    let (plan, tiles) = plan_export_tiles(&map, 1024, 16, 126, &[]);

    assert_eq!(plan.halo, 16);
    assert_eq!(plan.cols, 3);
    assert_eq!(plan.rows, 2);

    // Pick interior tile (col 1, row 1): core = [1024..2048, 1024..2000].
    let interior = &tiles[4];
    assert_eq!(
        interior.tile.core,
        Roi {
            x: 1024,
            y: 1024,
            w: 1024,
            h: 976
        }
    );
    // Core in source space is [2048..4096, 2048..4000].
    // With 16 px output halo (32 px in source) + Lanczos3 at 2x (6 px), n17_source_roi.x <= 2048 - 32 - 6 = 2010.
    assert!(interior.n17_source_roi.x <= 2010);
    assert!(interior.n17_source_roi.x + interior.n17_source_roi.w >= 4096 + 32 + 6);
    // Pre-N17 halo = roundup16(126) = 128 px added on each side, clamped to src_size.
    assert_eq!(interior.source_halo, 128);
    assert_eq!(
        interior.n17_source_roi.x - interior.source_roi.x,
        interior.n17_source_roi.x.min(128)
    );
    assert!(roi_contains(interior.source_roi, interior.n17_source_roi));
    assert!(interior.source_roi.x + interior.source_roi.w <= 6000);
    assert!(interior.source_roi.y + interior.source_roi.h <= 4000);
}

// TC-UNIT-PYR-005
#[test]
fn inverse_map_includes_overlapping_heal_op_source_bbox() {
    let map = make_map((4000, 3000), (4000, 3000), 0.0, 0.0, 0, 1);
    let (_, tiles) = plan_tiles(4000, 3000, 1024, 0);
    // Op whose destination is inside tile (0, 0) but whose source patch is far away at (2500, 1800).
    let op = OpSourceRegion {
        dst_bbox: Roi {
            x: 100,
            y: 100,
            w: 64,
            h: 64,
        },
        src_bbox: Roi {
            x: 2500,
            y: 1800,
            w: 64,
            h: 64,
        },
    };

    let tile_0 = map_tile_to_source(&map, &tiles[0], 16, &[op]);
    assert!(
        roi_contains(tile_0.source_roi, op.src_bbox),
        "overlapping heal op src_bbox must be inside tile source_roi"
    );

    // Tile far away (bottom-right) does not overlap op.dst_bbox -> should not pull in op.src_bbox.
    let last_without = map_tile_to_source(&map, tiles.last().expect("non-empty"), 16, &[]);
    let last_with = map_tile_to_source(&map, tiles.last().expect("non-empty"), 16, &[op]);
    assert_eq!(last_with.source_roi, last_without.source_roi);
}

// TC-UNIT-PYR-005
proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn proptest_inverse_map_contains_all_sampled_source_points(
        src_w in 512u32..=6000,
        src_h in 512u32..=4000,
        scale_pct in 25u32..=150,
        angle_deg in -20.0f32..=20.0,
        crop_inset in 0.0f32..=0.15,
        persp_v in -10i16..=10,
        exif in 1u8..=8,
        post_halo in 0u32..=32,
        pre_halo in 0u32..=128,
    ) {
        let out_w = (src_w * scale_pct / 100).max(64);
        let out_h = (src_h * scale_pct / 100).max(64);
        let map = make_map((src_w, src_h), (out_w, out_h), angle_deg, crop_inset, persp_v, exif);
        let (plan, mapped) = plan_export_tiles(&map, 1024, post_halo, pre_halo, &[]);

        prop_assert_eq!(plan.halo % 16, 0);
        prop_assert!(plan.halo >= post_halo);

        let expected_src_halo = roundup16(pre_halo);
        let mut out_area = 0u64;

        for mt in &mapped {
            out_area += u64::from(mt.tile.core.w) * u64::from(mt.tile.core.h);
            prop_assert_eq!(mt.source_halo, expected_src_halo);
            prop_assert!(roi_contains(mt.source_roi, mt.n17_source_roi));
            prop_assert!(mt.source_roi.x + mt.source_roi.w <= src_w);
            prop_assert!(mt.source_roi.y + mt.source_roi.h <= src_h);

            // Check that corners & center of tile.with_halo map inside n17_source_roi when valid.
            let r = mt.tile.with_halo;
            let samples = [
                [f64::from(r.x) + 0.5, f64::from(r.y) + 0.5],
                [f64::from(r.x + r.w) - 0.5, f64::from(r.y) + 0.5],
                [f64::from(r.x) + 0.5, f64::from(r.y + r.h) - 0.5],
                [f64::from(r.x + r.w) - 0.5, f64::from(r.y + r.h) - 0.5],
                [f64::from(r.x) + f64::from(r.w) * 0.5, f64::from(r.y) + f64::from(r.h) * 0.5],
            ];
            for v in samples {
                if let Some(s) = map.view_to_source(v) {
                    let sx = s[0].floor().clamp(0.0, f64::from(src_w - 1));
                    let sy = s[1].floor().clamp(0.0, f64::from(src_h - 1));
                    let rx0 = f64::from(mt.n17_source_roi.x);
                    let rx1 = f64::from(mt.n17_source_roi.x + mt.n17_source_roi.w);
                    let ry0 = f64::from(mt.n17_source_roi.y);
                    let ry1 = f64::from(mt.n17_source_roi.y + mt.n17_source_roi.h);
                    prop_assert!(
                        sx >= rx0 && sx < rx1 && sy >= ry0 && sy < ry1,
                        "source point ({sx}, {sy}) outside n17_source_roi {:?}",
                        mt.n17_source_roi
                    );
                }
            }
        }
        prop_assert_eq!(out_area, u64::from(out_w) * u64::from(out_h));
    }
}
