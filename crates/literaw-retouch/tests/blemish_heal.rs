#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::expect_used
)]

use std::cell::Cell;

use literaw_color::oklab::OklabWork;
use literaw_retouch::{
    blemish::{
        BlemishKind, BlemishProposal, BlemishSpot, SpotSource,
        apply::apply_spot,
        source::{FaceGrid, SourceFace, choose_source},
    },
    heal::{
        CancelToken, ClassicInpaintParams, CpuHealEngine, HealEngine, HealError, PoissonParams,
        RoiAlpha, RoiImage, SourcePickParams,
    },
    skin::gauss::fine_gaussian,
};

const SIZE: u32 = 144;
const W: usize = SIZE as usize;
const FACE_WIDTH: f32 = 600.0;
const R: f32 = 0.01;
const CENTER: [usize; 2] = [66, 66];
const EAST: [usize; 2] = [96, 66];
const SOUTH: [usize; 2] = [66, 96];
const WEST: [usize; 2] = [36, 66];
const NORTH: [usize; 2] = [66, 36];
const GRID: FaceGrid = FaceGrid {
    origin: [19, 28],
    size: [SIZE, SIZE],
    frame_size: [220, 190],
    face_width: FACE_WIDTH,
};

fn norm([x, y]: [usize; 2]) -> SpotSource {
    SpotSource {
        x: (x as f32 + GRID.origin[0] as f32 + 0.5) / GRID.frame_size[0] as f32,
        y: (y as f32 + GRID.origin[1] as f32 + 0.5) / GRID.frame_size[1] as f32,
    }
}

fn proposal(center: [usize; 2], id: &str) -> BlemishProposal {
    let SpotSource { x, y } = norm(center);
    BlemishProposal {
        id: id.into(),
        face_id: "681ba787ef299dab".into(),
        x,
        y,
        r: R,
        kind: BlemishKind::Acne,
        score: 1.0,
        keep_default: false,
        selected: true,
    }
}

fn distance(index: usize, [x, y]: [usize; 2]) -> f32 {
    (x.abs_diff(index % W) as f32).hypot(y.abs_diff(index / W) as f32)
}

fn source_skin() -> Vec<u8> {
    (0..W * W)
        .map(|i| {
            if [EAST, SOUTH, WEST, NORTH]
                .iter()
                .any(|&center| distance(i, center) <= 1.6 * R * FACE_WIDTH)
            {
                230
            } else {
                229
            }
        })
        .collect()
}

fn source_face<'a>(
    oklab: &'a [[f32; 3]],
    b1: &'a [f32],
    face_skin: &'a [u8],
    face_owner: &'a [u8],
    protect: &'a [u8],
) -> SourceFace<'a> {
    SourceFace {
        grid: GRID,
        oklab,
        b1,
        owner_index: 1,
        face_skin,
        face_owner,
        protect,
    }
}

fn assert_source(found: Option<SpotSource>, expected: [usize; 2]) {
    let found = found.expect("valid source");
    let expected = norm(expected);
    assert!((found.x - expected.x).abs() < 1e-6);
    assert!((found.y - expected.y).abs() < 1e-6);
}

// TC-UNIT-BLM-004
#[test]
fn rejects_entire_source_disk_on_wrong_face_protect_or_another_candidate() {
    let oklab = vec![[0.5, 0.03, 0.02]; W * W];
    let b1 = vec![0.5; W * W];
    let skin = source_skin();
    let mut owner = vec![1; W * W];
    let mut protect = vec![0; W * W];
    let target = proposal(CENTER, "target");
    let other = proposal([WEST[0] - 13, WEST[1]], "other");
    // A single bad pixel near the edge disqualifies each disk, even at alpha 1/255.
    owner[EAST[1] * W + EAST[0] + 9] = 2;
    protect[(SOUTH[1] + 9) * W + SOUTH[0]] = 1;
    let face = source_face(&oklab, &b1, &skin, &owner, &protect);
    assert_source(
        choose_source(&face, &target, &[target.clone(), other]),
        NORTH,
    );
}

// TC-UNIT-BLM-004
#[test]
fn tie_prefers_lowest_angle_and_cost_can_choose_a_different_source() {
    let mut oklab = vec![[0.5, 0.03, 0.02]; W * W];
    let mut b1 = vec![0.5; W * W];
    let skin = source_skin();
    let owner = vec![1; W * W];
    let protect = vec![0; W * W];
    let target = proposal(CENTER, "target");
    let face = source_face(&oklab, &b1, &skin, &owner, &protect);
    let first = choose_source(&face, &target, &[]);
    assert_source(first, EAST);
    assert_eq!(first, choose_source(&face, &target, &[]));

    for (i, lab) in oklab.iter_mut().enumerate() {
        if distance(i, EAST) < 10.0 {
            lab[1] += 0.06;
        }
        if distance(i, SOUTH) < 3.0 {
            b1[i] += (i % W) as f32 * 0.125 - 8.25;
        }
        if distance(i, WEST) < 3.0 {
            b1[i] += 0.04;
        }
    }
    let face = source_face(&oklab, &b1, &skin, &owner, &protect);
    assert_source(choose_source(&face, &target, &[]), NORTH);
}

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

struct CheckHeal(Cell<u32>);

impl HealEngine for CheckHeal {
    fn pick_source(
        &self,
        _: &RoiImage,
        _: &SourcePickParams<'_>,
        _: &dyn CancelToken,
    ) -> Result<[f32; 2], HealError> {
        panic!("R02 selects its own source");
    }

    fn clone(&self, _: &RoiImage, _: &RoiAlpha, _: [f32; 2]) -> Result<RoiImage, HealError> {
        panic!("R02 uses Poisson heal");
    }

    fn heal(
        &self,
        image: &RoiImage,
        alpha: &RoiAlpha,
        [dx, dy]: [f32; 2],
        params: &PoissonParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        self.0.set(self.0.get() + 1);
        assert!((dx - 30.0).abs() < 1e-4 && dy.abs() < 1e-4);
        assert_eq!([image.w, image.h], [alpha.w, alpha.h]);
        let w = image.w as usize;
        let first = alpha
            .a
            .iter()
            .position(|&alpha| alpha > 0.0)
            .expect("disk start");
        let last = alpha
            .a
            .iter()
            .rposition(|&alpha| alpha > 0.0)
            .expect("disk end");
        let center = usize::midpoint(first, last);
        assert!(center % w > 9 && center % w + 40 < w);
        assert_eq!(alpha.a[center + 7].to_bits(), 1.0_f32.to_bits());
        assert!(alpha.a[center + 9] > 0.0 && alpha.a[center + 9] < 1.0);
        assert_eq!(alpha.a[center + 10].to_bits(), 0.0_f32.to_bits());
        CpuHealEngine.heal(image, alpha, [dx, dy], params, cancel)
    }

    fn remove_classic(
        &self,
        _: &RoiImage,
        _: &RoiAlpha,
        _: &str,
        _: &ClassicInpaintParams,
        _: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        panic!("R02 uses the chosen patch");
    }
}

fn spot(src: Option<SpotSource>) -> BlemishSpot {
    let p = proposal(CENTER, "target");
    BlemishSpot {
        id: p.id,
        x: p.x,
        y: p.y,
        r: p.r,
        kind: p.kind,
        selected: true,
        src,
    }
}

fn image() -> RoiImage {
    let oklab = OklabWork::new().expect("Rec.2020 Oklab matrices");
    RoiImage {
        w: SIZE,
        h: SIZE,
        px: (0..W * W)
            .flat_map(|i| {
                let texture = if (i % W + i / W).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let amplitude = if distance(i, EAST) <= 13.0 {
                    0.002
                } else {
                    0.017
                };
                let blemish = 0.035 * (1.0 - distance(i, CENTER) / 5.0).max(0.0);
                oklab
                    .to_work([f64::from(0.55 + texture * amplitude - blemish), 0.03, 0.02])
                    .map(|v| v as f32)
            })
            .collect(),
    }
}

fn band_energy(image: &RoiImage, support: &[f32], range: std::ops::Range<f32>) -> f64 {
    let oklab = OklabWork::new().expect("Rec.2020 Oklab matrices");
    let l: Vec<_> = image
        .px
        .chunks_exact(3)
        .map(|p| oklab.from_work([p[0], p[1], p[2]].map(f64::from))[0] as f32)
        .collect();
    let base = fine_gaussian(&l, support, SIZE, SIZE, 0.006 * FACE_WIDTH);
    let (sum, count) = l
        .iter()
        .zip(base)
        .enumerate()
        .filter(|(i, _)| range.contains(&distance(*i, CENTER)))
        .fold((0.0, 0_u32), |(sum, count), (_, (&l, base))| {
            (sum + f64::from(l - base).powi(2), count + 1)
        });
    sum / f64::from(count)
}

// TC-UNIT-BLM-004
#[test]
fn passes_disk_to_m06_and_matches_p_energy_without_touching_surroundings() {
    let image = image();
    let support = vec![1.0; W * W];
    let engine = CheckHeal(Cell::new(0));
    let patch = apply_spot(
        &image,
        GRID,
        &support,
        &spot(Some(norm(EAST))),
        &engine,
        &Running,
    )
    .expect("successful M06 heal")
    .expect("patch");
    assert_eq!(engine.0.get(), 1);
    let mut out = image.clone();
    let [x0, y0] = std::array::from_fn::<_, 2, _>(|i| (patch.origin[i] - GRID.origin[i]) as usize);
    let w = patch.image.w as usize;
    for (i, alpha) in patch.alpha.a.iter().enumerate() {
        if *alpha > 0.0 {
            let p = 3 * ((y0 + i / w) * W + x0 + i % w);
            out.px[p..p + 3].copy_from_slice(&patch.image.px[3 * i..3 * i + 3]);
        }
    }
    let radius = 1.6 * R * FACE_WIDTH;
    let ratio = band_energy(&out, &support, 0.0..radius)
        / band_energy(&image, &support, radius..2.6 * R * FACE_WIDTH);
    println!("Tỷ số năng lượng P đĩa/vành: {ratio:.4}");
    assert!((0.7..=1.3).contains(&ratio));
    for (i, (out, before)) in out.px.iter().zip(&image.px).enumerate() {
        if distance(i / 3, CENTER) >= radius {
            assert_eq!(out.to_bits(), before.to_bits());
        }
    }
}

// TC-UNIT-BLM-004
#[test]
fn no_source_means_no_engine_call_and_pixel_bits_stay_identical() {
    let oklab = vec![[0.5, 0.03, 0.02]; W * W];
    let b1 = vec![0.5; W * W];
    let empty = vec![0; W * W];
    let face = source_face(&oklab, &b1, &empty, &empty, &empty);
    let src = choose_source(&face, &proposal(CENTER, "target"), &[]);
    assert!(src.is_none());

    let image = image();
    let original = image.px.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let engine = CheckHeal(Cell::new(0));
    let patch = apply_spot(
        &image,
        GRID,
        &vec![0.0; W * W],
        &spot(src),
        &engine,
        &Running,
    )
    .expect("no-source skip");
    assert!(patch.is_none());
    assert_eq!(engine.0.get(), 0);
    assert!(image.px.iter().map(|v| v.to_bits()).eq(original));
}
