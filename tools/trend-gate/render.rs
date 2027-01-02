//! Measure the shared CPU Develop path with a pinned sRGB output.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
};

use literaw_color::{
    ColorError,
    cat::bradford_xy,
    icc::TargetKind,
    measure::xyz_to_lab,
    primaries::{D50_XY, D65_XY, SRGB, mat_mul, mat_vec},
    transfer::Transfer,
};
use literaw_core::{
    geom::{CropRect, GeomMap, Orientation},
    graph::{
        AdapterClass, CacheBudget, CacheEntry, CacheError, CacheKey, CachePayload, CacheStats,
        DevelopConfig, DevelopExecutor, ExecError, MemoryNodeCache, NodeCache, NodeId,
        PreviewRequest, Quality, RenderCtx, SourceColor,
    },
    nodes::output::{BitDepth, OutputTarget, OutputTransform},
    params::{ChangeSource, DevelopParams, ParamError, ParamStore, SourceKind},
    pyramid::LinearImage,
};
use literaw_preset::{
    ApplyPlan, PresetFile, PresetGroup, ResolveError, apply_skin_protect, resolve, rule_of,
};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::metrics::{FaceMetrics, Status, background_status, measure_face};

#[derive(Debug, thiserror::Error)]
pub enum GateError {
    #[error("selected retouch recipe is not wired through preset application")]
    RecipeUnavailable,
    #[error("active retouch layers are unsupported by the shared Develop renderer")]
    RetouchUnavailable,
    #[error("candidate needs a LUT that is unavailable")]
    LutUnavailable,
    #[error("glow and halation are behind the fx-light gate, which the app keeps off")]
    LightEffectsUnavailable,
    #[error("missing preset baseline field {0}")]
    MissingField(String),
    #[error("render did not supply aligned, nonempty sRGB frames")]
    FrameUnavailable,
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Params(#[from] ParamError),
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    #[error(transparent)]
    Color(#[from] ColorError),
    #[error(transparent)]
    Render(#[from] ExecError),
}

pub fn apply_amount(
    file: &PresetFile,
    baseline: &DevelopParams,
    amount: u8,
    select_retouch: bool,
) -> Result<DevelopParams, GateError> {
    if select_retouch
        && file
            .retouch_recipe
            .as_ref()
            .is_some_and(|recipe| recipe.level > 0)
    {
        // T-R03-09 adds the R03 IPC. The L01 ApplyPlan still reports the recipe as skipped.
        return Err(GateError::RecipeUnavailable);
    }
    let groups: Vec<_> = file
        .groups
        .iter()
        .copied()
        .filter(|g| !g.opt_in())
        .collect();
    if groups.contains(&PresetGroup::Look)
        && (file.assets.lut.is_some()
            || file
                .params
                .pointer("/look/lut_id")
                .is_some_and(Value::is_string))
    {
        return Err(GateError::LutUnavailable);
    }
    let mut b = BTreeMap::new();
    collect(&file.params, "", &groups, &mut b);
    apply_skin_protect(file, &groups, &mut b, &mut Vec::new());
    let before = serde_json::to_value(baseline)?;
    let a = b
        .keys()
        .map(|path| {
            let v = before
                .pointer(path)
                .ok_or_else(|| GateError::MissingField(path.clone()))?;
            Ok((path.clone(), v.clone()))
        })
        .collect::<Result<_, GateError>>()?;
    let plan = ApplyPlan {
        preset_id: file.id.clone(),
        preset_hash: *blake3::hash(&serde_json::to_vec(file)?).as_bytes(),
        groups,
        a,
        b,
        wb_a: None, // `wb` is opt-in, so the default groups never carry it
    };
    let mut store = ParamStore::new(baseline.clone(), SourceKind::Raw);
    let patch = resolve(&plan, f32::from(amount) / 100.0)?;
    store.apply_merge_patch(&patch, None, None, ChangeSource::Preset)?;
    let params = store.get().clone();
    if params.effects.glow.amount > 0 || params.effects.halation.amount > 0 {
        return Err(GateError::LightEffectsUnavailable);
    }
    Ok(params)
}

fn collect(value: &Value, path: &str, groups: &[PresetGroup], b: &mut BTreeMap<String, Value>) {
    if let Some(map) = value.as_object() {
        for (key, leaf) in map {
            collect(leaf, &format!("{path}/{key}"), groups, b);
        }
    } else if rule_of(path)
        .and_then(|(_, g)| g)
        .is_some_and(|g| groups.contains(&g))
    {
        b.insert(path.to_owned(), value.clone());
    }
}

/// Observe N17 at the cache boundary so clip and nonfinite checks see float N18 output.
/// The preview API returns quantized pixels, which round near-white up and hide NaN.
struct ProbeCache {
    inner: MemoryNodeCache,
    n17: Mutex<Option<Arc<CacheEntry>>>,
}

impl ProbeCache {
    fn observe(&self, entry: &Arc<CacheEntry>) {
        if entry.node == NodeId("N17") {
            *self.n17.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(entry));
        }
    }
}

impl NodeCache for ProbeCache {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>> {
        let entry = self.inner.get(key)?;
        self.observe(&entry);
        Some(entry)
    }

    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError> {
        let entry = self.inner.insert(key, entry)?;
        self.observe(&entry);
        Ok(entry)
    }

    fn evict_to(&self, target_bytes: u64) {
        self.inner.evict_to(target_bytes);
    }

    fn relieve(&self) {
        self.inner.relieve();
    }

    fn stats(&self) -> CacheStats {
        self.inner.stats()
    }

    fn clear_session(&self, session: &str) {
        self.inner.clear_session(session);
    }
}

pub struct RenderProbe<'a> {
    source: &'a LinearImage,
    exec: DevelopExecutor,
    cache: Arc<ProbeCache>,
    map: GeomMap,
    output: Arc<OutputTransform>,
    ctx: RenderCtx,
}

impl<'a> RenderProbe<'a> {
    pub fn new(source: &'a LinearImage, color: SourceColor) -> Result<Self, GateError> {
        let dims = (source.w, source.h);
        if source.w == 0
            || source.h == 0
            || source.data.len() as u64 != u64::from(source.w) * u64::from(source.h)
        {
            return Err(GateError::FrameUnavailable);
        }
        let identity = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let map = GeomMap {
            src_size: dims,
            out_size: dims,
            out_scale: 1.0,
            lens: None,
            orient: Orientation::from_exif(1),
            h: identity,
            h_inv: identity,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                angle_deg: 0.0,
            },
        };
        let cache = Arc::new(ProbeCache {
            inner: MemoryNodeCache::new(CacheBudget::detect(None, false, 0)),
            n17: Mutex::default(),
        });
        let exec = DevelopExecutor::new(
            DevelopConfig {
                color,
                long_edge_l0: source.w.max(source.h),
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            Arc::<ProbeCache>::clone(&cache),
        )?;
        let output = Arc::new(OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )?);
        let ctx = RenderCtx {
            source_fast_hash: "trend-source".into(),
            decoder_version: "post-n04".into(),
            working_space: "Rec.2020",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        };
        Ok(Self {
            source,
            exec,
            cache,
            map,
            output,
            ctx,
        })
    }

    pub fn render(&mut self, params: &DevelopParams) -> Result<Vec<[f32; 3]>, GateError> {
        if DevelopExecutor::has_unsupported_retouch(params, false) {
            return Err(GateError::RetouchUnavailable);
        }
        self.cache
            .n17
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let frame = self.exec.render_linear(
            self.source,
            &PreviewRequest {
                params,
                map: &self.map,
                ctx: &self.ctx,
                session: "trend-gate",
                level: 0,
                quality: Quality::Export,
                pyramid_gen: 0,
                output: Some(Arc::clone(&self.output)),
                cancel: &CancellationToken::new(),
            },
        )?;
        let entry = self
            .cache
            .n17
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or(GateError::FrameUnavailable)?;
        let CachePayload::Cpu(rgb) = &entry.payload else {
            return Err(GateError::FrameUnavailable);
        };
        let (pixels, remainder) = rgb.as_chunks::<3>();
        if !remainder.is_empty() || pixels.len() != frame.rgba8.len() / 4 {
            return Err(GateError::FrameUnavailable);
        }
        Ok(pixels
            .iter()
            .map(|&p| {
                if p.into_iter().all(f32::is_finite) {
                    self.output.encode(p)
                } else {
                    [f32::NAN; 3]
                }
            })
            .collect())
    }
}

pub struct Pair {
    before_lab: Vec<[f64; 3]>,
    after_lab: Vec<[f64; 3]>,
    newly_clipped: Vec<bool>,
    nonfinite: usize,
}

impl Pair {
    pub fn face(&self, skin: &[bool]) -> Option<FaceMetrics> {
        measure_face(&self.before_lab, &self.after_lab, &self.newly_clipped, skin)
    }

    pub fn background_status(&self) -> Status {
        background_status(
            self.nonfinite,
            self.newly_clipped.iter().filter(|&&v| v).count(),
            self.before_lab.len(),
        )
    }
}

pub fn compare(before: &[[f32; 3]], after: &[[f32; 3]]) -> Result<Pair, GateError> {
    if before.is_empty() || before.len() != after.len() {
        return Err(GateError::FrameUnavailable);
    }
    let xyz_d50 = mat_mul(&bradford_xy(D65_XY, D50_XY)?, &SRGB.rgb_to_xyz()?);
    let white = D50_XY.to_xyz()?;
    let lab = |p: [f32; 3]| {
        if p.into_iter().any(|v| !v.is_finite()) {
            return [f64::NAN; 3];
        }
        let linear = p.map(|v| Transfer::Srgb.decode(f64::from(v)));
        xyz_to_lab(mat_vec(&xyz_d50, linear), white)
    };
    let clipped = |p: [f32; 3]| p.into_iter().any(|v| v >= 1.0);
    let nonfinite = before
        .iter()
        .zip(after)
        .filter(|(a, b)| a.iter().chain(*b).any(|v| !v.is_finite()))
        .count();
    Ok(Pair {
        before_lab: before.iter().copied().map(lab).collect(),
        after_lab: after.iter().copied().map(lab).collect(),
        newly_clipped: before
            .iter()
            .zip(after)
            .map(|(&a, &b)| !clipped(a) && clipped(b))
            .collect(),
        nonfinite,
    })
}
