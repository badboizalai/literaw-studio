//! `GeomMap` S ↔ C ↔ O ↔ P ↔ V (REQ-P10-15/16, plan §2.2/§2.10, T-P10-08).
//! Tọa độ liên tục ở mọi khung: tâm pixel i nằm ở i + ½; mọi khung lấy tâm ảnh làm gốc xoay.
#![allow(clippy::many_single_char_names)] // ký hiệu tọa độ/ma trận theo spec

use super::crop::output_size;
use super::frames::{Homography, map_point, perspective_homography};
use super::{CropRect, GeomConsts, GeomMap, Orientation};
use crate::compare::SourceFrame;
use crate::optics::LensResolved;
use crate::params::Geometry;

type Pt = [f64; 2];

impl GeomMap {
    /// Bản đồ của một khung: `source.size` là cỡ ảnh nguồn đang lấy mẫu (một mức pyramid cũng được),
    /// `lens` phải tính cho đúng cỡ đó. Chưa resize đầu ra P12 (`out_scale = 1`).
    #[must_use]
    pub fn of_image(geometry: &Geometry, source: &SourceFrame, lens: Option<LensResolved>) -> Self {
        let orient = Orientation::of_image(geometry, source.exif);
        let (w, h) = source.size;
        let o_size = if orient.swaps_axes() { (h, w) } else { (w, h) };
        let c = &geometry.crop;
        let crop = CropRect {
            x: c.x.into(),
            y: c.y.into(),
            w: c.w.into(),
            h: c.h.into(),
            angle_deg: c.angle.into(),
        };
        // tên serde của enum là chuỗi `output_size` đọc ("3:2", "original", …)
        let aspect = serde_json::to_value(c.aspect).unwrap_or_default();
        let Homography { h, h_inv } =
            perspective_homography(&geometry.perspective, o_size, source.focal_35mm, true);
        Self {
            src_size: source.size,
            out_size: output_size(&crop, aspect.as_str().unwrap_or("free"), o_size),
            out_scale: 1.0,
            lens,
            orient,
            h,
            h_inv,
            crop,
        }
    }

    /// V → S kênh G; `None` nếu vượt chân trời hoặc ngoài [0, W_S] × [0, H_S].
    #[must_use]
    pub fn view_to_source(&self, v: Pt) -> Option<Pt> {
        self.view_to_source_rgb(v).map(|[_, g, _]| g)
    }

    /// V → S cho [R, G, B] (TCA); hợp lệ theo điểm kênh G (plan §2.9).
    #[must_use]
    pub fn view_to_source_rgb(&self, v: Pt) -> Option<[Pt; 3]> {
        let rgb = self.view_to_source_raw(v)?;
        self.in_source(rgb[1]).then_some(rgb)
    }

    /// S → V: nghịch Newton cho distortion (G tham chiếu), `H`, Ω⁻¹, crop/θ.
    #[must_use]
    pub fn source_to_view(&self, s: Pt) -> Option<Pt> {
        let o = self.c_to_o(self.s_to_c(s)?);
        Some(self.p_to_view(map_point(&self.h, o)?))
    }

    /// O chuẩn hóa 0..1 ("sau lens, trước phối cảnh/crop") → S kênh G — cho mask/AI (M01/M03).
    #[must_use]
    pub fn oriented_to_source(&self, o: Pt) -> Option<Pt> {
        let [w, h] = self.o_size();
        let [_, g, _] = self.c_to_s(self.o_to_c([o[0] * w, o[1] * h]));
        self.in_source(g).then_some(g)
    }

    /// S → O chuẩn hóa 0..1.
    #[must_use]
    pub fn source_to_oriented(&self, s: Pt) -> Option<Pt> {
        let [w, h] = self.o_size();
        let o = self.c_to_o(self.s_to_c(s)?);
        Some([o[0] / w, o[1] / h])
    }

    /// REQ-P10-16: `out_rect = [x, y, w, h]` (px V) nới `halo_out` → `[x, y, w, h]` px S, kẹp trong
    /// ảnh nguồn. Biên lấy mẫu dày 1 px (ánh xạ liên tục, đơn ánh ⇒ cực trị nằm trên biên) cả 3
    /// kênh, nới thêm hỗ trợ Lanczos `a·max(1, σ_max)` (≤ 12 px). Có điểm vượt chân trời ⇒ cả ảnh.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // đã kẹp trong kích thước ảnh nguồn (u32)
    pub fn source_bbox(&self, out_rect: [u32; 4], halo_out: u32) -> [i64; 4] {
        let (sw, sh) = (i64::from(self.src_size.0), i64::from(self.src_size.1));
        let full = [0, 0, sw, sh];
        let [x, y, w, h] = out_rect.map(i64::from);
        let halo = i64::from(halo_out);
        let (x0, y0, x1, y1) = (x - halo, y - halo, x + w + halo, y + h + halo);
        let edge = (x0..=x1)
            .flat_map(|i| [(i, y0), (i, y1)])
            .chain((y0..=y1).flat_map(|j| [(x0, j), (x1, j)]));
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let mut pad: f64 = 0.0;
        #[allow(clippy::cast_precision_loss)] // tọa độ pixel ≪ 2^52
        for (i, j) in edge {
            let v = [i as f64, j as f64];
            let (Some(rgb), Some((_, s_max))) = (self.view_to_source_raw(v), self.singular(v))
            else {
                return full;
            };
            pad = pad.max(
                (f64::from(GeomConsts::LANCZOS_A) * s_max.max(1.0))
                    .min(f64::from(GeomConsts::LANCZOS_MAX_RADIUS_PX)),
            );
            for p in rgb {
                b = [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ];
            }
        }
        // `as i64` bão hòa nên kẹp sau là đủ; luôn ≥ 1 px vì N17 kẹp biên vẫn đọc pixel rìa.
        let lo = |q: f64, n: i64| ((q - pad).floor() as i64).clamp(0, n - 1);
        let (bx, by) = (lo(b[0], sw), lo(b[1], sh));
        let hi = |q: f64, n: i64, l: i64| ((q + pad).ceil() as i64).clamp(l + 1, n);
        let (ex, ey) = (hi(b[2], sw, bx), hi(b[3], sh, by));
        [bx, by, ex - bx, ey - by]
    }

    /// σ_min của Jacobian V → S (kênh G, sai phân trung tâm ½ px).
    // shortcut: điểm không hợp lệ trả 1 (trung tính cho bán kính Lanczos); đổi sang Option nếu N17 cần phân biệt.
    #[must_use]
    pub fn local_scale(&self, v: Pt) -> f64 {
        self.singular(v).map_or(1.0, |(s_min, _)| s_min)
    }

    /// (σ_min, σ_max) của Jacobian V → S; `None` nếu một điểm sai phân vượt chân trời.
    pub(crate) fn singular(&self, v: Pt) -> Option<(f64, f64)> {
        let e = 0.5;
        let g = |dx: f64, dy: f64| {
            self.view_to_source_raw([v[0] + dx, v[1] + dy])
                .map(|p| p[1])
        };
        let (xp, xm, yp, ym) = (g(e, 0.0)?, g(-e, 0.0)?, g(0.0, e)?, g(0.0, -e)?);
        let a = [(xp[0] - xm[0]) / (2.0 * e), (xp[1] - xm[1]) / (2.0 * e)];
        let b = [(yp[0] - ym[0]) / (2.0 * e), (yp[1] - ym[1]) / (2.0 * e)];
        let t = a[0] * a[0] + a[1] * a[1] + b[0] * b[0] + b[1] * b[1];
        let d = a[0] * b[1] - a[1] * b[0];
        let q = (t * t - 4.0 * d * d).max(0.0).sqrt();
        Some((((t - q) / 2.0).max(0.0).sqrt(), f64::midpoint(t, q).sqrt()))
    }

    /// V → P → O → C → S [R, G, B], chỉ lỗi khi vượt chân trời (`w ≤ 1e-3`).
    pub(crate) fn view_to_source_raw(&self, v: Pt) -> Option<[Pt; 3]> {
        let o = map_point(&self.h_inv, self.view_to_p(v))?;
        Some(self.c_to_s(self.o_to_c(o)))
    }

    fn in_source(&self, s: Pt) -> bool {
        (0.0..=f64::from(self.src_size.0)).contains(&s[0])
            && (0.0..=f64::from(self.src_size.1)).contains(&s[1])
    }

    /// Kích thước khung O = P (đổi chỗ khi Ω hoán trục).
    fn o_size(&self) -> Pt {
        let (w, h) = (f64::from(self.src_size.0), f64::from(self.src_size.1));
        if self.orient.swaps_axes() {
            [h, w]
        } else {
            [w, h]
        }
    }

    /// REQ-P10-11: `q = c + R(θ)·((x/W_out − ½)·w·W_O, (y/H_out − ½)·h·H_O)` (x = u + ½).
    fn view_to_p(&self, v: Pt) -> Pt {
        let ([wo, ho], c) = (self.o_size(), &self.crop);
        let (sin, cos) = c.angle_deg.to_radians().sin_cos();
        let dx = (v[0] / f64::from(self.out_size.0) - 0.5) * c.w * wo;
        let dy = (v[1] / f64::from(self.out_size.1) - 0.5) * c.h * ho;
        [
            (c.x + c.w / 2.0) * wo + cos * dx - sin * dy,
            (c.y + c.h / 2.0) * ho + sin * dx + cos * dy,
        ]
    }

    fn p_to_view(&self, p: Pt) -> Pt {
        let ([wo, ho], c) = (self.o_size(), &self.crop);
        let (sin, cos) = c.angle_deg.to_radians().sin_cos();
        let (px, py) = (p[0] - (c.x + c.w / 2.0) * wo, p[1] - (c.y + c.h / 2.0) * ho);
        let (dx, dy) = (cos * px + sin * py, -sin * px + cos * py);
        [
            (dx / (c.w * wo) + 0.5) * f64::from(self.out_size.0),
            (dy / (c.h * ho) + 0.5) * f64::from(self.out_size.1),
        ]
    }

    /// `o − c_O = Ω·(c − c_C)`.
    fn c_to_o(&self, c: Pt) -> Pt {
        let ([wo, ho], [cx, cy]) = (self.o_size(), self.s_center());
        let m = self.orient.m.map(|r| r.map(f64::from));
        let (dx, dy) = (c[0] - cx, c[1] - cy);
        [
            wo / 2.0 + m[0][0] * dx + m[0][1] * dy,
            ho / 2.0 + m[1][0] * dx + m[1][1] * dy,
        ]
    }

    /// Ω⁻¹ = Ωᵀ (D4 trực giao).
    fn o_to_c(&self, o: Pt) -> Pt {
        let ([wo, ho], [cx, cy]) = (self.o_size(), self.s_center());
        let m = self.orient.m.map(|r| r.map(f64::from));
        let (dx, dy) = (o[0] - wo / 2.0, o[1] - ho / 2.0);
        [
            cx + m[0][0] * dx + m[1][0] * dy,
            cy + m[0][1] * dx + m[1][1] * dy,
        ]
    }

    /// Tâm khung S (= tâm C, cùng kích thước).
    fn s_center(&self) -> Pt {
        [
            f64::from(self.src_size.0) / 2.0,
            f64::from(self.src_size.1) / 2.0,
        ]
    }

    /// C → S [R, G, B]: bán kính `r_d^s(r_u·s_auto)` cho G, TCA trên bán kính G cho R/B.
    fn c_to_s(&self, c: Pt) -> [Pt; 3] {
        let Some(l) = &self.lens else { return [c; 3] };
        let [cx, cy] = self.s_center();
        let (dx, dy) = (c[0] - cx, c[1] - cy);
        let r_u = dx.hypot(dy) / l.r_norm_px;
        if r_u == 0.0 {
            return [c; 3];
        }
        let r_g = l.distortion.eval(r_u * l.s_auto, l.s_dist);
        let [r_r, r_b] = l.tca.eval(r_g);
        [r_r, r_g, r_b].map(|r| [cx + dx * r / r_u, cy + dy * r / r_u])
    }

    /// S → C (plan §2.10): Newton trên `g(r_u) = r_d^s(r_u·s_auto) − r_d*`, khởi tạo `r_u = r_d*`,
    /// ≤ 8 vòng, dừng khi bước < 1e-4 px; đạo hàm ≤ 0 (vùng gập) hoặc không hội tụ ⇒ `None`.
    fn s_to_c(&self, s: Pt) -> Option<Pt> {
        if !self.in_source(s) {
            return None;
        }
        let Some(l) = &self.lens else { return Some(s) };
        let [cx, cy] = self.s_center();
        let (dx, dy) = (s[0] - cx, s[1] - cy);
        let r_d = dx.hypot(dy) / l.r_norm_px;
        if r_d == 0.0 {
            return Some(s);
        }
        let mut r = r_d;
        for _ in 0..GeomConsts::NEWTON_MAX_ITERS {
            let d = l.s_auto * l.distortion.deriv(r * l.s_auto, l.s_dist);
            if d.is_nan() || d <= 0.0 {
                return None;
            }
            let step = (l.distortion.eval(r * l.s_auto, l.s_dist) - r_d) / d;
            r -= step;
            if r <= 0.0 {
                return None;
            }
            if (step * l.r_norm_px).abs() < GeomConsts::NEWTON_TOL_PX {
                return Some([cx + dx * r / r_d, cy + dy * r / r_d]);
            }
        }
        None
    }
}
