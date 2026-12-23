//! `dev_color_sample` (SPEC-P07 REQ-P07-10, T-P07-10): the colour of the N11 input under the cursor,
//! approximated as the cached N08 output + N09 on the CPU (no N10/N10D).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_color::curvespace::perceptual_luma;
use literaw_color::drt::DRT_V1;
use literaw_color::oklab::{OklabWork, lch_from_lab};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{CacheEntry, CachePayload, NodeExec, NodeId, NodeInput, Roi};
use literaw_core::nodes::curve::node::CurveNode;
use literaw_core::nodes::demosaic::Quality;
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS, band_weights, chroma_gate};
use literaw_core::nodes::hsl::tat::{HslChannel, hsl_tat_patch as tat_patch};
use literaw_core::params::DevelopParams;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::ipc_guard_with_request;
use crate::ipc::version::SessionRegistry;
use crate::session::commands::ParamsJson;

const MAX_RADIUS: u8 = 8;

/// Response of `dev_color_sample` (contract `hsl_grading.schema.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ColorSample {
    /// (L, C, h°).
    pub oklch: [f32; 3],
    /// Already multiplied by the chroma gate; band order of `params.hsl`.
    pub band_weights: [f32; 8],
    /// Shadows, midtones, highlights.
    pub zone_weights: [f32; 3],
    /// Full-resolution source pixel under the cursor.
    pub source_xy: [f32; 2],
}

/// The N08 output of a session at display level, linear RGB interleaved, and its view mapping.
pub struct SampleFrame {
    pub n08: Arc<[f32]>,
    pub width: u32,
    pub height: u32,
    pub map: GeomMap,
}

/// Tauri state the renderer publishes into.
///
/// shortcut: nothing publishes yet (no node pipeline behind a session, T-P11-15), so the app answers
/// `E_INVALID_STATE`; the publisher must also `remove` on close and, if the N08 entry is evicted,
/// render the L3 region instead (plan §2.5).
#[derive(Default)]
pub struct SampleFrames(Mutex<BTreeMap<String, Arc<SampleFrame>>>);

impl SampleFrames {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<SampleFrame>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, session_id: &str, frame: SampleFrame) {
        self.lock().insert(session_id.to_owned(), Arc::new(frame));
    }

    pub fn remove(&self, session_id: &str) {
        self.lock().remove(session_id);
    }

    fn get(&self, session_id: &str) -> Option<Arc<SampleFrame>> {
        self.lock().get(session_id).cloned()
    }
}

/// Average colour and HSL/grading weights of the (2r+1)² window at view point `(x, y)`.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_STATE` before its first frame;
/// `E_INVALID_ARG{path:"color_sample", reason:"out_of_bounds"|"radius"}`.
#[tauri::command]
pub async fn dev_color_sample(
    sessions: State<'_, SessionRegistry>,
    frames: State<'_, SampleFrames>,
    session_id: String,
    x: f64,
    y: f64,
    radius: u8,
) -> Result<ColorSample, IpcError> {
    ipc_guard_with_request("dev_color_sample", &(&session_id, x, y, radius), || async {
        let resp = sessions.get(&session_id)?.params();
        let frame = frames
            .get(&session_id)
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let params = DevelopParams::from_sparse_json(&resp.params.0, resp.source_kind)?;
        sample(&frame, &params, x, y, radius)
    })
    .await
}

/// `hsl_tat_patch` (REQ-P07-11): JSON Merge Patch for a TAT drag of `delta` on `channel`, weighted by
/// the sample's band weights and applied to the session's current HSL.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn hsl_tat_patch(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    sample: ColorSample,
    channel: HslChannel,
    delta: i16,
) -> Result<ParamsJson, IpcError> {
    ipc_guard_with_request("hsl_tat_patch", &(&session_id, channel, delta), || async {
        let resp = sessions.get(&session_id)?.params();
        let params = DevelopParams::from_sparse_json(&resp.params.0, resp.source_kind)?;
        Ok::<_, IpcError>(ParamsJson(tat_patch(
            &sample.band_weights.map(f64::from),
            channel,
            delta,
            &params.hsl,
        )))
    })
    .await
}

fn invalid(reason: &'static str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", "color_sample")
        .with_param("reason", reason)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names // x, y, L, C, h as in the spec
)] // pixel indices are clamped to the image; the response is f32
fn sample(
    frame: &SampleFrame,
    params: &DevelopParams,
    x: f64,
    y: f64,
    radius: u8,
) -> Result<ColorSample, IpcError> {
    if radius > MAX_RADIUS {
        return Err(invalid("radius"));
    }
    let (out_w, out_h) = frame.map.out_size;
    let inside = (0.0..f64::from(out_w)).contains(&x) && (0.0..f64::from(out_h)).contains(&y);
    let source = inside
        .then(|| frame.map.view_to_source([x, y]))
        .flatten()
        .ok_or_else(|| invalid("out_of_bounds"))?;

    // Window around the cached pixel that holds `source`, cut at the image edges.
    let span = |s: f64, src: u32, len: u32| {
        let at = ((s * f64::from(len) / f64::from(src)) as u32).min(len.saturating_sub(1));
        let r = u32::from(radius);
        at.saturating_sub(r)..(at + r + 1).min(len)
    };
    let cols = span(source[0], frame.map.src_size.0, frame.width);
    let rows = span(source[1], frame.map.src_size.1, frame.height);
    let roi = Roi {
        x: cols.start,
        y: rows.start,
        w: cols.end - cols.start,
        h: rows.end - rows.start,
    };
    let row_len = frame.width as usize * 3;
    let mut window = Vec::with_capacity(roi.w as usize * roi.h as usize * 3);
    for row in rows {
        let from = row as usize * row_len + cols.start as usize * 3;
        let px = frame.n08.get(from..from + roi.w as usize * 3);
        window.extend_from_slice(px.ok_or_else(|| IpcError::new(ErrorCode::Unknown))?);
    }

    let curved = apply_curve(window, roi, params)?;
    let work = OklabWork::new().map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    let mut sum = [0.0f64; 3];
    for px in curved.chunks_exact(3) {
        let lab = work.from_work([px[0], px[1], px[2]].map(f64::from));
        for (s, v) in sum.iter_mut().zip(lab) {
            *s += v;
        }
    }
    let mean = sum.map(|s| s / (curved.len() / 3) as f64);
    let [l, c, h] = lch_from_lab(mean);
    let hue = h.to_degrees().rem_euclid(360.0);
    let gate = chroma_gate(&HSL_CONSTS, c);
    let bands = band_weights(&BandCenters::compute(), hue).map(|w| (w * gate) as f32);
    let lp = perceptual_luma(&DRT_V1, work.to_work(mean).map(|v| v as f32));
    Ok(ColorSample {
        oklch: [l as f32, c as f32, hue as f32],
        band_weights: bands,
        zone_weights: zone_weights(
            f64::from(lp),
            params.grading.blending.into(),
            params.grading.balance.into(),
        ),
        source_xy: source.map(|v| v as f32),
    })
}

/// N09 on the window; neutral curves return the input.
fn apply_curve(px: Vec<f32>, roi: Roi, params: &DevelopParams) -> Result<Arc<[f32]>, IpcError> {
    let unknown = || IpcError::new(ErrorCode::Unknown);
    let entry = Arc::new(CacheEntry::new(
        CachePayload::Cpu(px.into()),
        0,
        NodeId("N08"),
        0,
        String::new(),
    ));
    let out = CurveNode
        .run_cpu(
            params,
            NodeInput {
                inputs: &[entry],
                roi,
                level: 0,
                quality: Quality::Export,
                cancel: &CancellationToken::new(),
            },
        )
        .map_err(|_| unknown())?;
    match &out.payload {
        CachePayload::Cpu(data) => Ok(data.clone()),
        _ => Err(unknown()),
    }
}

/// REQ-P07-12 masks (plan §2.7).
///
/// shortcut: T-P07-06 (`grading::masks::zone_masks`) is not merged; call it here once it is.
#[allow(clippy::cast_possible_truncation)] // weights in [0, 1]
fn zone_weights(lp: f64, blending: f64, balance: f64) -> [f32; 3] {
    let pivot = 0.5 - 0.25 * balance / 100.0;
    let tau = 0.1 + 0.2 * blending / 100.0;
    let step = |centre: f64| {
        let t = ((lp - centre + tau) / (2.0 * tau)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let shadows = 1.0 - step(0.6 * pivot);
    let highlights = step(pivot + 0.4 * (1.0 - pivot));
    let masks = [shadows, (1.0 - shadows - highlights).max(0.0), highlights];
    let total: f64 = masks.iter().sum();
    masks.map(|m| (m / total) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Plan §2.7 defaults: c_s = 0.30, c_h = 0.70, τ = 0.2.
    #[test]
    fn zone_weights_match_the_plan_defaults() {
        for (lp, want) in [
            (0.1, [1.0, 0.0, 0.0]),
            (0.3, [0.5, 0.5, 0.0]),
            (0.5, [0.0, 1.0, 0.0]),
            (0.9, [0.0, 0.0, 1.0]),
        ] {
            let got = zone_weights(lp, 50.0, 0.0);
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 1e-6, "{lp}: {got:?}");
            }
        }
    }
}
