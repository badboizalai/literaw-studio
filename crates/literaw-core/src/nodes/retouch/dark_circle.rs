//! R02 dark-circle pass for N15, between `blemish` and the R03/R01 layers (DEC-074).
//! It reads the output of `blemish` through [`SkinInputs`], and the next pass can read
//! [`PreparedDarkCircle::render`] the same way.
#![allow(clippy::cast_possible_truncation)]

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use literaw_ai::{
    face::{
        Face,
        regions::{SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
    },
    parsing::{MaskClass, smoothstep},
};
use literaw_color::oklab::OklabWork;
use literaw_retouch::{
    blemish::DarkCircleParams,
    skin::{
        SkinParamsError,
        bands::prepare_roi,
        dark_circle::{apply_dark_circle, cheek_references, low_band},
    },
};

use super::skin::{
    Bands, SkinError, SkinInputs, SkinTarget, crop, intersect, level_scale, native_width, pack_f16,
    project, rows,
};
use crate::{
    graph::{CacheKey, Roi},
    mask::coord::RenderRegion,
};

const IMPL_VERSION: u32 = 1;
const CACHE_ENTRIES: usize = 8;
/// Smallest face R02 works on (REQ-R02-20).
const MIN_FACE_WIDTH: f32 = 96.0;

/// One document layer. The L0 window encloses the face skin and its margin in S,
/// as for [`super::skin::SkinEdit`].
#[derive(Clone, Copy)]
pub struct DarkCircleEdit<'a> {
    pub face: &'a Face,
    pub params: &'a DarkCircleParams,
    pub canonical_roi: Roi,
    pub opacity: u8,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DarkCircleStatus {
    Inactive,
    Applied,
    /// The face has no skin plane in the analysis.
    NoFace,
    FaceTooSmall,
    /// Neither cheek is reliable.
    NoReference,
}

/// Low bands on the canonical ROI and the cheek colours.
type FaceColors = (Bands, [[f32; 3]; 2]);
/// `None` is a cached `no_reference`.
type Measured = Option<Arc<FaceColors>>;

#[derive(Default)]
pub struct DarkCircleNode {
    cache: Mutex<VecDeque<(CacheKey, Measured)>>,
}

pub struct PreparedDarkCircle<'a> {
    source: SkinInputs<'a>,
    work: OklabWork,
    key: CacheKey,
    layers: Vec<Layer<'a>>,
    statuses: Vec<DarkCircleStatus>,
}

struct Layer<'a> {
    face: &'a Face,
    amount: u8,
    opacity: f32,
    measured: Arc<FaceColors>,
}

impl DarkCircleNode {
    /// Measure the cheeks and low bands from the input to each enabled layer.
    ///
    /// # Errors
    /// Invalid inputs, cancellation, or failure to read the source or masks.
    pub fn prepare<'a>(
        &self,
        source: SkinInputs<'a>,
        edits: &[DarkCircleEdit<'a>],
    ) -> Result<PreparedDarkCircle<'a>, SkinError> {
        let mut result = PreparedDarkCircle {
            source,
            work: OklabWork::new()?,
            key: source.input_key,
            layers: Vec::new(),
            statuses: Vec::with_capacity(edits.len()),
        };
        for edit in edits {
            let status = self.prepare_edit(&mut result, edit)?;
            result.statuses.push(status);
        }
        source.check_cancel()?;
        Ok(result)
    }

    fn prepare_edit<'a>(
        &self,
        result: &mut PreparedDarkCircle<'a>,
        edit: &DarkCircleEdit<'a>,
    ) -> Result<DarkCircleStatus, SkinError> {
        result.source.check_cancel()?;
        let (face, amount) = (edit.face, edit.params.amount);
        for (value, name) in [(amount, "amount"), (edit.opacity, "opacity")] {
            if value > 100 {
                return Err(SkinParamsError::OutOfRange(name).into());
            }
        }
        if !edit.enabled || edit.opacity == 0 || amount == 0 {
            return Ok(DarkCircleStatus::Inactive);
        }
        if face.quality.too_small || face.face_w_px < MIN_FACE_WIDTH {
            return Ok(DarkCircleStatus::FaceTooSmall);
        }
        let Some((analysis, plane)) = result.source.analysis.and_then(|analysis| {
            let plane = analysis
                .masks
                .plane(MaskClass::FaceSkin, Some(&face.face_id))?;
            Some((analysis, plane))
        }) else {
            return Ok(DarkCircleStatus::NoFace);
        };
        if plane.low_confidence || face.landmarks.is_none() {
            return Ok(DarkCircleStatus::NoReference);
        }
        if !face.face_w_px.is_finite() {
            return Err(SkinError::Region);
        }

        let region = result.source.canonical_region(edit.canonical_roi)?;
        let patches = [SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT].map(|ids| patch(result, face, ids));
        let mut hash = blake3::Hasher::new();
        hash.update(b"n15-r02-dark-circle")
            .update(&IMPL_VERSION.to_le_bytes())
            .update(&result.key.0)
            .update(&analysis.key)
            .update(&face.face_id.0.to_le_bytes());
        for n in [
            u32::from(region.level),
            region.x,
            region.y,
            region.w,
            region.h,
            native_width(face).to_bits(),
        ] {
            hash.update(&n.to_le_bytes());
        }
        for patch in &patches {
            hash.update(&[u8::from(patch.is_empty())]);
            for v in patch.as_flattened() {
                hash.update(&v.to_le_bytes());
            }
        }
        let key = CacheKey(*hash.finalize().as_bytes());
        let cached = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(cached, _)| *cached == key)
            .map(|(_, measured)| measured.clone());
        let measured = if let Some(measured) = cached {
            measured
        } else {
            let measured = measure(result, face, region, &patches)?.map(Arc::new);
            result.source.check_cancel()?;
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            cache.push_front((key, measured.clone()));
            cache.truncate(CACHE_ENTRIES);
            measured
        };
        let Some(measured) = measured else {
            return Ok(DarkCircleStatus::NoReference);
        };

        let mut hash = blake3::Hasher::new();
        hash.update(b"n15-r02-dark-circle-output")
            .update(&key.0)
            .update(&[amount, edit.opacity]);
        result.key = CacheKey(*hash.finalize().as_bytes());
        result.layers.push(Layer {
            face,
            amount,
            opacity: f32::from(edit.opacity) / 100.0,
            measured,
        });
        Ok(DarkCircleStatus::Applied)
    }
}

impl PreparedDarkCircle<'_> {
    /// Statuses in document order.
    #[must_use]
    pub fn statuses(&self) -> &[DarkCircleStatus] {
        &self.statuses
    }

    /// Identity of the edited image before choosing a level or ROI.
    #[must_use]
    pub fn key(&self) -> CacheKey {
        self.key
    }

    /// Render a destination tile. The bands come from the canonical ROI, so no halo is needed.
    ///
    /// # Errors
    /// Invalid region, failure to read source data or a mask, or cancellation.
    pub fn render(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> {
        let frame = self.source.validate_region(region)?;
        let mut pixels = self.source.rgb(region)?;
        for layer in &self.layers {
            let (bands, references) = &*layer.measured;
            let Some(window) = intersect(region, project(bands.source, region.level, frame)) else {
                continue;
            };
            let Some(mut alpha) = self.eye_alpha(layer.face, window)? else {
                continue;
            };
            let mut tile = crop(&pixels, region, window);
            for (alpha, pixel) in alpha.iter_mut().zip(&tile) {
                if !pixel.iter().all(|v| v.is_finite()) {
                    *alpha = [0.0; 2];
                }
            }
            let low: Vec<_> = (window.y..window.y + window.h)
                .flat_map(|y| (window.x..window.x + window.w).map(move |x| [x, y]))
                .map(|at| {
                    let [l, a, b, _] = bands.sample(window.level, at);
                    [l, a, b]
                })
                .collect();
            apply_dark_circle(
                &self.work,
                &mut tile,
                &low,
                &alpha,
                *references,
                layer.amount,
                layer.opacity,
            );
            for (src, row) in tile
                .chunks_exact(window.w as usize)
                .zip(rows(region, window))
            {
                pixels[row].copy_from_slice(src);
            }
        }
        self.source.check_cancel()?;
        Ok(pixels)
    }

    /// Under-eye masks limited to this face's skin, which leaves the eye and lashes out.
    /// `None` when the window has no under-eye pixel.
    fn eye_alpha(
        &self,
        face: &Face,
        window: RenderRegion,
    ) -> Result<Option<Vec<[f32; 2]>>, SkinError> {
        let Some(analysis) = self.source.analysis else {
            return Ok(None);
        };
        let plane = |class| {
            let plane = analysis.mask_at(class, Some(&face.face_id), window, self.source.cancel);
            self.source.check_cancel()?;
            Ok::<_, SkinError>(plane?.1)
        };
        let (left, right) = (plane(MaskClass::UnderEyeL)?, plane(MaskClass::UnderEyeR)?);
        if left.iter().chain(&right).all(|&v| v == 0) {
            return Ok(None);
        }
        let skin = self.source.alpha(SkinTarget::Face(face), false, window)?;
        Ok(Some(
            left.into_iter()
                .zip(right)
                .zip(skin)
                .map(|((l, r), skin)| {
                    let support = smoothstep(0.3, 0.7, skin);
                    [l, r].map(|v| f32::from(v) / 255.0 * support)
                })
                .collect(),
        ))
    }
}

/// Cheek patch in S pixels at L0. Empty when a corner has no source position.
fn patch(input: &PreparedDarkCircle<'_>, face: &Face, ids: &[u16]) -> Vec<[f64; 2]> {
    let Some(points) = &face.landmarks else {
        return Vec::new();
    };
    ids.iter()
        .map(|&i| {
            let p = points[usize::from(i)];
            input.source.coords.o_to_s_l0([p.x, p.y])
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

fn measure(
    input: &PreparedDarkCircle<'_>,
    face: &Face,
    region: RenderRegion,
    patches: &[Vec<[f64; 2]>; 2],
) -> Result<Option<FaceColors>, SkinError> {
    let pixels = input.render(region)?;
    let skin = input.source.alpha(SkinTarget::Face(face), false, region)?;
    let (lab, support): (Vec<_>, Vec<_>) = pixels
        .iter()
        .zip(skin)
        .map(|(pixel, skin)| {
            if pixel.iter().all(|v| v.is_finite()) {
                let lab = input.work.from_work(pixel.map(f64::from));
                (lab.map(|v| v as f32), smoothstep(0.3, 0.7, skin))
            } else {
                ([0.0; 3], 0.0)
            }
        })
        .unzip();
    let scale = level_scale(region.level);
    let width = native_width(face) * scale;
    let channel = |c: usize| {
        let plane: Vec<_> = lab.iter().map(|p| p[c]).collect();
        prepare_roi(&plane, &support, region.w, region.h, width)
    };
    // All three share the support, hence the same crop and scale.
    let (Some(roi), Some(a), Some(b)) = (channel(0), channel(1), channel(2)) else {
        return Ok(None);
    };
    let lab: Vec<_> = roi
        .luminance
        .iter()
        .zip(a.luminance)
        .zip(b.luminance)
        .map(|((&l, a), b)| [l, a, b])
        .collect();
    let low = low_band(&lab, &roi.support, roi.width, roi.height, roi.face_width);

    let origin = [region.x + roi.x, region.y + roi.y];
    let patches = patches.each_ref().map(|patch| {
        patch
            .iter()
            .map(|p| {
                [0, 1]
                    .map(|k| ((p[k] * f64::from(scale) - f64::from(origin[k])) * roi.scale) as f32)
            })
            .collect::<Vec<_>>()
    });
    let size = [roi.width, roi.height];
    let patches = patches.each_ref().map(Vec::as_slice);
    Ok(
        cheek_references(&lab, &low, &roi.support, size, patches).map(|references| {
            let bands = Bands {
                source: RenderRegion {
                    x: origin[0],
                    y: origin[1],
                    w: roi.source_width,
                    h: roi.source_height,
                    ..region
                },
                size,
                scale: roi.scale,
                data: low
                    .into_iter()
                    .map(|[l, a, b]| [l, a, b, 0.0].map(pack_f16))
                    .collect(),
                sigma: [0.0; 3],
            };
            (bands, references)
        }),
    )
}

#[cfg(test)]
// Untouched pixels must match bit for bit.
#[allow(clippy::cast_precision_loss, clippy::float_cmp, clippy::unwrap_used)]
mod tests {
    use std::{
        collections::BTreeMap,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

    use literaw_ai::{
        face::{
            Affine2, FaceId, FaceQuality, Keypoints6, LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
        },
        parsing::{Capability, FaceMasks, MaskPlane, MaskSet, MaskSource},
    };
    use literaw_retouch::skin::{SkinLayer, SkinSmoothParams};
    use tokio_util::sync::CancellationToken;

    use super::{
        super::skin::{SkinEdit, SkinNode, SkinStatus},
        *,
    };
    use crate::{
        graph::develop::FeatureAnalysis,
        mask::{coord::CoordMap, stroke::GuideSource},
        params::mask::MaskError,
    };

    const W: u32 = 320;
    const H: u32 = 200;
    const FRAME: Roi = Roi {
        x: 0,
        y: 0,
        w: W,
        h: H,
    };

    struct Grid;

    impl CoordMap for Grid {
        fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
            let s = 2f32.powi(level.into());
            [x * s / W as f32, y * s / H as f32]
        }
        fn o_pixel_size(&self) -> [u32; 2] {
            [W, H]
        }
        fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
            Some([f64::from(u * W as f32), f64::from(v * H as f32)])
        }
    }

    impl GuideSource for Grid {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            panic!("polygon masks need no guide");
        }
    }

    fn region(level: u8) -> RenderRegion {
        RenderRegion {
            level,
            x: 0,
            y: 0,
            w: W >> level,
            h: H >> level,
        }
    }

    fn face(id: u64) -> Face {
        let mut points = Box::new(
            [Point3N {
                x: 0.5,
                y: 0.5,
                z: 0.0,
            }; LANDMARK_COUNT],
        );
        let corners = [[210.0, 110.0], [270.0, 115.0], [230.0, 165.0]];
        for (i, [x, y]) in corners.into_iter().enumerate() {
            for (ids, x) in [(SKIN_PATCH_LEFT, x), (SKIN_PATCH_RIGHT, W as f32 - x)] {
                let point = &mut points[usize::from(ids[i])];
                (point.x, point.y) = (x / W as f32, y / H as f32);
            }
        }
        Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: Some(points),
            iod_px: 140.0,
            face_w_px: 280.0,
            face_h_px: 280.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        }
    }

    /// Under-eye boxes at y 60..90. Skin starts at `y = 64`, below the eye.
    fn analysis(confidence: f32, skin: impl Fn(u32, u32) -> bool) -> FeatureAnalysis {
        let plane = |inside: &dyn Fn(u32, u32) -> bool| {
            let data: Vec<u8> = (0..H)
                .flat_map(|y| (0..W).map(move |x| [x, y]))
                .map(|[x, y]| u8::from(inside(x, y)) * 255)
                .collect();
            let to_analysis = Affine2 {
                m: [[1.0 / W as f32, 0.0, 0.0], [0.0, 1.0 / H as f32, 0.0]],
            };
            let source = MaskSource::Polygon;
            MaskPlane::new(W, H, to_analysis, data.into(), confidence, source)
        };
        let eye = |from: u32| move |x, y| (60..90).contains(&y) && (from..from + 60).contains(&x);
        FeatureAnalysis {
            key: *blake3::hash(&confidence.to_le_bytes()).as_bytes(),
            source_size_l0: [W, H],
            coords: Arc::new(Grid),
            guide: Arc::new(Grid),
            masks: Arc::new(MaskSet {
                capability: Capability::Reduced,
                faceset_hash: [0; 32],
                mask_w: W,
                mask_h: H,
                global: BTreeMap::default(),
                faces: vec![FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (MaskClass::FaceSkin, plane(&|x, y| y >= 64 && skin(x, y))),
                        (MaskClass::UnderEyeL, plane(&eye(200))),
                        (MaskClass::UnderEyeR, plane(&eye(60))),
                    ]
                    .into(),
                }],
                face_owner: None,
                models: Vec::new(),
                impl_version: 1,
            }),
            faces: Vec::new(),
        }
    }

    /// Skin with a dark band across y 50..100. Only its rows vary, so levels agree.
    fn image(r: RenderRegion) -> Vec<[f32; 3]> {
        let step = f32::from(1u8 << r.level);
        (r.y..r.y + r.h)
            .flat_map(|y| {
                let v = (y as f32 + 0.5) * step;
                let dark = smoothstep(50.0, 70.0, v) * (1.0 - smoothstep(80.0, 105.0, v));
                let k = 1.0 - 0.35 * dark;
                (0..r.w).map(move |_| [0.42 * k, 0.29 * k, 0.22 * k])
            })
            .collect()
    }

    fn inputs<'a>(
        analysis: &'a FeatureAnalysis,
        read_rgb: &'a (dyn Fn(RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> + Sync),
        cancel: &'a CancellationToken,
    ) -> SkinInputs<'a> {
        SkinInputs {
            frame: [W, H],
            input_key: CacheKey([1; 32]),
            analysis: Some(analysis),
            coords: &Grid,
            read_rgb,
            cancel,
        }
    }

    fn edit<'a>(face: &'a Face, params: &'a DarkCircleParams) -> DarkCircleEdit<'a> {
        DarkCircleEdit {
            face,
            params,
            canonical_roi: FRAME,
            opacity: 100,
            enabled: true,
        }
    }

    // TC-UNIT-SKIN-041
    #[test]
    fn lifts_only_skin_under_the_eyes_and_matches_across_tiles_and_levels() {
        let analysis = analysis(1.0, |_, _| true);
        let cancel = CancellationToken::new();
        let reads = AtomicUsize::new(0);
        let read_rgb = |r| {
            reads.fetch_add(1, Relaxed);
            Ok(image(r))
        };
        let (face, strong, weak) = (
            face(1),
            DarkCircleParams { amount: 100 },
            DarkCircleParams { amount: 40 },
        );
        let node = DarkCircleNode::default();
        let source = inputs(&analysis, &read_rgb, &cancel);
        let prepared = node.prepare(source, &[edit(&face, &strong)]).unwrap();
        assert_eq!(prepared.statuses(), &[DarkCircleStatus::Applied]);
        assert_eq!(reads.load(Relaxed), 1);

        let (before, full) = (image(region(0)), prepared.render(region(0)).unwrap());
        let at = |x: u32, y: u32| (y * W + x) as usize;
        for x in [90, 230] {
            assert!(full[at(x, 78)][1] > 1.2 * before[at(x, 78)][1]);
            assert_eq!(full[at(x, 61)], before[at(x, 61)], "eye above the skin");
        }
        for p in [at(160, 78), at(90, 130)] {
            assert_eq!(full[p], before[p], "outside the under-eye masks");
        }

        let mut tiled = vec![[0.0; 3]; full.len()];
        for (x, y) in [(0, 0), (101, 0), (0, 77), (101, 77)] {
            let tile = RenderRegion {
                level: 0,
                x,
                y,
                w: if x == 0 { 101 } else { W - 101 },
                h: if y == 0 { 77 } else { H - 77 },
            };
            let pixels = prepared.render(tile).unwrap();
            for (src, row) in pixels
                .chunks_exact(tile.w as usize)
                .zip(rows(region(0), tile))
            {
                tiled[row].copy_from_slice(src);
            }
        }
        assert_eq!(tiled, full);

        let half = prepared.render(region(1)).unwrap();
        for (x, y) in [(90, 78), (230, 80)] {
            let fine = full[at(x, y)][1];
            let coarse = half[(y / 2 * (W / 2) + x / 2) as usize][1];
            assert!((fine - coarse).abs() < 0.01, "{fine} at L0, {coarse} at L1");
        }

        // A new amount reuses the measured cheeks but is a different image.
        reads.store(0, Relaxed);
        let other = node.prepare(source, &[edit(&face, &weak)]).unwrap();
        assert_eq!(reads.load(Relaxed), 0);
        assert_ne!(other.key(), prepared.key());

        // R01 then reads this layer as its input.
        let read_edited = |r| prepared.render(r);
        let smooth = SkinLayer::SkinSmooth(Some(SkinSmoothParams::default()));
        let skin = SkinNode::default();
        let chained = skin
            .prepare(
                SkinInputs {
                    input_key: prepared.key(),
                    read_rgb: &read_edited,
                    ..source
                },
                &[SkinEdit {
                    layer: &smooth,
                    target: SkinTarget::Face(&face),
                    canonical_roi: FRAME,
                    opacity: 100,
                    enabled: true,
                    automatic: false,
                }],
            )
            .unwrap();
        assert!(matches!(chained.statuses()[0], SkinStatus::Applied { .. }));
        let pixels = chained.render(region(0), false).unwrap().pixels;
        assert!(pixels[at(90, 78)][1] > 1.2 * before[at(90, 78)][1]);
    }

    // TC-UNIT-SKIN-041
    #[test]
    fn skipped_layers_keep_every_bit_and_the_key() {
        let cancel = CancellationToken::new();
        let read_rgb = |r| Ok(image(r));
        let params = DarkCircleParams { amount: 100 };
        let (good, missing) = (face(1), face(2));
        let mut small = face(1);
        small.face_w_px = 90.0;
        let mut blind = face(1);
        blind.landmarks = None;

        let clear = analysis(1.0, |_, _| true);
        let no_cheeks = analysis(1.0, |_, y| y < 100);
        let low = analysis(0.2, |_, _| true);
        let off = DarkCircleEdit {
            enabled: false,
            ..edit(&good, &params)
        };
        for (analysis, edit, status) in [
            (&clear, off, DarkCircleStatus::Inactive),
            (&clear, edit(&missing, &params), DarkCircleStatus::NoFace),
            (
                &clear,
                edit(&small, &params),
                DarkCircleStatus::FaceTooSmall,
            ),
            (&clear, edit(&blind, &params), DarkCircleStatus::NoReference),
            (
                &no_cheeks,
                edit(&good, &params),
                DarkCircleStatus::NoReference,
            ),
            (&low, edit(&good, &params), DarkCircleStatus::NoReference),
        ] {
            let node = DarkCircleNode::default();
            let source = inputs(analysis, &read_rgb, &cancel);
            let prepared = node.prepare(source, &[edit]).unwrap();
            assert_eq!(prepared.statuses(), &[status]);
            assert_eq!(prepared.key(), source.input_key);
            assert_eq!(prepared.render(region(0)).unwrap(), image(region(0)));
        }

        let invalid = DarkCircleParams { amount: 101 };
        let source = inputs(&clear, &read_rgb, &cancel);
        let node = DarkCircleNode::default();
        assert!(node.prepare(source, &[edit(&good, &invalid)]).is_err());
        cancel.cancel();
        assert!(matches!(
            node.prepare(source, &[edit(&good, &params)]),
            Err(SkinError::Cancelled)
        ));
    }
}
