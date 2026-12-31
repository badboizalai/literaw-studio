//! SPEC-L03 T-L03-03 — lưới `ViewCoordMap` và dirty N16 theo hình học (contracts/effects-math.md §2).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::unwrap_used
)]

use std::sync::Arc;

use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{NodeId, PathToNodeMap, PipelineGraph, Purpose, Roi, default_registry};
use literaw_core::nodes::effects::coords::ViewCoordMap;
use literaw_core::nodes::effects::cpu_ref::{EffectsFrame, apply};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::{Effects, Geometry, SourceKind, params_schema};

const SIZE: (u32, u32) = (6000, 4000);

fn lens(size: (u32, u32), k1: f64, tca: TcaModel) -> LensResolved {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    let distortion = DistortionModel::Poly3 { k1 };
    LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    }
}

/// Crop lệch tâm + xoay.
fn geometry() -> Geometry {
    let mut g = Geometry::default();
    g.crop.x = 0.05;
    g.crop.y = 0.2;
    g.crop.w = 0.6;
    g.crop.h = 0.55;
    g.crop.angle = 7.5;
    g
}

fn geom_map(geometry: &Geometry, exif: u8, lens: Option<LensResolved>) -> GeomMap {
    let source = SourceFrame {
        size: SIZE,
        exif,
        focal_35mm: None,
    };
    GeomMap::of_image(geometry, &source, lens)
}

/// Điểm S không trùng nút lưới, phủ cả biên.
fn samples() -> impl Iterator<Item = [f64; 2]> {
    (0..=199).flat_map(|j| {
        (0..=199).map(move |i| {
            [
                f64::from(i) / 199.0 * f64::from(SIZE.0),
                f64::from(j) / 199.0 * f64::from(SIZE.1),
            ]
        })
    })
}

fn max_error(coords: &ViewCoordMap, map: &GeomMap) -> f64 {
    samples()
        .map(
            |s| match (coords.source_to_view(s), map.source_to_view(s)) {
                (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]),
                (None, None) => 0.0,
                _ => f64::INFINITY,
            },
        )
        .fold(0.0, f64::max)
}

// TC-UNIT-FX-003: lưới so bản đồ chính xác ≤ 0,5 px L0.
#[test]
fn grid_matches_exact_map_within_half_pixel() {
    for (exif, k1) in [(1, 0.0), (1, 0.1), (1, -0.1), (6, 0.1), (3, -0.1)] {
        let map = geom_map(&geometry(), exif, Some(lens(SIZE, k1, TcaModel::None)));
        let coords = ViewCoordMap::new(&map);
        let unusable = coords.data.iter().filter(|v| v[0].is_nan()).count();
        // k1 < 0: góc ảnh nằm ngoài nếp gập nên không có V.
        assert_eq!(unusable > 0, k1 < 0.0, "exif {exif} k1 {k1}");
        assert!(unusable < coords.data.len() / 2, "{unusable} nodes");
        assert_eq!(coords.data.len(), 129 * 129);
        assert_eq!(
            coords.view_size_px,
            [map.out_size.0 as f32, map.out_size.1 as f32]
        );
        let error = max_error(&coords, &map);
        assert!(error <= 0.5, "exif {exif} k1 {k1}: {error} px");
    }
}

// TC-UNIT-FX-003: lưới không dùng được → ánh xạ chính xác; điểm `None` vẫn là `None`.
#[test]
fn unusable_grid_falls_back_to_exact_map() {
    let map = geom_map(
        &Geometry::default(),
        1,
        Some(lens(SIZE, -0.6, TcaModel::None)),
    );
    let coords = ViewCoordMap::new(&map);
    assert!(coords.data.iter().any(|v| v[0].is_nan()));
    assert!(samples().any(|s| map.source_to_view(s).is_none()));
    assert!(max_error(&coords, &map) <= 0.5);
}

// TC-UNIT-FX-003: điểm ảnh cuối của mức pyramid lẻ (vượt nhẹ W_S) vẫn có tọa độ V.
#[test]
fn partial_pyramid_pixel_is_clamped_to_the_source() {
    let coords = ViewCoordMap::new(&geom_map(&Geometry::default(), 1, None));
    let edge = [f64::from(SIZE.0), f64::from(SIZE.1)];
    assert_eq!(
        coords.source_to_view([edge[0] + 4.0, edge[1] + 4.0]),
        coords.source_to_view(edge)
    );
}

// TC-UNIT-FX-003: tile dùng gốc toàn ảnh.
#[test]
fn tile_uses_full_image_origin() {
    let size = (96, 64);
    let source = SourceFrame {
        size,
        exif: 1,
        focal_35mm: None,
    };
    let map = GeomMap::of_image(&geometry(), &source, Some(lens(size, 0.1, TcaModel::None)));
    let coords = ViewCoordMap::new(&map);
    let lookup = |s| coords.source_to_view(s);
    let mut e = Effects::default();
    e.vignette.amount = -80;
    e.grain.amount = 100;
    e.grain.size = 100;
    let run = |roi: Roi| {
        let x0: Arc<[f32]> = vec![0.2_f32; (roi.w * roi.h * 3) as usize].into();
        let frame = EffectsFrame {
            roi,
            level: 0,
            source_size: size,
            view_size: map.out_size,
            resize_scale: 1.0,
            source_fast_hash: "b3:00112233445566778899aabbccddeeff",
            source_to_view: &lookup,
        };
        apply(&x0, &e, &frame, None).unwrap().pixels
    };
    let full = run(Roi {
        x: 0,
        y: 0,
        w: size.0,
        h: size.1,
    });
    let tile = run(Roi {
        x: 40,
        y: 24,
        w: 32,
        h: 16,
    });
    for y in 0..16 {
        let start = ((y + 24) * size.0 as usize + 40) * 3;
        assert_eq!(
            full[start..start + 96],
            tile[y * 96..(y + 1) * 96],
            "row {y}"
        );
    }
}

fn key(geometry: &Geometry, exif: u8, lens: Option<LensResolved>) -> [u8; 32] {
    ViewCoordMap::key(&geom_map(geometry, exif, lens))
}

// TC-UNIT-FX-003: đổi crop/distortion/orientation đổi khóa lưới.
#[test]
fn key_follows_effective_geometry() {
    let l = |k1| Some(lens(SIZE, k1, TcaModel::None));
    let base = key(&geometry(), 1, l(0.05));
    assert_eq!(base, key(&geometry(), 1, l(0.05)));
    let mut crop = geometry();
    crop.crop.w = 0.5;
    assert_ne!(base, key(&crop, 1, l(0.05)));
    assert_ne!(base, key(&geometry(), 6, l(0.05)));
    assert_ne!(base, key(&geometry(), 1, l(0.08)));
}

// TC-UNIT-FX-003: lens.ca không đổi lưới.
#[test]
fn lens_ca_does_not_change_the_grid() {
    let ca = TcaModel::Linear {
        k_r: 1.001,
        k_b: 0.999,
    };
    let off = geom_map(&geometry(), 1, Some(lens(SIZE, 0.1, TcaModel::None)));
    let on = geom_map(&geometry(), 1, Some(lens(SIZE, 0.1, ca.clone())));
    assert_eq!(ViewCoordMap::key(&off), ViewCoordMap::key(&on));
    assert_eq!(ViewCoordMap::new(&off).data, ViewCoordMap::new(&on).data);
    // CA bật mà không có distortion: cùng lưới như khi không có lens.
    let mut ca_only = lens(SIZE, 0.0, ca);
    ca_only.distortion = DistortionModel::None;
    ca_only.s_auto = 1.0;
    assert_eq!(
        key(&geometry(), 1, None),
        key(&geometry(), 1, Some(ca_only))
    );
}

// TC-UNIT-FX-003: đổi hình học invalidates N16 khi N16 đang dùng V hoặc D_V.
#[test]
fn geometry_change_dirties_active_n16() {
    let map = PathToNodeMap::from_schema(&params_schema());
    let graph =
        PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview).unwrap();
    let dirty =
        |path: &str, e: &Effects| graph.first_dirty_with_effects(&[path.to_string()], &map, e);
    let neutral = Effects::default();
    let mut active: [Effects; 4] = Default::default();
    active[0].grain.amount = 10;
    active[1].vignette.amount = -10;
    active[2].glow.amount = 10;
    active[3].halation.amount = 10;

    for path in [
        "/geometry/crop/w",
        "/geometry/orientation",
        "/lens/distortion",
    ] {
        assert_eq!(dirty(path, &neutral), Some(NodeId("N17")), "{path}");
        for e in &active {
            assert_eq!(dirty(path, e), Some(NodeId("N16")), "{path}");
        }
    }
    assert_eq!(dirty("/lens/ca", &active[0]), Some(NodeId("N17")));
    assert_eq!(dirty("/exposure/ev", &active[0]), Some(NodeId("N07")));
    assert_eq!(dirty("/nonexistent", &active[0]), None);
}
