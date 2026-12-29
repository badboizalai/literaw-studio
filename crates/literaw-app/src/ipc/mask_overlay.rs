//! Mask overlay data (SPEC-M01 REQ-M01-21, T-M01-13): the α of one mask as an R8 (grayscale) PNG
//! behind `literaw://mask/{sessionId}/{maskId}?v=`, and the overlay mode of each session. The α is
//! in frame O; U04 maps it onto the canvas and applies the mode (DEC-100). Nothing here touches
//! the params, so export is unaffected.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use literaw_core::mask::analytic::{linear, radial};
use literaw_core::mask::combine::combine_components;
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::feather::{FeatherPlan, resample};
use literaw_core::mask::refine::{JointBilateral, run_chain};
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer};
use literaw_core::mask::stroke_codec::RASTER_MAX_EDGE;
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::mask::{Mask, Shape, UvO};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG};
use tauri::http::{HeaderValue, Response, StatusCode, Uri};

use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::version::SessionRegistry;
use crate::session::edit_session::EditSession;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OverlayMode {
    Red,
    Bw,
    ColorOnBw,
    Off,
}

/// The overlay of each open session; never written to the sidecar.
#[derive(Debug, Default)]
pub struct MaskOverlays(Mutex<BTreeMap<String, (String, OverlayMode)>>);

impl MaskOverlays {
    /// `mode: Off` or no `mask_id` turns the overlay off.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown session or mask.
    pub fn set(
        &self,
        sessions: &SessionRegistry,
        session_id: &str,
        mask_id: Option<&str>,
        mode: OverlayMode,
    ) -> Result<(), IpcError> {
        let session = sessions.get(session_id)?;
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match mask_id {
            Some(id) if mode != OverlayMode::Off => {
                mask_of(&session, id)?;
                all.insert(session_id.to_owned(), (id.to_owned(), mode));
            }
            _ => {
                all.remove(session_id);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn get(&self, session_id: &str) -> Option<(String, OverlayMode)> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(session_id).cloned()
    }
}

fn mask_of(session: &EditSession, mask_id: &str) -> Result<Mask, IpcError> {
    let params = session.params().params;
    let value = params.0["masks"]
        .as_array()
        .and_then(|masks| masks.iter().find(|m| m["id"] == mask_id))
        .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
    Mask::deserialize(value).map_err(|_| IpcError::new(ErrorCode::InvalidState))
}

/// The URL of the α of `mask_id`; `v` changes with every params change.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown session or mask.
pub fn overlay_url(
    sessions: &SessionRegistry,
    session_id: &str,
    mask_id: &str,
) -> Result<String, IpcError> {
    let session = sessions.get(session_id)?;
    mask_of(&session, mask_id)?;
    let v = session.version();
    Ok(format!("literaw://mask/{session_id}/{mask_id}?v={v}"))
}

/// The grid of the α plane; `uv = px / size`, as the merged raster.
struct Grid {
    o: [u32; 2],
    size: [u32; 2],
}

impl CoordMap for Grid {
    #[allow(clippy::cast_precision_loss)] // size ≤ 2048
    fn s_to_o(&self, _level: u8, px: [f32; 2]) -> UvO {
        [px[0] / self.size[0] as f32, px[1] / self.size[1] as f32]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.o
    }
}

fn unavailable() -> IpcError {
    IpcError::new(ErrorCode::InvalidState)
}

fn component(shape: &Shape, grid: &Grid, level: u8) -> Result<Vec<f32>, IpcError> {
    let [w, h] = grid.size;
    let geometric = |alpha: &dyn Fn(UvO) -> f32| -> Vec<f32> {
        #[allow(clippy::cast_precision_loss)] // size ≤ 2048
        (0..h)
            .flat_map(|y| (0..w).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
            .map(|px| alpha(grid.s_to_o(level, px)))
            .collect()
    };
    Ok(match shape {
        Shape::Linear { p0, p1 } => geometric(&linear(*p0, *p1, grid.o)),
        Shape::Radial {
            c,
            rx,
            ry,
            angle_deg,
            edge,
        } => geometric(&radial(*c, [*rx, *ry], *angle_deg, *edge, grid.o, level)),
        Shape::Brush { strokes, raster } => {
            let region = RenderRegion {
                level,
                x: 0,
                y: 0,
                w,
                h,
            };
            // shortcut: Auto Mask needs the neutral guide, which the app has once the real
            // pipeline is wired (T-P11-15).
            CpuStrokes {
                base: raster.as_ref(),
            }
            .rasterize(strokes, region, grid, None)
            .map_err(|_| unavailable())?
            .into_iter()
            .map(|a| f32::from(a) / 65535.0)
            .collect()
        }
        // REQ-M01-13: a plane that is not there is α = 0. shortcut: no AI mask job runs behind a
        // session yet (M04/M05).
        Shape::Ai { .. } => vec![0.0; w as usize * h as usize],
        // shortcut: range masks read the N14 input, which the app has no access to until T-P11-15.
        Shape::Luminance { .. } | Shape::Color { .. } => return Err(unavailable()),
    })
}

/// `(width, height, α)` of `mask_id` as 8 bits, long edge ≤ 2048, computed as REQ-M01-11.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown mask; `E_INVALID_STATE` before the image is decoded, or for a mask
/// that needs image data the app does not have yet (range, Auto Mask, `refine.smooth`).
pub fn overlay_alpha(
    session: &EditSession,
    mask_id: &str,
) -> Result<(u32, u32, Vec<u8>), IpcError> {
    let mask = mask_of(session, mask_id)?;
    mask.validate().map_err(|_| unavailable())?;
    // shortcut: edge-aware smoothing needs the neutral guide (T-P11-15).
    if mask.refine.smooth > 0.0 {
        return Err(unavailable());
    }
    let params = session.store().get().clone();
    let o = session
        .preset_map(&params)
        .ok_or_else(unavailable)?
        .o_pixel_size();
    let o_long = o[0].max(o[1]);
    let mut level = 0u8;
    while o_long.div_ceil(1 << level) > RASTER_MAX_EDGE {
        level += 1;
    }
    let size = o.map(|n| n.div_ceil(1 << level));
    let grid = Grid { o, size };
    let [w, h] = size.map(|n| n as usize);

    let mut alpha = component(&mask.base, &grid, level)?;
    for c in &mask.components {
        let layer = component(&c.shape, &grid, level)?;
        combine_components(&mut alpha, &[(c, &layer)]);
    }
    let mut plane = Plane { w, h, data: alpha };

    let mut plan = FeatherPlan::new(mask.feather, o_long, level);
    if plan.level > level {
        let factor = 1usize << (plan.level - level);
        let roi = [0, 0, w.div_ceil(factor), h.div_ceil(factor)];
        plane = resample(&plane, level, plan.level, roi);
    } else {
        // A finer feather level than the overlay grid: blur on the grid instead.
        plan = FeatherPlan {
            level,
            sigma_px: plan.sigma_px / f32::from(1u16 << (level - plan.level)),
        };
    }
    let smoother = JointBilateral::at_level(o_long, level);
    let out = run_chain(&plane, &[], &mask, &smoother, &plan, level, [0, 0, w, h]);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
    let r8 = out
        .data
        .iter()
        .map(|&a| (a * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    Ok((size[0], size[1], r8))
}

fn png_r8(width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(out)
}

/// Answers `literaw://mask/{sessionId}/{maskId}`; only ids, never a path (binary-frames §4).
#[must_use]
pub fn respond(sessions: &SessionRegistry, uri: &Uri) -> Response<Vec<u8>> {
    answer(sessions, uri).unwrap_or_else(|| {
        let mut response = Response::new(Vec::new());
        *response.status_mut() = StatusCode::NOT_FOUND;
        response
    })
}

fn answer(sessions: &SessionRegistry, uri: &Uri) -> Option<Response<Vec<u8>>> {
    // `literaw://mask/s/m1` has the route as host; WebView2 has it as the first path segment.
    let mut parts = uri.path().split('/').filter(|p| !p.is_empty());
    let route = match uri.host() {
        Some("mask") => "mask",
        _ => parts.next()?,
    };
    let (session_id, mask_id) = (parts.next()?, parts.next()?);
    if route != "mask" || parts.next().is_some() {
        return None;
    }
    let session = sessions.get(session_id).ok()?;
    let etag = format!("\"{}\"", session.version());
    let (w, h, data) = overlay_alpha(&session, mask_id).ok()?;
    let mut response = Response::new(png_r8(w, h, &data).ok()?);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(ETAG, HeaderValue::from_str(&etag).ok()?);
    Some(response)
}

/// # Errors
/// See [`MaskOverlays::set`].
#[tauri::command]
pub async fn mask_set_overlay(
    sessions: State<'_, SessionRegistry>,
    overlays: State<'_, Arc<MaskOverlays>>,
    session_id: String,
    mask_id: Option<String>,
    mode: OverlayMode,
) -> Result<(), IpcError> {
    ipc_guard("mask_set_overlay", || async {
        overlays.set(&sessions, &session_id, mask_id.as_deref(), mode)
    })
    .await
}

/// # Errors
/// See [`overlay_url`].
#[tauri::command]
pub async fn mask_get_overlay(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
) -> Result<String, IpcError> {
    ipc_guard("mask_get_overlay", || async {
        overlay_url(&sessions, &session_id, &mask_id)
    })
    .await
}
