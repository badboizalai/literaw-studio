//! "Before" frame of a session (SPEC-U04 REQ-U04-12, -13; `contracts/ipc-view.md`): its params,
//! when it must be rendered again, and the O → V matrix that aligns overlays with the view.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::geom::Orientation;
use crate::geom::frames::perspective_homography;
use crate::graph::{Job, Quality, RenderRequest, RenderScheduler, Roi};
use crate::params::{
    DevelopParams, Geometry, HealEnvelope, RetouchEnvelope, SourceKind, params_hash_all,
};

/// What the Before frame shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompareBase {
    /// Source defaults with the current geometry.
    #[default]
    Original,
    /// Current params without retouch and heal.
    PreRetouch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompareMode {
    /// No Before frame.
    #[default]
    Off,
    /// Render it while nothing else needs rendering.
    Prepare,
    /// It is on screen: render it now.
    Show,
}

/// Params of the Before frame (REQ-U04-12). Geometry is always the current one, so both frames
/// line up.
#[must_use]
pub fn params_before(now: &DevelopParams, kind: SourceKind, base: CompareBase) -> DevelopParams {
    match base {
        CompareBase::Original => DevelopParams {
            geometry: now.geometry.clone(),
            ..DevelopParams::defaults_for(kind)
        },
        CompareBase::PreRetouch => DevelopParams {
            retouch: RetouchEnvelope::default(),
            heal: HealEnvelope::default(),
            ..now.clone()
        },
    }
}

/// The state of a session that a Before frame is made from.
pub struct CompareInput<'a> {
    pub session_id: &'a str,
    pub params: &'a DevelopParams,
    pub kind: SourceKind,
    /// `paramsVersion` of `params`.
    pub rev: u32,
    /// Settled view: region and pyramid level.
    pub view: (Roi, u8),
}

/// A Before render: `job` belongs to the generations of the Before variant.
#[derive(Debug)]
pub struct BeforeJob {
    pub job: Job,
    pub params: DevelopParams,
}

/// Identity of a Before frame. Hashing the Before params covers `ipc-view.md` §3: what
/// [`params_before`] resets cannot change the hash.
type Key = (Roi, u8, [u8; 32]);

/// Before frame of one session: at most one wanted, kept until its [`Key`] changes.
#[derive(Default)]
pub struct CompareState {
    mode: CompareMode,
    base: CompareBase,
    wanted: Option<(Key, DevelopParams)>,
    rendered: bool,
    scheduler: RenderScheduler,
}

impl CompareState {
    /// `dev_compare_set`. `Off` cancels the render and forgets the frame.
    pub fn set(&mut self, mode: CompareMode, base: CompareBase, input: &CompareInput<'_>) {
        (self.mode, self.base) = (mode, base);
        if mode == CompareMode::Off {
            self.scheduler.cancel_all();
            self.wanted = None;
        }
        self.update(input);
    }

    /// Requests a new Before frame if `input` changes it. A `Prepare` render that has not finished
    /// starts over, which makes a running one give way to the edit.
    pub fn update(&mut self, input: &CompareInput<'_>) {
        if self.mode == CompareMode::Off {
            return;
        }
        let params = params_before(input.params, input.kind, self.base);
        let (roi, level) = input.view;
        let key = (roi, level, params_hash_all(&params));
        let same = self.wanted.as_ref().is_some_and(|(k, _)| *k == key);
        if same && (self.rendered || self.mode == CompareMode::Show) {
            return;
        }
        self.wanted = Some((key, params));
        self.rendered = false;
        self.scheduler.submit(RenderRequest {
            session_id: input.session_id.to_owned(),
            rev: input.rev,
            roi,
            level,
            quality: Quality::Settled,
            first_dirty: None,
        });
    }

    /// The Before render to run now. `idle`: the edited image has nothing to render; `Prepare`
    /// waits for that.
    pub fn next_job(&mut self, idle: bool) -> Option<BeforeJob> {
        if self.mode == CompareMode::Prepare && !idle {
            return None;
        }
        let (_, params) = self.wanted.as_ref()?;
        let job = self.scheduler.next(Duration::ZERO)?;
        Some(BeforeJob {
            job,
            params: params.clone(),
        })
    }

    /// Reports the end of a render; `true` if its frame may be shown. After a failure the next
    /// [`Self::set`] or [`Self::update`] tries again.
    pub fn finish(&mut self, generation: u64, ok: bool) -> bool {
        if !self.scheduler.is_latest(generation) {
            return false;
        }
        self.rendered = ok;
        if !ok {
            self.wanted = None;
        }
        ok
    }
}

/// Source image facts the view mapping needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceFrame {
    /// Frame S: L0 before rotation.
    pub size: (u32, u32),
    /// EXIF orientation, 1–8.
    pub exif: u8,
    pub focal_35mm: Option<f64>,
}

/// Crop on frame P, fractions of its size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct ViewCrop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// O → V as a row-major 3×3 matrix on 0..1 coordinates of both frames, and the crop.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // the IPC contract is f32
pub fn geom_view_map(geometry: &Geometry, source: &SourceFrame) -> ([f32; 9], ViewCrop) {
    let user = Orientation::rotate_cw(u8::try_from(geometry.rotate / 90).unwrap_or(0));
    let user = if geometry.flip_h {
        Orientation::flip_h().compose(user)
    } else {
        user
    };
    let (w, h) = source.size;
    let o_size = if user
        .compose(Orientation::from_exif(source.exif))
        .swaps_axes()
    {
        (h, w)
    } else {
        (w, h)
    };
    let (wo, ho) = (f64::from(o_size.0), f64::from(o_size.1));
    let to_p = perspective_homography(&geometry.perspective, o_size, source.focal_35mm, true).h;

    // P (px) → V (0..1): rotate by −θ around the crop centre, then divide by the crop size.
    let rect = &geometry.crop;
    let [x, y, cw, ch] = [rect.x, rect.y, rect.w, rect.h].map(f64::from);
    let (sin, cos) = f64::from(rect.angle).to_radians().sin_cos();
    let (px, py) = ((x + cw / 2.0) * wo, (y + ch / 2.0) * ho);
    let (sx, sy) = (1.0 / (cw * wo), 1.0 / (ch * ho));
    let to_v = [
        [cos * sx, sin * sx, 0.5 - (cos * px + sin * py) * sx],
        [-sin * sy, cos * sy, 0.5 - (cos * py - sin * px) * sy],
        [0.0, 0.0, 1.0],
    ];
    let o_px = [wo, ho, 1.0];
    let o_to_v = std::array::from_fn(|i| {
        let (row, col) = (i / 3, i % 3);
        let sum: f64 = (0..3).map(|k| to_v[row][k] * to_p[k][col]).sum();
        (sum * o_px[col]) as f32
    });
    let crop = ViewCrop {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
    };
    (o_to_v, crop)
}
