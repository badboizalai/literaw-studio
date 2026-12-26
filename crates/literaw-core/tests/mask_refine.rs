//! T-M04-08 — A04 linear R8 reference, including absolute-coordinate halo sampling.

#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

use literaw_ai::face::{Affine2, AnalysisSource, FaceId};
use literaw_ai::parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource};
use literaw_core::analysis::mask_refine::MaskRefine;
use literaw_core::analysis::{PyramidSource, parsing::srgb8_image_to_oklab};
use literaw_core::geom::{CropRect, GeomMap, Orientation, frames::Homography};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::params::mask::MaskError;
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use tokio_util::sync::CancellationToken;

struct Rotate;
impl CoordMap for Rotate {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let step = 2f32.powi(level.into());
        [y * step / 21.0, 1.0 - x * step / 33.0]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [21, 33]
    }
}

struct Edge;
impl GuideSource for Edge {
    fn oklab(&self, r: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok((r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w)
                    .map(move |x| [0.5, if x + y < 23 { 0.06 } else { -0.08 }, y as f32 / 100.0])
            })
            .collect())
    }
}

struct NoGuide;
impl GuideSource for NoGuide {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        panic!("this plane must not request a guide")
    }
}

fn full(level: u8, w: u32, h: u32) -> RenderRegion {
    RenderRegion {
        level,
        x: 0,
        y: 0,
        w,
        h,
    }
}

fn set(plane: MaskPlane) -> MaskSet {
    MaskSet {
        capability: Capability::Full,
        faceset_hash: [0; 32],
        mask_w: plane.w,
        mask_h: plane.h,
        global: [(MaskClass::Hair, plane)].into(),
        faces: Vec::new(),
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    }
}

// TC-UNIT-PARSE-004 (A04, AC-M04-04): tile + halo and repeated full-frame are bit-identical.
#[test]
fn probability_tiles_equal_the_full_frame() {
    let plane = MaskPlane::new(
        7,
        11,
        Affine2 {
            m: [[1.0 / 7.0, 0.0, 0.0], [0.0, 1.0 / 11.0, 0.0]],
        },
        (0..77u8).map(|i| i.wrapping_mul(37)).collect(),
        1.0,
        MaskSource::Multiclass,
    );
    let mask_set = set(plane.clone());
    let cancel = CancellationToken::new();
    let refine = MaskRefine::new(&Rotate, [33, 21], &Edge);
    assert_eq!(refine.halo_px(&plane, 0), 7);
    let render = |r| {
        refine
            .mask_at(&mask_set, MaskClass::Hair, None, r, &cancel)
            .unwrap()
    };
    let whole = render(full(0, 33, 21));
    assert_eq!(whole, render(full(0, 33, 21)));
    let polygon = set(MaskPlane {
        source: MaskSource::Polygon,
        ..plane
    });
    assert_ne!(
        whole,
        refine
            .mask_at(&polygon, MaskClass::Hair, None, full(0, 33, 21), &cancel)
            .unwrap()
    );
    for y in (0..21).step_by(7) {
        for x in (0..33).step_by(8) {
            let (w, h) = (8.min(33 - x), 7.min(21 - y));
            let tile = render(RenderRegion {
                level: 0,
                x,
                y,
                w,
                h,
            });
            for row in 0..h as usize {
                let start = (y as usize + row) * 33 + x as usize;
                assert_eq!(
                    &tile[row * w as usize..][..w as usize],
                    &whole[start..][..w as usize]
                );
            }
        }
    }
}

struct UnitGrid(u32);
impl CoordMap for UnitGrid {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
        px.map(|p| p * 2f32.powi(level.into()) / self.0 as f32)
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [self.0; 2]
    }
}

// TC-UNIT-PARSE-004 (A04): select the face plane, respect its bounds, and skip guide for polygons.
#[test]
fn local_polygon_is_bilinear_and_zero_outside_its_affine() {
    let plane = MaskPlane::new(
        2,
        1,
        Affine2 {
            m: [[0.25, 0.0, 0.25], [0.0, 0.25, 0.25]],
        },
        [0, 255].into(),
        1.0,
        MaskSource::Polygon,
    );
    let mut masks = set(plane.clone());
    let face = FaceId(7);
    masks.faces.push(FaceMasks {
        face_id: face,
        planes: [(MaskClass::EyeL, plane)].into(),
    });
    let refine = MaskRefine::new(&UnitGrid(8), [8, 8], &NoGuide);
    let region = RenderRegion {
        y: 2,
        ..full(0, 8, 1)
    };
    let cancel = CancellationToken::new();
    assert_eq!(
        refine
            .mask_at(&masks, MaskClass::EyeL, Some(&face), region, &cancel)
            .unwrap(),
        [0, 0, 0, 64, 191, 255, 0, 0]
    );
    assert_eq!(
        refine
            .mask_at(&masks, MaskClass::EyeL, Some(&FaceId(3)), region, &cancel)
            .unwrap(),
        [0; 8]
    );
}

// TC-UNIT-PARSE-004 (A04): equal resolution preserves texels, coarser levels use a box mip.
#[test]
fn probability_downsamples_without_a_guide() {
    let plane = MaskPlane::new(
        3,
        3,
        Affine2 {
            m: [[1.0 / 3.0, 0.0, 0.0], [0.0, 1.0 / 3.0, 0.0]],
        },
        [0, 255, 40, 255, 0, 60, 10, 30, 75].into(),
        1.0,
        MaskSource::Segmenter,
    );
    let masks = set(plane);
    let refine = MaskRefine::new(&UnitGrid(3), [3, 3], &NoGuide);
    let cancel = CancellationToken::new();
    assert_eq!(
        refine
            .mask_at(&masks, MaskClass::Hair, None, full(0, 3, 3), &cancel)
            .unwrap(),
        [0, 255, 40, 255, 0, 60, 10, 30, 75]
    );
    assert_eq!(
        refine
            .mask_at(&masks, MaskClass::Hair, None, full(1, 2, 2), &cancel)
            .unwrap(),
        [128, 50, 20, 75]
    );
}

// TC-UNIT-PARSE-004 (A04): A01 neutral conversion at the requested level, independent of the tile.
#[test]
fn pyramid_guide_uses_a01_neutral_conversion() {
    let l0 = LinearImage {
        w: 8,
        h: 6,
        data: (0..48)
            .map(|i| [i as f32 / 200.0, 0.12, 0.22, 1.0])
            .collect(),
    };
    let Homography { h, h_inv } = Homography::IDENTITY;
    let map = GeomMap {
        src_size: (8, 6),
        out_size: (8, 6),
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    };
    let pyramid = PreviewPyramid::new(8, 6);
    let source = PyramidSource::new(&pyramid, Some(&l0), &map, "fixture", [0; 32]).unwrap();
    let image = source.analysis_image(8, &CancellationToken::new()).unwrap();
    let guide = srgb8_image_to_oklab(&image.rgb8);
    assert_eq!(source.oklab(full(0, 8, 6)).unwrap(), guide);
    assert_eq!(
        source
            .oklab(RenderRegion {
                x: 3,
                y: 2,
                ..full(0, 2, 2)
            })
            .unwrap(),
        [guide[19], guide[20], guide[27], guide[28]]
    );
}
