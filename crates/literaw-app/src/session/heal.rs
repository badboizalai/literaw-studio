//! SPEC-M06 T-M06-11: transactions of the `heal_*` commands and the life of their patch tasks
//! (`dev://heal-state`). Every change commits the whole `/heal/ops` array as one params change, so
//! History, autosave and the render follow the usual path; the patches are computed by N04R.
//!
//! `viewPts` are pixels of frame V at L0; ops are stored in frame O (EXIF orientation only).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{DevelopExecutor, ExecError};
use literaw_core::mask::coord::CoordMap;
use literaw_core::mask::stroke_codec::{MAX_POINTS, StrokePoint, decode, encode};
use literaw_core::params::heal::{
    HealError, HealMode as OpMode, HealOp, HealShape, HealSource, MAX_OPS, MAX_RADIUS_L,
    RemoveEngine, SourcePicked, validate_params_heal,
};
use literaw_core::params::{ChangeSource, DevelopParams, Geometry};
use literaw_core::pyramid::PreviewPyramid;
use literaw_retouch::heal::{CancelToken, RoiAlpha, RoiImage, SourcePickParams, source_pick};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

use super::commands::ParamsJson;
use super::edit_session::{EditSession, Pixels};
use crate::ipc::error::{ErrorCode, IpcError, ParamValue};
use crate::ipc::events::{DevHealState, HealTaskState, ParamsVersion, RenderQuality};

/// Points of one `heal_stroke_append` call.
const MAX_APPEND: usize = 256;
/// Strokes a session keeps open; the oldest is dropped past this.
const MAX_OPEN_STROKES: usize = 8;
const LABEL: &str = "common.history.retouch_apply";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum HealMode {
    Heal,
    Clone,
    Remove,
}

/// Input of `heal_add`; `heal_stroke_begin` ignores `view_pt`.
#[derive(Debug, Clone)]
pub struct HealAddReq {
    pub mode: HealMode,
    pub view_pt: [f32; 2],
    /// Of the long edge of frame O.
    pub r: f32,
    pub feather: Option<f32>,
    pub opacity: Option<f32>,
    pub source_view_pt: Option<[f32; 2]>,
    pub engine: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct HealSourceDto {
    pub offset: [f32; 2],
    /// `"auto"` or `"manual"`.
    pub picked: String,
}

/// Target box in frame S at L0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Type)]
pub struct HealRoi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealAdded {
    pub op_id: String,
    pub source: Option<HealSourceDto>,
    pub roi: HealRoi,
    pub state: HealTaskState,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealUpdated {
    pub roi: HealRoi,
    pub state: HealTaskState,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealPicked {
    pub source: HealSourceDto,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealCleared {
    pub removed: u32,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealStrokeStarted {
    pub stroke_id: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealOpView {
    pub op: ParamsJson,
    /// Centre (or first point) of the target in frame V; `None` outside the view mapping.
    pub target: Option<[f32; 2]>,
    pub source: Option<[f32; 2]>,
    pub state: HealTaskState,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealList {
    pub ops: Vec<HealOpView>,
    pub params_version: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Patch {
    view_pt: Option<[f32; 2]>,
    r: Option<f32>,
    feather: Option<f32>,
    opacity: Option<f32>,
    enabled: Option<bool>,
    source_view_pt: Option<[f32; 2]>,
}

/// A stroke between `heal_stroke_begin` and `_end`; never written to the sidecar.
#[derive(Debug, Clone)]
struct OpenStroke {
    req: HealAddReq,
    /// Fixed at begin, so the preview and the commit pick the same source.
    op_id: String,
    points: Vec<StrokePoint>,
    /// Ticket of the preview that shows it.
    ticket: u64,
}

type Emit = Box<dyn Fn(DevHealState) + Send + Sync>;

/// Per-session heal state: the listener, the ops whose patch is not yet on screen, open strokes.
#[derive(Default)]
pub(crate) struct HealState {
    watch: OnceLock<Emit>,
    /// Op id → `paramsVersion` that changed it. Locked after the store.
    pending: Mutex<BTreeMap<String, u32>>,
    strokes: Mutex<BTreeMap<u32, OpenStroke>>,
    number: AtomicU32,
    /// `heal_cancel` stopped a render; the render thread owes the UI an idle state.
    cancelled: AtomicBool,
}

impl HealState {
    fn pending(&self) -> MutexGuard<'_, BTreeMap<String, u32>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn strokes(&self) -> MutexGuard<'_, BTreeMap<u32, OpenStroke>> {
        self.strokes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Never;

impl CancelToken for Never {
    fn is_cancelled(&self) -> bool {
        false
    }
}

fn bad(path: &str, reason: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", path)
        .with_param("reason", reason)
}

fn over(path: &str, reason: &str, max: usize) -> IpcError {
    bad(path, reason).with_param(
        "max",
        ParamValue::Num(f64::from(u32::try_from(max).unwrap_or(u32::MAX))),
    )
}

fn not_found() -> IpcError {
    IpcError::new(ErrorCode::NotFound)
}

fn invalid_state() -> IpcError {
    IpcError::new(ErrorCode::InvalidState)
}

fn heal_error(e: HealError) -> IpcError {
    match e {
        HealError::InvalidArg { path, reason, max } => {
            let error = bad(&path, &reason);
            match max {
                Some(max) => error.with_param("max", ParamValue::Num(max)),
                None => error,
            }
        }
        HealError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        HealError::Oom => IpcError::new(ErrorCode::Oom),
    }
}

/// A new ULID: 48 bits of time, 80 bits from a hash of the session, a counter and the clock.
fn new_ulid(session: &str, n: u32) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut hash = blake3::Hasher::new();
    hash.update(session.as_bytes());
    hash.update(&n.to_le_bytes());
    hash.update(&now.as_nanos().to_le_bytes());
    let mut random = [0; 16];
    random.copy_from_slice(&hash.finalize().as_bytes()[..16]);
    let value = (now.as_millis() << 80) | (u128::from_le_bytes(random) >> 48);
    (0..26)
        .rev()
        .map(|i| char::from(ALPHABET[usize::from(((value >> (5 * i)) & 31) as u8)]))
        .collect()
}

/// Frame O of the stored ops: EXIF orientation, neutral lens, rotation and flip.
struct Frame {
    map: GeomMap,
    size: (u32, u32),
    o: [u32; 2],
    long: f64,
}

impl Frame {
    fn new(source: &SourceFrame) -> Self {
        let map = GeomMap::of_image(&Geometry::default(), source, None);
        let o = map.o_pixel_size();
        Self {
            size: source.size,
            long: f64::from(o[0].max(o[1])),
            o,
            map,
        }
    }

    fn to_source(&self, o: [f32; 2]) -> Option<[f64; 2]> {
        self.map.oriented_to_source(o.map(f64::from))
    }

    /// `source − target` of a manual source, of the long edge.
    #[allow(clippy::cast_possible_truncation)] // params are f32
    fn offset(&self, target: [f32; 2], source: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| {
            (f64::from(source[i] - target[i]) * f64::from(self.o[i]) / self.long) as f32
        })
    }

    /// Enclosing circle in S pixels at L0, and its box.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the image
    fn disc(&self, op: &HealOp) -> Option<([f64; 2], f64, HealRoi)> {
        let (points, r) = match &op.shape {
            HealShape::Spot { c, r } => (vec![*c], *r),
            HealShape::Stroke { strokes, r } => {
                let points = strokes
                    .iter()
                    .filter_map(|s| decode(s).ok())
                    .flat_map(|s| s.points)
                    .map(|p| [f32::from(p.x) / 65535.0, f32::from(p.y) / 65535.0])
                    .collect();
                (points, *r)
            }
        };
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for s in points.into_iter().filter_map(|p| self.to_source(p)) {
            for i in 0..2 {
                min[i] = min[i].min(s[i]);
                max[i] = max[i].max(s[i]);
            }
        }
        if !min[0].is_finite() {
            return None;
        }
        let r = f64::from(r) * self.long;
        let centre = [f64::midpoint(min[0], max[0]), f64::midpoint(min[1], max[1])];
        let radius = r + (max[0] - min[0]).hypot(max[1] - min[1]) / 2.0;
        let size = [self.size.0, self.size.1].map(f64::from);
        let lo: [f64; 2] = std::array::from_fn(|i| (min[i] - r).floor().clamp(0.0, size[i]));
        let hi: [f64; 2] = std::array::from_fn(|i| (max[i] + r).ceil().clamp(0.0, size[i]));
        let roi = HealRoi {
            x: lo[0] as u32,
            y: lo[1] as u32,
            w: (hi[0] - lo[0]) as u32,
            h: (hi[1] - lo[1]) as u32,
        };
        Some((centre, radius, roi))
    }

    /// Best source of `op` on the finest pyramid level that keeps the ring cheap; `again` skips the
    /// current one.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // window inside the image
    #[allow(clippy::many_single_char_names)] // pixel geometry
    fn pick(
        &self,
        pyramid: &PreviewPyramid,
        op: &HealOp,
        others: &[HealOp],
        again: Option<[f32; 2]>,
    ) -> Result<[f32; 2], IpcError> {
        let no_source = || bad("/source", "no_source");
        let (centre, radius, _) = self.disc(op).ok_or_else(no_source)?;
        // shortcut: the ring is compared on camera RGB, not the as-shot linear sRGB; transform it
        // if the picked sources look off on real files.
        let level = (1..=4u8)
            .rev()
            .find(|&k| pyramid.has_level(k) && radius / f64::from(1u32 << k) >= 8.0)
            .or_else(|| (1..=4u8).find(|&k| pyramid.has_level(k)))
            .ok_or_else(invalid_state)?;
        let image = pyramid.level(level).ok_or_else(invalid_state)?;
        let step = f64::from(1u32 << level);
        let r = (radius / step).max(1.0);
        let last = [image.w - 1, image.h - 1].map(f64::from);
        let c: [f64; 2] = std::array::from_fn(|i| (centre[i] / step - 0.5).clamp(0.0, last[i]));
        let half = 7.0 * r + 2.0;
        let lo: [u32; 2] = std::array::from_fn(|i| (c[i] - half).floor().max(0.0) as u32);
        let hi: [u32; 2] = std::array::from_fn(|i| (c[i] + half).ceil().min(last[i]) as u32);
        let (w, h) = (hi[0] - lo[0] + 1, hi[1] - lo[1] + 1);
        let px = (lo[1]..=hi[1])
            .flat_map(|y| (lo[0]..=hi[0]).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let p = image.data[y as usize * image.w as usize + x as usize];
                [p[0], p[1], p[2]]
            })
            .collect();
        // Targets of the other ops may not be copied from (REQ-M06-03).
        // shortcut: M04 `protect` is not available yet; add it to this mask when it is.
        let discs: Vec<_> = others
            .iter()
            .filter(|o| o.enabled && o.id != op.id)
            .filter_map(|o| self.disc(o))
            .map(|(c, r, _)| ([c[0] / step - 0.5, c[1] / step - 0.5], r / step))
            .collect();
        let forbidden = RoiAlpha {
            w,
            h,
            a: (lo[1]..=hi[1])
                .flat_map(|y| (lo[0]..=hi[0]).map(move |x| [f64::from(x), f64::from(y)]))
                .map(|p| {
                    let hit = discs
                        .iter()
                        .any(|(c, r)| (p[0] - c[0]).hypot(p[1] - c[1]) <= *r);
                    f32::from(u8::from(hit))
                })
                .collect(),
        };
        let params = SourcePickParams {
            op_id: &op.id,
            center_px: std::array::from_fn(|i| (c[i] - f64::from(lo[i])) as f32),
            radius_px: r as f32,
            forbidden: Some(&forbidden),
        };
        let image = RoiImage { w, h, px };
        let m = self.map.orient.m.map(|row| row.map(f64::from));
        let picked = match again {
            None => source_pick::pick_source(&image, &params, &Never),
            Some(offset) => {
                // The inverse of an orientation matrix is its transpose.
                let now: [f32; 2] = std::array::from_fn(|i| {
                    ((m[0][i] * f64::from(offset[0]) + m[1][i] * f64::from(offset[1])) * self.long
                        / step) as f32
                });
                source_pick::pick_again(&image, &params, now, &Never)
            }
        }
        .map_err(heal_error)?;
        Ok(std::array::from_fn(|i| {
            ((m[i][0] * f64::from(picked[0]) + m[i][1] * f64::from(picked[1])) * step / self.long)
                as f32
        }))
    }
}

/// Mode, engine and source of a new op (REQ-M06-09, -10).
fn check_request(req: &HealAddReq) -> Result<(), IpcError> {
    if !(req.r.is_finite() && req.r > 0.0 && req.r <= MAX_RADIUS_L) {
        return Err(bad("/r", "radius_out_of_range")
            .with_param("max", ParamValue::Num(f64::from(MAX_RADIUS_L))));
    }
    if req.mode == HealMode::Remove {
        if req.source_view_pt.is_some() {
            return Err(bad("/sourceViewPt", "mode_engine_mismatch"));
        }
        if !matches!(req.engine.as_deref(), None | Some("auto" | "classic")) {
            return Err(bad("/engine", "engine_unavailable"));
        }
    } else if req.engine.is_some() {
        return Err(bad("/engine", "mode_engine_mismatch"));
    }
    Ok(())
}

fn parse(value: &Value) -> Result<HealOp, IpcError> {
    HealOp::deserialize(value).map_err(|_| bad("/heal/ops", "invalid_shape_or_field"))
}

fn position(ops: &[Value], id: &str) -> Result<usize, IpcError> {
    ops.iter()
        .position(|op| op["id"] == id)
        .ok_or_else(not_found)
}

fn source_dto(source: &HealSource) -> HealSourceDto {
    HealSourceDto {
        offset: source.offset,
        picked: match source.picked {
            SourcePicked::Auto => "auto",
            SourcePicked::Manual => "manual",
        }
        .to_owned(),
    }
}

/// Validates `ops` as the new `/heal/ops` of `params`, and the engine of `changed` (CHG-0076).
fn check_ops(
    params: &DevelopParams,
    ops: &[Value],
    changed: &Value,
    o: [u32; 2],
) -> Result<(), IpcError> {
    let mut candidate = params.clone();
    candidate.heal.ops = ops.to_vec();
    validate_params_heal(&candidate, (o[0], o[1])).map_err(heal_error)?;
    let mut only = DevelopParams::default();
    only.heal.ops = vec![changed.clone()];
    if DevelopExecutor::heal_engine_unavailable(&only) {
        return Err(bad("/engine", "engine_unavailable"));
    }
    Ok(())
}

impl EditSession {
    /// The linear pyramid automatic source selection reads; the first one stays.
    pub fn set_pyramid(&self, pyramid: Arc<PreviewPyramid>) {
        let _ = self.pixels.set(Pixels {
            pyramid,
            closed: self.closed.clone(),
        });
    }

    /// Installs the `dev://heal-state` listener; the first one stays. It may run under the store
    /// lock and must not call back into the session.
    pub fn watch_heal(&self, emit: impl Fn(DevHealState) + Send + Sync + 'static) {
        self.heal.watch.get_or_init(|| Box::new(emit));
    }

    fn heal_emit(
        &self,
        op_id: &str,
        version: u32,
        generation: u32,
        state: HealTaskState,
        error: Option<IpcError>,
    ) {
        if let Some(emit) = self.heal.watch.get() {
            emit(DevHealState {
                session_id: self.id().to_owned(),
                op_id: op_id.to_owned(),
                params_version: version,
                generation,
                state,
                error,
            });
        }
    }

    fn heal_frame(&self) -> Result<Frame, IpcError> {
        self.source_frame()
            .map(Frame::new)
            .ok_or_else(invalid_state)
    }

    /// Frame V pixels → normalized frame O.
    #[allow(clippy::cast_possible_truncation)] // `UvO` is f32
    fn heal_point(
        &self,
        params: &DevelopParams,
        frame: &Frame,
        path: &str,
        view: [f32; 2],
    ) -> Result<[f32; 2], IpcError> {
        let map = self.preset_map(params).ok_or_else(invalid_state)?;
        view.iter()
            .all(|v| v.is_finite())
            .then(|| map.view_to_source(view.map(f64::from)))
            .flatten()
            .and_then(|s| frame.map.source_to_oriented(s))
            .map(|o| o.map(|v| v.clamp(0.0, 1.0) as f32))
            .ok_or_else(|| bad(path, "outside_image"))
    }

    /// The op `req` makes with `shape`, its source resolved.
    fn heal_build(
        &self,
        params: &DevelopParams,
        frame: &Frame,
        req: &HealAddReq,
        id: String,
        shape: HealShape,
        anchor: [f32; 2],
    ) -> Result<HealOp, IpcError> {
        let mut op = HealOp {
            id,
            mode: match req.mode {
                HealMode::Heal => OpMode::Heal,
                HealMode::Clone => OpMode::Clone,
                HealMode::Remove => OpMode::Remove,
            },
            shape,
            feather: req.feather.unwrap_or(50.0),
            opacity: req.opacity.unwrap_or(1.0),
            enabled: true,
            source: None,
            engine: (req.mode == HealMode::Remove).then_some(RemoveEngine::Classic),
        };
        if req.mode != HealMode::Remove {
            op.source = Some(if let Some(view) = req.source_view_pt {
                let at = self.heal_point(params, frame, "/sourceViewPt", view)?;
                HealSource {
                    offset: frame.offset(anchor, at),
                    picked: SourcePicked::Manual,
                }
            } else {
                let pyramid = &self.pixels().ok_or_else(invalid_state)?.pyramid;
                let others: Vec<_> = params
                    .heal
                    .ops
                    .iter()
                    .filter_map(|v| parse(v).ok())
                    .collect();
                HealSource {
                    offset: frame.pick(pyramid, &op, &others, None)?,
                    picked: SourcePicked::Auto,
                }
            });
        }
        Ok(op)
    }

    /// Commits what `edit` makes of `/heal/ops` as one History entry, or nothing; `dirty` is the op
    /// whose patch it has to compute.
    fn heal_commit<T>(
        &self,
        coalesce: Option<String>,
        edit: impl FnOnce(&mut Vec<Value>, &DevelopParams) -> Result<(T, Option<String>), IpcError>,
    ) -> Result<(T, u32), IpcError> {
        let key = coalesce.unwrap_or_else(|| format!("heal:op:{}", self.next_mask_op()));
        let mut out = None;
        let version = self.change(|store| {
            let params = store.get();
            let mut ops = params.heal.ops.clone();
            let (value, dirty) = edit(&mut ops, params)?;
            out = Some(value);
            let change = store
                .apply_merge_patch(
                    &json!({"heal": {"ops": ops}}),
                    Some(LABEL.to_owned()),
                    Some(key),
                    ChangeSource::Ui,
                )
                .map_err(IpcError::from)?;
            // Before the render is submitted, so it cannot finish unseen.
            if let Some(change) = &change {
                let mut pending = self.heal.pending();
                pending.retain(|id, _| {
                    let kept = position(&ops, id).is_ok();
                    if !kept {
                        let generation = self.next_generation();
                        self.heal_emit(id, change.rev, generation, HealTaskState::Cancelled, None);
                    }
                    kept
                });
                if let Some(id) = dirty {
                    let generation = self.next_generation();
                    self.heal_emit(&id, change.rev, generation, HealTaskState::Computing, None);
                    pending.insert(id, change.rev);
                }
            }
            Ok::<_, IpcError>(change)
        })?;
        let out = out.ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
        Ok((out, version.params_version))
    }

    /// A frame of `version` is on screen.
    pub fn heal_rendered(&self, quality: RenderQuality, version: u32, generation: u32) {
        if self.heal.pending().is_empty() {
            return;
        }
        let store = self.store();
        let ops = &store.get().heal.ops;
        self.heal.pending().retain(|id, at| {
            if version < *at {
                return true;
            }
            let (state, keep) = if position(ops, id).is_err() {
                (HealTaskState::Cancelled, false)
            } else if quality == RenderQuality::Interactive {
                (HealTaskState::Preview, true)
            } else {
                (HealTaskState::Settled, false)
            };
            self.heal_emit(id, *at, generation, state, None);
            keep
        });
    }

    /// The render of `version` failed.
    pub(crate) fn heal_failed(&self, version: u32, generation: u32, error: &ExecError) {
        let code = match error {
            ExecError::Oom => ErrorCode::Oom,
            _ => ErrorCode::Unknown,
        };
        self.heal.pending().retain(|id, at| {
            if version < *at {
                return true;
            }
            self.heal_emit(
                id,
                *at,
                generation,
                HealTaskState::Failed,
                Some(IpcError::new(code)),
            );
            false
        });
    }

    /// Whether `heal_cancel` stopped a render since the last call.
    pub(crate) fn take_heal_cancel(&self) -> bool {
        self.heal.cancelled.swap(false, Ordering::SeqCst)
    }

    /// Stops the patch being computed; params and History stay. A later edit or export recomputes.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown op.
    pub fn heal_cancel(&self, op_id: &str) -> Result<(), IpcError> {
        let store = self.store();
        position(&store.get().heal.ops, op_id)?;
        let mut pending = self.heal.pending();
        if !pending.contains_key(op_id) {
            return Ok(());
        }
        // shortcut: the patches of a session share one render job, so this stops all of them; give
        // N04R a token per op if a single cancel must keep the others running.
        self.scheduler().cancel_all();
        self.heal.cancelled.store(true, Ordering::SeqCst);
        let generation = self.next_generation();
        for (id, at) in std::mem::take(&mut *pending) {
            self.heal_emit(&id, at, generation, HealTaskState::Cancelled, None);
        }
        Ok(())
    }

    /// Appends the op, or fails without touching params or History.
    fn heal_push(
        &self,
        req: &HealAddReq,
        id: String,
        shape: impl FnOnce(&DevelopParams, &Frame) -> Result<(HealShape, [f32; 2]), IpcError>,
    ) -> Result<HealAdded, IpcError> {
        let frame = self.heal_frame()?;
        let (op, params_version) = self.heal_commit(None, |ops, params| {
            if ops.len() >= MAX_OPS {
                return Err(over("/heal/ops", "too_many_ops", MAX_OPS));
            }
            let (shape, anchor) = shape(params, &frame)?;
            let op = self.heal_build(params, &frame, req, id.clone(), shape, anchor)?;
            let value = serde_json::to_value(&op).map_err(|_| bad("/heal/ops", "invalid_op"))?;
            ops.push(value.clone());
            check_ops(params, ops, &value, frame.o)?;
            Ok((op, Some(id)))
        })?;
        Ok(HealAdded {
            roi: frame.disc(&op).map(|d| d.2).unwrap_or_default(),
            source: op.source.as_ref().map(source_dto),
            op_id: op.id,
            state: HealTaskState::Computing,
            params_version,
        })
    }

    /// One spot.
    ///
    /// # Errors
    /// `E_INVALID_ARG` as `contracts/ipc-heal.md` §3; `E_INVALID_STATE` before the image is
    /// decoded; the read-only code of the session.
    pub fn heal_add(&self, req: &HealAddReq) -> Result<HealAdded, IpcError> {
        check_request(req)?;
        let id = new_ulid(self.id(), self.next_mask_op());
        self.heal_push(req, id, |params, frame| {
            let c = self.heal_point(params, frame, "/viewPt", req.view_pt)?;
            Ok((HealShape::Spot { c, r: req.r }, c))
        })
    }

    /// # Errors
    /// As [`Self::heal_add`].
    pub fn heal_stroke_begin(&self, req: &HealAddReq) -> Result<HealStrokeStarted, IpcError> {
        self.writable()?;
        check_request(req)?;
        self.heal_frame()?;
        let n = self.heal.number.fetch_add(1, Ordering::Relaxed);
        let mut strokes = self.heal.strokes();
        strokes.insert(
            n,
            OpenStroke {
                req: req.clone(),
                op_id: new_ulid(self.id(), self.next_mask_op()),
                points: Vec::new(),
                ticket: 0,
            },
        );
        while strokes.len() > MAX_OPEN_STROKES {
            strokes.pop_first();
        }
        Ok(HealStrokeStarted {
            stroke_id: format!("{}/{n}", self.id()),
        })
    }

    /// Adds `[x, y, pressure, tMs]` points and shows the stroke without committing it.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` past 256 points a call or 4096 a
    /// stroke, or for a non-finite value.
    pub fn heal_stroke_append(&self, stroke_id: &str, view: &[[f32; 4]]) -> Result<(), IpcError> {
        let number = stroke_number(stroke_id)?;
        if view.len() > MAX_APPEND {
            return Err(over("/viewPts", "too many items", MAX_APPEND));
        }
        if view.iter().flatten().any(|v| !v.is_finite()) {
            return Err(bad("/viewPts", "non-finite"));
        }
        let params = self.store().get().clone();
        let frame = self.heal_frame()?;
        let points: Vec<_> = view
            .iter()
            .filter_map(|&[x, y, pressure, _]| {
                let u = self.heal_point(&params, &frame, "/viewPts", [x, y]).ok()?;
                Some(StrokePoint {
                    u,
                    pressure: pressure.clamp(0.0, 1.0),
                })
            })
            .collect();
        let ticket = self.preview_ticket();
        let shown = {
            let mut strokes = self.heal.strokes();
            let stroke = strokes.get_mut(&number).ok_or_else(not_found)?;
            if stroke.points.len() + points.len() > MAX_POINTS {
                return Err(over("/viewPts", "too many points", MAX_POINTS));
            }
            stroke.points.extend(points);
            stroke.ticket = ticket;
            stroke.clone()
        };
        // A stroke that cannot be built yet (no source so far) has no preview.
        let Ok(op) = Self::stroke_shape(&shown, &frame).and_then(|(shape, anchor)| {
            let id = shown.op_id.clone();
            self.heal_build(&params, &frame, &shown.req, id, shape, anchor)
        }) else {
            return Ok(());
        };
        let value = serde_json::to_value(op).map_err(|_| bad("/heal/ops", "invalid_op"))?;
        self.preview(ticket, |store| {
            let mut params = store.get().clone();
            params.heal.ops.push(value);
            Ok(params)
        })?;
        Ok(())
    }

    fn stroke_shape(stroke: &OpenStroke, frame: &Frame) -> Result<(HealShape, [f32; 2]), IpcError> {
        let anchor = stroke
            .points
            .first()
            .map(|p| p.u)
            .ok_or_else(|| bad("/viewPts", "empty"))?;
        #[allow(clippy::cast_precision_loss)] // image edges < 2^23
        let l0 = (frame.o[0] as f32, frame.o[1] as f32);
        let pts = encode(&stroke.points, false, l0).map_err(|_| bad("/viewPts", "empty"))?;
        let shape = HealShape::Stroke {
            strokes: vec![pts],
            r: stroke.req.r,
        };
        Ok((shape, anchor))
    }

    fn take_heal_stroke(&self, stroke_id: &str) -> Result<OpenStroke, IpcError> {
        let number = stroke_number(stroke_id)?;
        self.heal.strokes().remove(&number).ok_or_else(not_found)
    }

    /// Commits the stroke as one op and one History entry.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; else as [`Self::heal_add`].
    pub fn heal_stroke_end(&self, stroke_id: &str) -> Result<HealAdded, IpcError> {
        let stroke = self.take_heal_stroke(stroke_id)?;
        let out = self.heal_push(&stroke.req, stroke.op_id.clone(), |_, frame| {
            Self::stroke_shape(&stroke, frame)
        });
        if out.is_err() {
            self.end_preview(stroke.ticket);
        }
        out
    }

    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke.
    pub fn heal_stroke_cancel(&self, stroke_id: &str) -> Result<(), IpcError> {
        let stroke = self.take_heal_stroke(stroke_id)?;
        self.end_preview(stroke.ticket);
        Ok(())
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for an unknown field or a bad value.
    pub fn heal_update(
        &self,
        op_id: &str,
        patch: &Value,
        coalesce_key: Option<String>,
    ) -> Result<HealUpdated, IpcError> {
        let patch = Patch::deserialize(patch).map_err(|_| bad("/patch", "invalid"))?;
        let frame = self.heal_frame()?;
        let coalesce = coalesce_key.map(|key| format!("heal:{op_id}:{key}"));
        let (op, params_version) = self.heal_commit(coalesce, |ops, params| {
            let at = position(ops, op_id)?;
            let mut op = parse(&ops[at])?;
            if let Some(view) = patch.view_pt {
                let to = self.heal_point(params, &frame, "/patch/viewPt", view)?;
                move_to(&mut op.shape, to, &frame)?;
            }
            if let Some(new) = patch.r {
                match &mut op.shape {
                    HealShape::Spot { r, .. } | HealShape::Stroke { r, .. } => *r = new,
                }
            }
            op.feather = patch.feather.unwrap_or(op.feather);
            op.opacity = patch.opacity.unwrap_or(op.opacity);
            op.enabled = patch.enabled.unwrap_or(op.enabled);
            if let Some(view) = patch.source_view_pt {
                if op.mode == OpMode::Remove {
                    return Err(bad("/patch/sourceViewPt", "mode_engine_mismatch"));
                }
                let from = self.heal_point(params, &frame, "/patch/sourceViewPt", view)?;
                op.source = Some(HealSource {
                    offset: frame.offset(anchor(&op.shape)?, from),
                    picked: SourcePicked::Manual,
                });
            }
            let value = serde_json::to_value(&op).map_err(|_| bad("/heal/ops", "invalid_op"))?;
            // An unchanged op keeps its stored bytes, so it stays a no-op.
            if parse(&ops[at])? != op {
                ops[at] = value.clone();
                check_ops(params, ops, &value, frame.o)?;
            }
            Ok((op, Some(op_id.to_owned())))
        })?;
        let state = if self.heal.pending().contains_key(op_id) {
            HealTaskState::Computing
        } else {
            HealTaskState::Settled
        };
        Ok(HealUpdated {
            roi: frame.disc(&op).map(|d| d.2).unwrap_or_default(),
            state,
            params_version,
        })
    }

    /// The best source other than the current one.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` with `no_source`, or `mode_engine_mismatch` for Remove.
    pub fn heal_pick_again(&self, op_id: &str) -> Result<HealPicked, IpcError> {
        let frame = self.heal_frame()?;
        let pyramid = Arc::clone(&self.pixels().ok_or_else(invalid_state)?.pyramid);
        let (source, params_version) = self.heal_commit(None, |ops, params| {
            let at = position(ops, op_id)?;
            let mut op = parse(&ops[at])?;
            let current = op
                .source
                .as_ref()
                .ok_or_else(|| bad("/opId", "mode_engine_mismatch"))?
                .offset;
            let others: Vec<_> = ops.iter().filter_map(|v| parse(v).ok()).collect();
            let source = HealSource {
                offset: frame.pick(&pyramid, &op, &others, Some(current))?,
                picked: SourcePicked::Auto,
            };
            op.source = Some(source.clone());
            let value = serde_json::to_value(&op).map_err(|_| bad("/heal/ops", "invalid_op"))?;
            ops[at] = value.clone();
            check_ops(params, ops, &value, frame.o)?;
            Ok((source, Some(op_id.to_owned())))
        })?;
        Ok(HealPicked {
            source: source_dto(&source),
            params_version,
        })
    }

    /// # Errors
    /// `E_NOT_FOUND`.
    pub fn heal_remove_op(&self, op_id: &str) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.heal_commit(None, |ops, _| {
            let at = position(ops, op_id)?;
            ops.remove(at);
            Ok(((), None))
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// The read-only code of the session.
    pub fn heal_clear_all(&self) -> Result<HealCleared, IpcError> {
        let (removed, params_version) = self.heal_commit(None, |ops, _| {
            let removed = ops.len();
            ops.clear();
            Ok((removed, None))
        })?;
        Ok(HealCleared {
            removed: u32::try_from(removed).unwrap_or(u32::MAX),
            params_version,
        })
    }

    /// The stored ops with their handles in the current view.
    ///
    /// # Errors
    /// `E_INVALID_STATE` before the image is decoded.
    #[allow(clippy::cast_possible_truncation)] // view pixels
    pub fn heal_list(&self) -> Result<HealList, IpcError> {
        let frame = self.heal_frame()?;
        let store = self.store();
        let params = store.get();
        let map = self.preset_map(params).ok_or_else(invalid_state)?;
        let pending = self.heal.pending();
        let view = |s: [f64; 2]| map.source_to_view(s).map(|v| v.map(|c| c as f32));
        let ops = params
            .heal
            .ops
            .iter()
            .map(|raw| {
                let op = parse(raw).ok();
                let at = op.as_ref().and_then(|op| anchor(&op.shape).ok());
                let source = op.as_ref().and_then(|op| op.source.as_ref()).and_then(|s| {
                    let at = at?;
                    let from: [f32; 2] = std::array::from_fn(|i| {
                        (f64::from(at[i])
                            + f64::from(s.offset[i]) * frame.long / f64::from(frame.o[i]))
                            as f32
                    });
                    view(frame.to_source(from)?)
                });
                HealOpView {
                    target: at.and_then(|at| view(frame.to_source(at)?)),
                    source,
                    state: if raw["id"]
                        .as_str()
                        .is_some_and(|id| pending.contains_key(id))
                    {
                        HealTaskState::Computing
                    } else {
                        HealTaskState::Settled
                    },
                    op: ParamsJson(raw.clone()),
                }
            })
            .collect();
        Ok(HealList {
            ops,
            params_version: store.rev(),
        })
    }
}

/// Spot centre or first stroke point.
fn anchor(shape: &HealShape) -> Result<[f32; 2], IpcError> {
    match shape {
        HealShape::Spot { c, .. } => Ok(*c),
        HealShape::Stroke { strokes, .. } => strokes
            .first()
            .and_then(|s| decode(s).ok())
            .and_then(|s| s.points.first().copied())
            .map(|p| [f32::from(p.x) / 65535.0, f32::from(p.y) / 65535.0])
            .ok_or_else(|| bad("/heal/ops", "stroke_decode")),
    }
}

/// Puts the spot centre, or the first point of a translated stroke, at `to`.
#[allow(clippy::cast_precision_loss)] // image edges < 2^23
fn move_to(shape: &mut HealShape, to: [f32; 2], frame: &Frame) -> Result<(), IpcError> {
    let from = anchor(shape)?;
    match shape {
        HealShape::Spot { c, .. } => *c = to,
        HealShape::Stroke { strokes, .. } => {
            for s in strokes {
                let points: Vec<_> = decode(s)
                    .map_err(|_| bad("/heal/ops", "stroke_decode"))?
                    .points
                    .iter()
                    .map(|p| {
                        let at = [p.x, p.y].map(|v| f32::from(v) / 65535.0);
                        StrokePoint {
                            u: std::array::from_fn(|i| (at[i] + to[i] - from[i]).clamp(0.0, 1.0)),
                            pressure: 1.0,
                        }
                    })
                    .collect();
                let l0 = (frame.o[0] as f32, frame.o[1] as f32);
                *s = encode(&points, false, l0).map_err(|_| bad("/heal/ops", "stroke_decode"))?;
            }
        }
    }
    Ok(())
}

/// `strokeId` is `<sessionId>/<n>`.
fn stroke_number(stroke_id: &str) -> Result<u32, IpcError> {
    stroke_id
        .rsplit_once('/')
        .and_then(|(_, n)| n.parse().ok())
        .ok_or_else(not_found)
}
