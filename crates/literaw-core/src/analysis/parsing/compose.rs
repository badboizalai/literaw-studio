//! Ghép `face_skin`/`body_skin`/`neck`, chiếu `protect` toàn cục và gán mặt sở hữu
//! (Voronoi có trọng số — SPEC-M04 REQ-M04-04, plan §2.5, Q10).
#![forbid(unsafe_code)]

use std::sync::Arc;

use literaw_ai::{
    face::{Affine2, AnalysisSpace, Face, PointN, regions::FACE_OVAL},
    parsing::{
        FaceMasks, MaskClass, MaskPlane, MaskSource, invert_affine2, signed_distance_polygon,
        smoothstep,
    },
};
use rayon::prelude::*;

use super::confidence::{face_quality_factor, plane_confidence};

/// Giá trị trong `face_owner` biểu thị pixel không thuộc khuôn mặt nào (`mask-format.md` §3).
pub const FACE_OWNER_NONE: u8 = u8::MAX;
/// Độ giãn `face_oval` để gán mặt sở hữu `face_skin`: `0,15 · face_w` (plan §2.5).
pub const FACE_OWNER_DILATE_RATIO: f32 = 0.15;
/// Chiều cao dải cổ dưới cằm theo Q10: `0,60 · face_h`.
pub const NECK_HEIGHT_RATIO: f32 = 0.60;
/// Chiều rộng dải cổ theo Q10: `1,10 · face_w`.
pub const NECK_WIDTH_RATIO: f32 = 1.10;
/// Landmark cằm (`chin` trong `NME34`, `regions.rs`).
const CHIN_IDX: usize = 152;

/// Ma trận affine chuẩn từ pixel lưới mask toàn cục `(w × h)` sang analysis space `[0, 1]²`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước lưới mask ≤ 4096
pub fn global_to_analysis(w: u32, h: u32) -> Affine2 {
    let inv_w = if w > 0 { 1.0 / w as f32 } else { 0.0 };
    let inv_h = if h > 0 { 1.0 / h as f32 } else { 0.0 };
    Affine2 {
        m: [[inv_w, 0.0, 0.0], [0.0, inv_h, 0.0]],
    }
}

/// Lượng tử hóa xác suất tuyến tính `α ∈ [0, 1]` sang R8 `u8`.
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // giá trị đã kẹp [0, 255]
pub fn alpha_to_u8(alpha: f32) -> u8 {
    if !alpha.is_finite() {
        return 0;
    }
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Công thức ghép `face_skin` theo plan §2.5 & REQ-M04-04 (`contracts/parsing_types.rs`):
/// `face_skin = P_fs · (1 − protect) · (1 − P_hair)`, bảo đảm `face_skin ≤ 1 − protect` từng pixel.
#[must_use]
pub fn face_skin_compose(p_fs: &[f32], protect: &[f32], p_hair: &[f32]) -> Vec<f32> {
    let n = p_fs.len().min(protect.len()).min(p_hair.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let fs = clamp01(p_fs[i]);
        let pr = clamp01(protect[i]);
        let hr = clamp01(p_hair[i]);
        let upper = 1.0 - pr;
        let val = (fs * upper * (1.0 - hr)).min(upper).clamp(0.0, 1.0);
        out.push(val);
    }
    out
}

/// Lượng tử hóa `face_skin` sang R8 `u8` đồng thời bảo toàn tuyệt đối bất biến
/// `face_skin_u8[i] ≤ 255 − protect_u8[i]` (tránh sai lệch 1 mức do làm tròn 0,5).
#[must_use]
pub fn face_skin_to_u8_protected(face_skin: &[f32], protect_u8: &[u8]) -> Vec<u8> {
    let n = face_skin.len().min(protect_u8.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let max_allowed = u8::MAX.saturating_sub(protect_u8[i]);
        out.push(alpha_to_u8(face_skin[i]).min(max_allowed));
    }
    out
}

/// Công thức ghép `body_skin` theo plan §2.5: `body_skin = P_bs · (1 − P_hair)`.
#[must_use]
pub fn body_skin_compose(p_bs: &[f32], p_hair: &[f32]) -> Vec<f32> {
    let n = p_bs.len().min(p_hair.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let bs = clamp01(p_bs[i]);
        let hr = clamp01(p_hair[i]);
        out.push((bs * (1.0 - hr)).clamp(0.0, 1.0));
    }
    out
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ pixel plane cục bộ đã kẹp trong [0, w-1] × [0, h-1]
fn sample_plane_u8_bilinear(plane: &MaskPlane, x: f32, y: f32) -> f32 {
    let max_x = plane.w - 1;
    let max_y = plane.h - 1;
    let cx = x.clamp(0.0, max_x as f32);
    let cy = y.clamp(0.0, max_y as f32);
    let x0 = cx.floor() as u32;
    let y0 = cy.floor() as u32;
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;
    let wx0 = 1.0 - fx;
    let wy0 = 1.0 - fy;

    let p00 = f32::from(plane.data[(y0 * plane.w + x0) as usize]);
    let p10 = f32::from(plane.data[(y0 * plane.w + x1) as usize]);
    let p01 = f32::from(plane.data[(y1 * plane.w + x0) as usize]);
    let p11 = f32::from(plane.data[(y1 * plane.w + x1) as usize]);
    let top = p00 * wx0 + p10 * fx;
    let bot = p01 * wx0 + p11 * fx;
    ((top * wy0 + bot * fy) / 255.0).clamp(0.0, 1.0)
}

/// Chiếu các plane `protect` cục bộ của mọi khuôn mặt lên lưới mask toàn cục `(mask_w × mask_h)`
/// (lấy `max` từng pixel). Trả `(protect_f32, protect_u8)`.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // kích thước lưới mask ≤ 4096
pub fn global_protect_map(faces: &[FaceMasks], mask_w: u32, mask_h: u32) -> (Vec<f32>, Vec<u8>) {
    let len = (mask_w as usize).saturating_mul(mask_h as usize);
    let mut protect_f = vec![0.0f32; len];
    if len == 0 {
        return (protect_f, Vec::new());
    }

    let dw = mask_w as f32;
    let dh = mask_h as f32;
    let inv_w = 1.0 / dw;
    let inv_h = 1.0 / dh;

    for fm in faces {
        let Some(plane) = fm.planes.get(&MaskClass::Protect) else {
            continue;
        };
        if plane.w == 0
            || plane.h == 0
            || plane.data.len() != (plane.w as usize).saturating_mul(plane.h as usize)
        {
            continue;
        }
        let Some(analysis_to_local) = invert_affine2(&plane.to_analysis) else {
            continue;
        };

        let lw = plane.w as f32;
        let lh = plane.h as f32;
        let corners = [
            PointN { x: 0.0, y: 0.0 },
            PointN { x: lw, y: 0.0 },
            PointN { x: 0.0, y: lh },
            PointN { x: lw, y: lh },
        ];
        let (mut gx0, mut gx1) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut gy0, mut gy1) = (f32::INFINITY, f32::NEG_INFINITY);
        for c in corners {
            let p = plane.to_analysis.apply(c);
            gx0 = gx0.min(p.x * dw);
            gx1 = gx1.max(p.x * dw);
            gy0 = gy0.min(p.y * dh);
            gy1 = gy1.max(p.y * dh);
        }
        if gx1 < 0.0 || gy1 < 0.0 || gx0 >= dw || gy0 >= dh {
            continue;
        }
        let min_x = gx0.floor().max(0.0) as u32;
        let min_y = gy0.floor().max(0.0) as u32;
        let max_x = (gx1.ceil().max(0.0) as u32).min(mask_w - 1);
        let max_y = (gy1.ceil().max(0.0) as u32).min(mask_h - 1);

        for my in min_y..=max_y {
            let ny = (my as f32 + 0.5) * inv_h;
            let row = (my * mask_w) as usize;
            for mx in min_x..=max_x {
                let nx = (mx as f32 + 0.5) * inv_w;
                let uv = analysis_to_local.apply(PointN { x: nx, y: ny });
                if uv.x < 0.0 || uv.x > lw || uv.y < 0.0 || uv.y > lh {
                    continue;
                }
                let val = sample_plane_u8_bilinear(plane, uv.x - 0.5, uv.y - 0.5);
                let slot = &mut protect_f[row + mx as usize];
                if val > *slot {
                    *slot = val;
                }
            }
        }
    }

    let protect_u8 = protect_f.iter().map(|&v| alpha_to_u8(v)).collect();
    (protect_f, protect_u8)
}

struct OwnerCandidate {
    idx: u8,
    poly: Vec<[f32; 2]>,
    face_w: f32,
    dilate: f32,
    min_x: u32,
    max_x: u32,
    min_y: u32,
    max_y: u32,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // kích thước lưới mask ≤ 4096
fn build_owner_candidate(
    idx: u8,
    face: &Face,
    space: &AnalysisSpace,
    mask_w: u32,
    mask_h: u32,
) -> Option<OwnerCandidate> {
    let wf = mask_w as f32;
    let hf = mask_h as f32;

    let poly: Vec<[f32; 2]> = if let Some(lm) = face.landmarks.as_deref() {
        FACE_OVAL
            .iter()
            .map(|&i| {
                let p = lm[usize::from(i)];
                [p.x * wf, p.y * hf]
            })
            .collect()
    } else {
        let x0 = face.bbox.x * wf;
        let y0 = face.bbox.y * hf;
        let x1 = (face.bbox.x + face.bbox.w) * wf;
        let y1 = (face.bbox.y + face.bbox.h) * hf;
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    };

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &[x, y] in &poly {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let scale_x = if space.width_px_full > 0 {
        wf / space.width_px_full as f32
    } else {
        1.0
    };
    let face_w = if face.face_w_px.is_finite() && face.face_w_px > 1.0 {
        (face.face_w_px * scale_x).max(1.0)
    } else {
        (max_x - min_x).max(1.0)
    };
    let dilate = FACE_OWNER_DILATE_RATIO * face_w;
    let pad = dilate + 1.0;

    let bx0 = min_x - pad;
    let bx1 = max_x + pad;
    let by0 = min_y - pad;
    let by1 = max_y + pad;
    if bx1 < 0.0 || by1 < 0.0 || bx0 >= wf || by0 >= hf {
        return None;
    }

    Some(OwnerCandidate {
        idx,
        poly,
        face_w,
        dilate,
        min_x: bx0.floor().max(0.0) as u32,
        max_x: (bx1.ceil().max(0.0) as u32).min(mask_w - 1),
        min_y: by0.floor().max(0.0) as u32,
        max_y: (by1.ceil().max(0.0) as u32).min(mask_h - 1),
    })
}

/// Gán chỉ số mặt sở hữu `face_skin` theo Voronoi có trọng số trong vùng `face_oval_i ⊕ 0,15·face_w`
/// (plan §2.5). Giá trị `255` ([`FACE_OWNER_NONE`]) = không thuộc mặt nào.
///
/// Khi có `face_skin_mask`, pixel có `face_skin == 0` nhận ngay `255`.
/// Thuật toán độc lập từng pixel nên kết quả bit-identical giữa các lần chạy CPU.
#[must_use]
#[allow(clippy::cast_precision_loss)] // tọa độ lưới mask ≤ 4096
pub fn assign_face_owners(
    faces: &[Face],
    space: &AnalysisSpace,
    mask_w: u32,
    mask_h: u32,
    face_skin_mask: Option<&[u8]>,
) -> Vec<u8> {
    let len = (mask_w as usize).saturating_mul(mask_h as usize);
    let mut owners = vec![FACE_OWNER_NONE; len];
    if len == 0 || faces.is_empty() {
        return owners;
    }

    let valid_mask = face_skin_mask.filter(|m| m.len() == len);
    let candidates: Vec<OwnerCandidate> = faces
        .iter()
        .enumerate()
        .take(usize::from(FACE_OWNER_NONE))
        .filter_map(|(i, face)| {
            let idx = u8::try_from(i).ok()?;
            build_owner_candidate(idx, face, space, mask_w, mask_h)
        })
        .collect();
    if candidates.is_empty() {
        return owners;
    }

    let w_usize = mask_w as usize;
    owners
        .par_chunks_mut(w_usize)
        .enumerate()
        .for_each(|(y_idx, row)| {
            let Ok(y) = u32::try_from(y_idx) else {
                return;
            };
            let py = y as f32 + 0.5;
            let row_offset = y_idx * w_usize;
            for (x_idx, slot) in row.iter_mut().enumerate() {
                if valid_mask.is_some_and(|m| m[row_offset + x_idx] == 0) {
                    continue;
                }
                let Ok(x) = u32::try_from(x_idx) else {
                    continue;
                };
                let px = x as f32 + 0.5;
                let mut best_score = f32::INFINITY;
                let mut best_owner = FACE_OWNER_NONE;
                for cand in &candidates {
                    if x < cand.min_x || x > cand.max_x || y < cand.min_y || y > cand.max_y {
                        continue;
                    }
                    let sd = signed_distance_polygon(&cand.poly, [px, py]);
                    if sd <= cand.dilate {
                        let score = sd / cand.face_w;
                        if score < best_score {
                            best_score = score;
                            best_owner = cand.idx;
                        }
                    }
                }
                *slot = best_owner;
            }
        });
    owners
}

struct NeckBandGeometry {
    chin_x: f32,
    chin_y: f32,
    half_w: f32,
    band_h: f32,
    feather: f32,
    sin: f32,
    cos: f32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl NeckBandGeometry {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // tọa độ lưới mask ≤ 4096
    fn from_face(face: &Face, space: &AnalysisSpace, mask_w: u32, mask_h: u32) -> Option<Self> {
        if mask_w == 0 || mask_h == 0 || space.width_px_full == 0 || space.height_px_full == 0 {
            return None;
        }
        let wf = mask_w as f32;
        let hf = mask_h as f32;
        let scale_x = wf / space.width_px_full as f32;
        let scale_y = hf / space.height_px_full as f32;

        let (chin_x, chin_y) = if let Some(lm) = face.landmarks.as_deref() {
            let chin = lm[CHIN_IDX];
            (chin.x * wf, chin.y * hf)
        } else {
            (
                (face.bbox.x + 0.5 * face.bbox.w) * wf,
                (face.bbox.y + face.bbox.h) * hf,
            )
        };
        if !chin_x.is_finite() || !chin_y.is_finite() {
            return None;
        }

        let face_w = if face.face_w_px.is_finite() && face.face_w_px > 1.0 {
            face.face_w_px * scale_x
        } else {
            face.bbox.w * wf
        };
        let face_h = if face.face_h_px.is_finite() && face.face_h_px > 1.0 {
            face.face_h_px * scale_y
        } else {
            face.bbox.h * hf
        };
        if face_w <= 1.0 || face_h <= 1.0 {
            return None;
        }

        let half_w = 0.5 * NECK_WIDTH_RATIO * face_w;
        let band_h = NECK_HEIGHT_RATIO * face_h;
        let feather = (0.02 * face_w).max(1.0);
        // Trục mặt xoay: +u = [cos, sin], +v (xuống cổ) = [-sin, cos].
        let (sin, cos) = (-face.pose.roll_deg.to_radians()).sin_cos();

        let corners_uv = [
            (-half_w - feather, -feather),
            (half_w + feather, -feather),
            (-half_w - feather, band_h + feather),
            (half_w + feather, band_h + feather),
        ];
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for (u, v) in corners_uv {
            let px = chin_x + u * cos - v * sin;
            let py = chin_y + u * sin + v * cos;
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
        if max_x < 0.0 || max_y < 0.0 || min_x >= wf || min_y >= hf {
            return None;
        }

        let x0 = (min_x.floor().max(0.0) as u32).min(mask_w);
        let y0 = (min_y.floor().max(0.0) as u32).min(mask_h);
        let x1 = (max_x.ceil().max(0.0) as u32).min(mask_w);
        let y1 = (max_y.ceil().max(0.0) as u32).min(mask_h);
        (x1 > x0 && y1 > y0).then_some(Self {
            chin_x,
            chin_y,
            half_w,
            band_h,
            feather,
            sin,
            cos,
            x0,
            y0,
            x1,
            y1,
        })
    }

    fn band_alpha(&self, px: f32, py: f32) -> f32 {
        let dx = px - self.chin_x;
        let dy = py - self.chin_y;
        let u = dx * self.cos + dy * self.sin;
        let v = -dx * self.sin + dy * self.cos;
        let du = u.abs() - self.half_w;
        let dv = (v - self.band_h).max(-v);
        let sd = if du > 0.0 && dv > 0.0 {
            du.hypot(dv)
        } else {
            du.max(dv)
        };
        smoothstep(self.feather, -self.feather, sd)
    }
}

/// Dựng plane cục bộ lớp `neck` theo mặt (Q10, plan §2.5):
/// `neck = body_skin ∩ band(cằm → cằm + 0,6·face_h, rộng = 1,1·face_w)`, xoay theo `−roll` của mặt.
/// Trả `None` nếu kích thước không hợp lệ hoặc dải cổ nằm hoàn toàn ngoài khung ảnh.
#[must_use]
#[allow(clippy::cast_precision_loss)] // tọa độ lưới mask ≤ 4096
pub fn neck_mask_for_face(
    face: &Face,
    space: &AnalysisSpace,
    body_skin: &[f32],
    maxprob: Option<&[f32]>,
    mask_w: u32,
    mask_h: u32,
    source: MaskSource,
) -> Option<MaskPlane> {
    let len = (mask_w as usize).checked_mul(mask_h as usize)?;
    if body_skin.len() != len {
        return None;
    }
    let geom = NeckBandGeometry::from_face(face, space, mask_w, mask_h)?;

    let nw = geom.x1 - geom.x0;
    let nh = geom.y1 - geom.y0;
    let sub_len = (nw as usize) * (nh as usize);
    let mut data = vec![0u8; sub_len];
    let valid_mp = maxprob.filter(|mp| mp.len() == len);
    let mut sub_mp = valid_mp.map(|_| vec![0.0f32; sub_len]);

    for ly in 0..nh {
        let gy = geom.y0 + ly;
        let py = gy as f32 + 0.5;
        let global_row = (gy * mask_w) as usize;
        let local_row = (ly * nw) as usize;
        for lx in 0..nw {
            let gx = geom.x0 + lx;
            let g_idx = global_row + gx as usize;
            let alpha = clamp01(body_skin[g_idx]) * geom.band_alpha(gx as f32 + 0.5, py);
            data[local_row + lx as usize] = alpha_to_u8(alpha);
            if let (Some(mp_in), Some(mp_out)) = (valid_mp, sub_mp.as_mut()) {
                mp_out[local_row + lx as usize] = mp_in[g_idx];
            }
        }
    }

    let wf = mask_w as f32;
    let hf = mask_h as f32;
    let conf = plane_confidence(&data, sub_mp.as_deref(), face_quality_factor(&face.quality));
    let to_analysis = Affine2 {
        m: [
            [1.0 / wf, 0.0, geom.x0 as f32 / wf],
            [0.0, 1.0 / hf, geom.y0 as f32 / hf],
        ],
    };
    Some(MaskPlane::new(
        nw,
        nh,
        to_analysis,
        Arc::from(data),
        conf,
        source,
    ))
}
