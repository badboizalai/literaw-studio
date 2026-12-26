//! SPEC-M01 T-M01-06 — Auto Mask dùng guide trung tính A01.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::analysis::PyramidSource;
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::{CpuStrokes, GuideSource, StrokeRasterizer};
use literaw_core::mask::stroke_codec::{QPoint, encode_quantized};
use literaw_core::nodes::color_base::{ColorBaseSource, color_base_px};
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::params::mask::{MaskError, PressureMap, Stroke};
use literaw_core::params::{DevelopParams, WbMode};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};

const SIZE: (u32, u32) = (96, 65);
const EDGE: u32 = 48;
const RADIUS: f32 = 20.0;

fn frame(exif: u8) -> SourceFrame {
    SourceFrame {
        size: SIZE,
        exif,
        focal_35mm: None,
    }
}

fn dab(map: &GeomMap, center_s: [f32; 2]) -> Stroke {
    let [x, y] = map.s_to_o(0, center_s);
    Stroke {
        r: RADIUS / SIZE.0 as f32,
        flow: 0.9,
        density: 1.0,
        feather: 0.5,
        erase: false,
        auto_mask: true,
        pressure: PressureMap::None,
        pts: encode_quantized(
            &[QPoint {
                x: (x * 65535.0).round() as u16,
                y: (y * 65535.0).round() as u16,
                p: 255,
            }],
            false,
        )
        .unwrap(),
    }
}

const FULL: RenderRegion = RenderRegion {
    level: 0,
    x: 0,
    y: 0,
    w: SIZE.0,
    h: SIZE.1,
};

fn alpha(value: u16) -> f32 {
    f32::from(value) / 65535.0
}

// TC-UNIT-MASK-008 (AC-M01-07): biên đỏ/xanh và guide A01 độc lập với exposure/WB.
#[test]
fn neutral_guide_blocks_color_spill_and_ignores_develop() {
    let red = [0.35, 0.015, 0.02, 1.0];
    let blue = [0.015, 0.02, 0.35, 1.0];
    let l0 = LinearImage {
        w: SIZE.0,
        h: SIZE.1,
        data: (0..SIZE.1)
            .flat_map(|_| (0..SIZE.0).map(|x| if x < EDGE { red } else { blue }))
            .collect(),
    };
    let mut pyramid = PreviewPyramid::new(SIZE.0, SIZE.1);
    pyramid.build_from(0, &l0).unwrap();
    let neutral = DevelopParams::default();
    let mut edited = neutral.clone();
    edited.exposure.ev = 2.0;
    edited.wb.mode = WbMode::Custom;
    edited.wb.temp_k = 3200;
    edited.wb.tint = 45;
    let color = ColorBaseSource {
        model: CameraColorModel::new(
            MatrixSource::LibRawCamXyz,
            DngMatrices::from_libraw([
                [0.6722, -0.0635, -0.0963],
                [-0.4287, 1.2460, 0.2028],
                [-0.0908, 0.2162, 0.5668],
            ]),
        )
        .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: BaseEv::default(),
    };
    let before = color.resolve(&neutral).unwrap();
    let after = color.resolve(&edited).unwrap();
    let before = color_base_px([red[0], red[1], red[2]], &before);
    let after = color_base_px([red[0], red[1], red[2]], &after);
    assert!(before.iter().zip(after).any(|(a, b)| (a - b).abs() > 0.01));

    let source = frame(6);
    let map = GeomMap::of_image(&neutral.geometry, &source, None);
    let stroke = dab(&map, [EDGE as f32 - 0.3 * RADIUS, 32.5]);
    let render = |params: &DevelopParams, stroke: &Stroke, region| {
        let map = GeomMap::of_image(&params.geometry, &source, None);
        let guide = PyramidSource::new(&pyramid, Some(&l0), &map, "fixture", [0; 32]).unwrap();
        CpuStrokes::default()
            .rasterize(std::slice::from_ref(stroke), region, &map, Some(&guide))
            .unwrap()
    };
    let masked = render(&neutral, &stroke, FULL);
    let max_blue = |raster: &[u16]| {
        alpha(
            raster
                .chunks_exact(SIZE.0 as usize)
                .flat_map(|row| &row[EDGE as usize..])
                .copied()
                .max()
                .unwrap(),
        )
    };
    assert!(alpha(masked[32 * SIZE.0 as usize + 42]) > 0.8);
    let spill = max_blue(&masked);
    assert!(spill <= 0.05, "blue alpha = {spill}");
    assert_eq!(masked, render(&edited, &stroke, FULL));
    let plain = Stroke {
        auto_mask: false,
        ..stroke
    };
    assert!(max_blue(&render(&neutral, &plain, FULL)) > 0.5);
}

struct Ramp;

impl GuideSource for Ramp {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok((region.y..region.y + region.h)
            .flat_map(|_| {
                (region.x..region.x + region.w).map(move |x| {
                    if region.level == 2 {
                        [0.5, (x as f32 - 10.0) * 0.08, 0.0]
                    } else {
                        [0.5 + (x as f32 - 44.0) * 0.007, 0.08, 0.0]
                    }
                })
            })
            .collect())
    }
}

// TC-UNIT-MASK-008 (REQ-M01-09): c_ref song tuyến tại L2, Gaussian màu và gradient có halo.
#[test]
fn dab_uses_l2_color_and_render_level_gradient_even_in_a_single_pixel_roi() {
    let map = GeomMap::of_image(&DevelopParams::default().geometry, &frame(1), None);
    let stroke = dab(&map, [44.0, 32.5]);
    let render = |region| {
        CpuStrokes::default()
            .rasterize(std::slice::from_ref(&stroke), region, &map, Some(&Ramp))
            .unwrap()
    };
    let pixel = render(RenderRegion {
        x: 44,
        y: 32,
        w: 1,
        h: 1,
        ..FULL
    })[0];
    assert_eq!(pixel, render(FULL)[32 * SIZE.0 as usize + 44]);

    // L2: a_ref = 0.04. L0: Δa = 0.04, |∇L|·r = 0.007·20 = 0.14.
    let expected = 0.9 * (-0.5_f32).exp() * 0.5;
    assert!((alpha(pixel) - expected).abs() <= 1.0 / 1024.0);
}
