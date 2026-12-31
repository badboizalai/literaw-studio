//! SPEC-M06 T-M06-07 — N04R through the shared Develop executor.
#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

mod export_util;

use std::cell::Cell;
use std::sync::{Arc, Once};

use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, SRGB, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::compare::SourceFrame;
use literaw_core::export::{ExportRender, ExportSource, RowInfo, RowSink, SinkErr, TileExporter};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx,
};
use literaw_core::nodes::denoise::NoiseModel;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::{LinearImage, PreviewPyramid, downsample2x};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tracing::Subscriber;
use tracing::span::{Attributes, Id};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

thread_local! { static PATCH_RUNS: Cell<usize> = const { Cell::new(0) }; }

struct CountPatches;

impl<S: Subscriber> Layer<S> for CountPatches {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        if attrs.metadata().name() == "heal.patch.compute" {
            PATCH_RUNS.set(PATCH_RUNS.get() + 1);
        }
    }
}

fn count_patches() -> usize {
    PATCH_RUNS.replace(0)
}

fn fixture(w: u32, h: u32, pattern: impl Fn(u32, u32) -> f32) -> LinearImage {
    LinearImage {
        w,
        h,
        data: (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let v = pattern(x, y);
                [v, v, v, 1.0]
            })
            .collect(),
    }
}

fn executor(w: u32) -> Arc<DevelopExecutor> {
    Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: literaw_core::graph::SourceColor::WorkingRgb,
                long_edge_l0: w,
                noise_model: Some(NoiseModel {
                    a: [1e-4; 3],
                    b: [1e-6; 3],
                    wb: [1.0; 3],
                    valid_bins: [10; 3],
                    fallback: false,
                    impl_version: "test".into(),
                }),
                cfa: None,
                lut_loader: None,
            },
            Arc::new(MemoryNodeCache::new(CacheBudget {
                cpu_bytes: 64 << 20,
                gpu_bytes: 0,
            })),
        )
        .unwrap(),
    )
}

fn params() -> DevelopParams {
    let mut params = DevelopParams::default();
    params.denoise.chroma = 0;
    params.sharpen.amount = 0;
    params
}

fn ctx() -> RenderCtx {
    RenderCtx {
        source_fast_hash: "n04r synthetic".into(),
        decoder_version: "test".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

fn output() -> Arc<OutputTransform> {
    Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .unwrap(),
    )
}

fn clone_op(index: u32, center: [f64; 2], offset: [f64; 2], radius: f64) -> Value {
    json!({
        "id": format!("{index:026}"),
        "mode": "clone",
        "shape": { "kind": "spot", "c": center, "r": radius },
        "feather": 50,
        "opacity": 1,
        "enabled": true,
        "source": { "offset": offset, "picked": "manual" },
    })
}

fn lens() -> LensResolved {
    LensResolved {
        distortion: DistortionModel::Poly3 { k1: 0.19 },
        tca: TcaModel::None,
        vignette: None,
        r_norm_px: 104.0,
        r_norm_vig_px: 104.0,
        s_dist: 1.0,
        v_vig: 0.0,
        s_auto: 1.0,
    }
}

// TC-INT-HEAL-002
#[test]
fn patch_spans_track_only_upstream_and_spatial_dependencies() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(CountPatches))
            .unwrap();
    });
    let img = fixture(192, 128, |x, y| 0.15 + ((x + 3 * y) % 23) as f32 / 50.0);
    let exec = executor(img.w);
    let ctx = ctx();
    let cancel = CancellationToken::new();
    let output = output();
    let src = SourceFrame {
        size: (img.w, img.h),
        exif: 8,
        focal_35mm: None,
    };
    let mut params = params();
    // EXIF 8 maps (O.x, O.y) to (1 - O.y, O.x) in S.
    let op = |i, x, dx: f64| clone_op(i, [0.25, 1.0 - x / 192.0], [0.0, -dx / 192.0], 4.0 / 192.0);
    params.heal.ops = vec![
        op(0, 20.0, 0.0),
        op(1, 42.0, -22.0),
        op(2, 64.0, -22.0),
        op(3, 114.0, -22.0),
        op(4, 150.0, 0.0),
    ];
    for i in 5..20 {
        params.heal.ops.push(clone_op(
            i,
            [0.75, 1.0 - f64::from(i - 4) * 11.0 / 192.0],
            [0.0, 0.0],
            3.0 / 192.0,
        ));
    }
    let render = |p: &DevelopParams, distortion| {
        let map = GeomMap::of_image(&p.geometry, &src, distortion);
        exec.render_linear(
            &img,
            &PreviewRequest {
                params: p,
                map: &map,
                ctx: &ctx,
                session: "cache",
                level: 0,
                quality: Quality::Export,
                pyramid_gen: 0,
                output: Some(Arc::clone(&output)),
                cancel: &cancel,
            },
        )
        .unwrap();
        count_patches()
    };
    assert_eq!(render(&params, None), 20);
    for i in 0..50 {
        params.exposure.ev = f32::from(i) / 50.0;
        params.hsl.red.s = i;
        params.curve.lift_blacks = i;
        params.geometry.rotate = 90 * u16::try_from(i % 4).unwrap();
        params.geometry.flip_h = i % 2 == 0;
        params.geometry.crop.w = 0.85;
        params.geometry.crop.angle = f32::from(i) / 30.0;
        assert_eq!(render(&params, Some(lens())), 0, "downstream edit {i}");
    }
    params.denoise.luma = 20;
    assert_eq!(render(&params, None), 20);
    // Moving op 0 affects ops 1/2 through its old ROI, and op 3 through its new ROI.
    params.heal.ops[0] = op(0, 92.0, 0.0);
    assert_eq!(render(&params, None), 4);
    assert_eq!(render(&params, None), 0);
}

// TC-UNIT-HEAL-002
#[test]
fn exif_eight_clone_centroid_follows_lens_and_view() {
    let img = fixture(192, 128, |x, _| if x >= 105 { 0.8 } else { 0.08 });
    let exec = executor(img.w);
    let mut params = params();
    params.geometry.flip_h = true;
    let map = GeomMap::of_image(
        &params.geometry,
        &SourceFrame {
            size: (img.w, img.h),
            exif: 8,
            focal_35mm: None,
        },
        Some(lens()),
    );
    let target = [48.5, 42.5];
    let mut request = PreviewRequest {
        params: &params,
        map: &map,
        ctx: &ctx(),
        session: "exif",
        level: 0,
        quality: Quality::Export,
        pyramid_gen: 0,
        output: Some(output()),
        cancel: &CancellationToken::new(),
    };
    let before = exec.render_linear(&img, &request).unwrap();
    let mut edited = params.clone();
    edited.heal.ops = vec![clone_op(
        1,
        [target[1] / 128.0, 1.0 - target[0] / 192.0],
        [0.0, -84.0 / 192.0],
        8.0 / 192.0,
    )];
    request.params = &edited;
    let after = exec.render_linear(&img, &request).unwrap();
    let mut centroid = [0.0; 2];
    let mut weight = 0.0;
    for (i, (a, b)) in after
        .rgba8
        .chunks_exact(4)
        .zip(before.rgba8.chunks_exact(4))
        .enumerate()
    {
        let delta = f64::from(a[0].saturating_sub(b[0]));
        let x = (i % after.width as usize) as f64 + 0.5;
        let y = (i / after.width as usize) as f64 + 0.5;
        centroid[0] += delta * x;
        centroid[1] += delta * y;
        weight += delta;
    }
    assert!(weight > 1000.0, "clone must change the rendered pixels");
    let expected = map.source_to_view(target).unwrap();
    let error = (centroid[0] / weight - expected[0]).hypot(centroid[1] / weight - expected[1]);
    eprintln!("TC-UNIT-HEAL-002 centroid error {error:.4} px");
    assert!(error <= 0.5);
}

#[derive(Default)]
struct Rows(Vec<u8>);

impl RowSink for Rows {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, bytes: &[u8]) -> Result<(), SinkErr> {
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        self.0.clear();
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

fn lab(rgb: &[u8]) -> [f64; 3] {
    let linear = [rgb[0], rgb[1], rgb[2]].map(|v| Transfer::Srgb.decode(f64::from(v) / 255.0));
    xyz_to_lab(
        mat_vec(&SRGB.rgb_to_xyz().unwrap(), linear),
        D65_XY.to_xyz().unwrap(),
    )
}

fn max_delta_e(a: &[u8], b: &[u8], stride: usize) -> f64 {
    assert_eq!(a.len(), b.len());
    a.chunks_exact(stride)
        .zip(b.chunks_exact(stride))
        .map(|(a, b)| {
            if a == b {
                0.0
            } else {
                delta_e_2000(lab(a), lab(b))
            }
        })
        .fold(0.0, f64::max)
}

// TC-INT-HEAL-004
#[test]
fn distant_source_and_chained_clone_match_at_512_1024_and_full_width() {
    let Some((device, queue)) = export_util::gpu() else {
        eprintln!("TC-INT-HEAL-004 skipped: no wgpu adapter");
        return;
    };
    let img = Arc::new(fixture(1152, 160, |x, y| {
        0.1 + ((x / 11 + y / 7) % 19) as f32 / 38.0
    }));
    let mut params = params();
    let op = |i, x, dx: f64, r| {
        clone_op(
            i,
            [80.5 / 160.0, 1.0 - x / 1152.0],
            [0.0, -dx / 1152.0],
            r / 1152.0,
        )
    };
    let mut heal = op(3, 306.5, 716.0, 10.0);
    heal["mode"] = json!("heal");
    params.heal.ops = vec![
        op(1, 510.5, -400.0, 19.0),
        op(2, 1022.5, -512.0, 15.0),
        heal,
    ];
    let map = GeomMap::of_image(
        &params.geometry,
        &SourceFrame {
            size: (img.w, img.h),
            exif: 8,
            focal_35mm: None,
        },
        None,
    );
    let ctx = ctx();
    let output = output();
    let cancel = CancellationToken::new();
    let exporter = TileExporter::new(&device, &queue);
    let export = |params: &DevelopParams, tile| {
        // Cold cache for each tile size, particularly tiles whose sources lie outside the halo.
        let exec = executor(img.w);
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&img)),
            params.clone(),
            ctx.clone(),
            "export",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "export",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = Rows::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        sink.0
    };
    let unedited = export(&self::params(), 2048);
    let full = export(&params, 2048);
    assert!(max_delta_e(&full, &unedited, 3) > 1.0);
    for tile in [512, 1024] {
        let error = max_delta_e(&export(&params, tile), &full, 3);
        eprintln!("TC-INT-HEAL-004 tile {tile}: ΔE00 max {error:.5}");
        assert!(error <= 0.1);
    }
}

// TC-INT-HEAL-004
#[test]
fn settled_reuses_box_filtered_l0_patches() {
    let img = fixture(192, 128, |x, _| if x >= 139 { 0.7 } else { 0.1 });
    let mut edited = params();
    edited.heal.ops = vec![clone_op(1, [0.25, 0.5], [89.0 / 192.0, 0.0], 0.08)];
    let exec = executor(img.w);
    let mut pyramid = PreviewPyramid::new(img.w, img.h);
    pyramid.build_from(0, &img).unwrap();
    let map_l0 = export_util::identity((img.w, img.h));
    let map_l2 = export_util::identity(pyramid.dims(2));
    let mut req = PreviewRequest {
        params: &edited,
        map: &map_l0,
        ctx: &ctx(),
        session: "settled",
        level: 0,
        quality: Quality::Export,
        pyramid_gen: 0,
        output: Some(output()),
        cancel: &CancellationToken::new(),
    };
    exec.render_linear(&img, &req).unwrap();
    req.map = &map_l2;
    req.level = 2;
    req.quality = Quality::Settled;
    let settled = exec.render_preview(&pyramid, &req).unwrap();
    // Far inside the opaque spot: the L0 clone is exactly a 89 px translation.
    let mut reference = img.clone();
    for y in 56..72 {
        for x in 40..56 {
            reference.data[y * img.w as usize + x] = img.data[y * img.w as usize + x + 89];
        }
    }
    let expected = downsample2x(&downsample2x(&reference));
    let neutral = params();
    req.params = &neutral;
    let mut reference_ctx = ctx();
    reference_ctx.source_fast_hash.push_str(" reference");
    req.ctx = &reference_ctx;
    let reference = exec.render_linear(&expected, &req).unwrap();
    let i = 4 * (16 * settled.width as usize + 12);
    assert_eq!(&settled.rgba8[i..i + 4], &reference.rgba8[i..i + 4]);
}

// TC-UNIT-HEAL-002
#[test]
fn source_at_the_image_edge_is_exact_and_outside_is_rejected() {
    let img = fixture(192, 128, |_, _| 0.5);
    let exec = executor(img.w);
    let map = export_util::identity((img.w, img.h));
    let render = |params: &DevelopParams| {
        exec.render_linear(
            &img,
            &PreviewRequest {
                params,
                map: &map,
                ctx: &ctx(),
                session: "edge",
                level: 0,
                quality: Quality::Export,
                pyramid_gen: 0,
                output: Some(output()),
                cancel: &CancellationToken::new(),
            },
        )
    };
    let before = render(&params()).unwrap();
    for mode in ["clone", "heal"] {
        // Source disc [0, 16] px touches the left edge, half a pixel off the grid.
        let mut op = clone_op(1, [100.5 / 192.0, 0.5], [-92.5 / 192.0, 0.0], 8.0 / 192.0);
        op["mode"] = json!(mode);
        let mut edited = params();
        edited.heal.ops = vec![op.clone()];
        assert_eq!(render(&edited).unwrap().rgba8, before.rgba8, "{mode}");

        // Auto sources aren't bounds-checked by the params: never sample unrelated pixels.
        op["source"] = json!({ "offset": [-97.0 / 192.0, 0.0], "picked": "auto" });
        edited.heal.ops = vec![op];
        assert!(render(&edited).is_err(), "{mode}");
    }
}
