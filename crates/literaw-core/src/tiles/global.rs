//! SPEC-P11 T-P11-12 — shared 1/8-resolution passes (REQ-P11-15).

use std::collections::HashMap;
use std::sync::Arc;

use crate::graph::{
    CacheKey, ExecError, ExecRequest, NodeId, Quality, Roi, cache_key, default_registry,
};
use crate::params::params_hash;
use crate::pyramid::{LinearImage, PreviewPyramid};

const GLOBAL_LEVEL: u8 = 3;

/// Immutable intermediate textures and statistics for one global node.
/// The renderer chooses the texture type (e.g. CPU pixels or a GPU texture handle).
#[derive(Debug)]
pub struct GlobalData<T> {
    pub key: CacheKey,
    pub textures: Vec<T>,
    pub stats: Vec<f32>,
}

impl GlobalData<LinearImage> {
    /// Samples a CPU texture at normalized full-image coordinates. Tile callers must
    /// include the tile origin when mapping pixels to these coordinates.
    /// The sampler clamps to edge texels and returns `None` for an invalid texture or UV.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn sample(&self, texture: usize, uv: [f64; 2]) -> Option<[f32; 4]> {
        let LinearImage { w, h, data } = self.textures.get(texture)?;
        let (w, h) = (*w, *h);
        if w == 0
            || h == 0
            || (w as usize).checked_mul(h as usize) != Some(data.len())
            || !uv.into_iter().all(f64::is_finite)
        {
            return None;
        }
        let axis = |coord: f64, extent: u32| {
            let last = extent - 1;
            let texel = coord
                .mul_add(f64::from(extent), -0.5)
                .clamp(0.0, f64::from(last));
            let lo = texel as u32;
            (lo, (lo + 1).min(last), texel - f64::from(lo))
        };
        let (x0, x1, fx) = axis(uv[0], w);
        let (y0, y1, fy) = axis(uv[1], h);
        let at = |x, y| data[y as usize * w as usize + x as usize];
        let [top_left, top_right, bottom_left, bottom_right] =
            [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
        let mix = |a: f64, b: f64, f: f64| (b - a).mul_add(f, a);
        Some(std::array::from_fn(|i| {
            let top = mix(f64::from(top_left[i]), f64::from(top_right[i]), fx);
            let bottom = mix(f64::from(bottom_left[i]), f64::from(bottom_right[i]), fx);
            mix(top, bottom, fy) as f32
        }))
    }
}

/// One current result per global node. A session shares this cache between preview
/// and export and keeps the returned handles for as long as their render needs them.
pub struct GlobalPasses<T> {
    entries: HashMap<NodeId, Arc<GlobalData<T>>>,
}

impl<T> Default for GlobalPasses<T> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<T> GlobalPasses<T> {
    /// Runs a node's preparation on the full L3 image on a cache miss. Supply the
    /// key of the node's upstream L3 input, including the pyramid generation and
    /// preceding edits, so a refined or changed input invalidates this result.
    /// The preparation uses the node's declared parameter sections and must be
    /// identical for every render level, ROI and quality.
    ///
    /// # Errors
    /// Returns an error for a non-global node, a missing or empty L3 on a cache
    /// miss, cancellation, or a failed preparation.
    pub fn compute(
        &mut self,
        req: &ExecRequest<'_>,
        node: NodeId,
        l3_input_key: CacheKey,
        pyramid: &PreviewPyramid,
        prepare: impl FnOnce(&LinearImage) -> Result<(Vec<T>, Vec<f32>), ExecError>,
    ) -> Result<Arc<GlobalData<T>>, ExecError> {
        self.compute_with_input(
            req,
            node,
            l3_input_key,
            pyramid.dims(GLOBAL_LEVEL),
            None,
            b"global-pass",
            || {
                let image = pyramid
                    .level(GLOBAL_LEVEL)
                    .filter(|image| !image.data.is_empty())
                    .ok_or_else(|| ExecError::Other("global pass needs a full L3 image".into()))?;
                prepare(image)
            },
        )
    }

    /// Runs a global node's preparation on an intermediate whole-image L3 input (such as N15's
    /// full-frame L3 output for N16) on a cache miss (CHG-0097).
    ///
    /// `l3_input_key` identifies the upstream full-frame L3 pixels. When `params_digest` is
    /// `None`, the node's declared registry sections are hashed; pass `Some` to key only on
    /// preparation-specific fields (e.g. glow/halation without grain/vignette). `extra_key`
    /// covers resolved non-section inputs such as `D_V` affecting σ. The result is keyed
    /// independently of output ROI, level, quality and display profile.
    ///
    /// # Errors
    /// Returns an error for a non-global node, empty `l3_dims` on a cache miss, cancellation,
    /// or a failed preparation.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_input(
        &mut self,
        req: &ExecRequest<'_>,
        node: NodeId,
        l3_input_key: CacheKey,
        l3_dims: (u32, u32),
        params_digest: Option<[u8; 32]>,
        extra_key: &[u8],
        prepare: impl FnOnce() -> Result<(Vec<T>, Vec<f32>), ExecError>,
    ) -> Result<Arc<GlobalData<T>>, ExecError> {
        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let desc = default_registry()
            .get(node)
            .filter(|desc| desc.is_global())
            .ok_or_else(|| ExecError::Other(format!("{} is not a global node", node.0)))?;
        let (w, h) = l3_dims;
        let mut ctx = req.ctx.clone();
        ctx.display_profile = None; // Global passes are upstream of the output transform.
        let digest = params_digest.unwrap_or_else(|| params_hash(req.params, desc.sections));
        let key = cache_key(
            desc,
            &digest,
            &[l3_input_key],
            extra_key,
            Roi { x: 0, y: 0, w, h },
            GLOBAL_LEVEL,
            Quality::Settled,
            &ctx,
        );

        let cached = self.entries.get(&node).filter(|data| data.key == key);
        let _span = tracing::debug_span!(
            "global_pass",
            sessionId = req.session,
            node = node.0,
            cache_hit = cached.is_some()
        )
        .entered();
        if let Some(data) = cached {
            return Ok(Arc::clone(data));
        }
        if w == 0 || h == 0 {
            return Err(ExecError::Other("global pass needs a full L3 image".into()));
        }
        let (textures, stats) = prepare()?;
        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let data = Arc::new(GlobalData {
            key,
            textures,
            stats,
        });
        self.entries.insert(node, Arc::clone(&data));
        Ok(data)
    }
}
