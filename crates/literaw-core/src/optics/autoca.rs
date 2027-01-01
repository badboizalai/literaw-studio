//! TCA tự động (REQ-P10-06, plan §2.5): k_R, k_B tối đa NCC giữa gradient R/B (tại `k·r`) và G.
#![allow(clippy::many_single_char_names)] // w, h, x, y, i theo ký hiệu ảnh

use std::collections::HashMap;

use rayon::prelude::*;

use super::{OPTICS_IMPL, TcaModel};
use crate::pyramid::{LinearImage, PreviewPyramid};

/// Bước tìm kiếm của k; chỉ số nguyên `i` ⇒ `k = 1 + i·STEP`.
const STEP: f64 = 1e-5;
const MAX_I: i32 = 200; // k ∈ [0,998; 1,002]
const COARSE: i32 = 10; // 1e-4
const EDGE_FRACTION: f64 = 0.02;

type Grad = [f32; 2];

fn gradient(img: &LinearImage, c: usize, x: usize, y: usize) -> Grad {
    let w = img.w as usize;
    let i = y * w + x;
    [
        0.5 * (img.data[i + 1][c] - img.data[i - 1][c]),
        0.5 * (img.data[i + w][c] - img.data[i - w][c]),
    ]
}

fn catmull_rom(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// `field` (w cột) tại vị trí theo chỉ số pixel (x, y); chỉ gọi trong lề an toàn.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // toạ độ trong ảnh, đã trừ lề
fn sample(field: &[Grad], w: usize, x: f64, y: f64) -> Grad {
    let (x0, y0) = (x.floor(), y.floor());
    let (wx, wy) = (catmull_rom((x - x0) as f32), catmull_rom((y - y0) as f32));
    let mut out = [0.0; 2];
    for (j, wj) in wy.iter().enumerate() {
        let row = (y0 as usize + j - 1) * w + x0 as usize - 1;
        for (i, wi) in wx.iter().enumerate() {
            let v = field[row + i];
            out[0] += wi * wj * v[0];
            out[1] += wi * wj * v[1];
        }
    }
    out
}

/// Tương quan chuẩn hóa (trừ trung bình); `None` khi một phía không biến thiên.
fn ncc(pairs: impl Iterator<Item = (f32, f32)>) -> Option<f64> {
    let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (a, b) in pairs {
        let (a, b) = (f64::from(a), f64::from(b));
        n += 1.0;
        sa += a;
        sb += b;
        saa += a * a;
        sbb += b * b;
        sab += a * b;
    }
    let var = (saa - sa * sa / n) * (sbb - sb * sb / n);
    (var > 0.0).then(|| (sab - sa * sb / n) / var.sqrt())
}

/// Ước lượng TCA tuyến tính trên L1 camera-RGB sau WB as-shot; `clip` là mức clip từng kênh
/// (cùng thang). Không đủ cạnh ⇒ k = 1.
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước ảnh ≪ 2^52
pub fn estimate_tca(img: &LinearImage, clip: [f32; 3]) -> TcaModel {
    let identity = TcaModel::Linear { k_r: 1.0, k_b: 1.0 };
    let (w, h) = (img.w as usize, img.h as usize);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    // Lề = độ dịch lớn nhất + tầm Catmull-Rom + sai phân.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let margin = (cx.hypot(cy) * f64::from(MAX_I) * STEP).ceil() as usize + 3;
    if w <= 2 * margin || h <= 2 * margin {
        return identity;
    }

    let unclipped = |i: usize| (0..3).all(|c| img.data[i][c] < clip[c]);
    let mut edges: Vec<(f32, usize, usize, Grad)> = (margin..h - margin)
        .into_par_iter()
        .flat_map_iter(|y| {
            (margin..w - margin).filter_map(move |x| {
                let i = y * w + x;
                if ![i, i - 1, i + 1, i - w, i + w].into_iter().all(unclipped) {
                    return None;
                }
                let g = gradient(img, 1, x, y);
                let m = g[0] * g[0] + g[1] * g[1];
                (m > 0.0).then_some((m, x, y, g))
            })
        })
        .collect();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let keep = (((w - 2 * margin) * (h - 2 * margin)) as f64 * EDGE_FRACTION) as usize;
    if keep < edges.len() {
        edges.select_nth_unstable_by(keep, |a, b| b.0.total_cmp(&a.0));
        edges.truncate(keep);
    }

    let solve = |c: usize| {
        let mut field = vec![[0.0; 2]; w * h];
        field
            .par_chunks_mut(w)
            .enumerate()
            .skip(1)
            .take(h - 2)
            .for_each(|(y, row)| {
                for (x, g) in row.iter_mut().enumerate().take(w - 1).skip(1) {
                    *g = gradient(img, c, x, y);
                }
            });
        let score = |i: i32| {
            let k = 1.0 + f64::from(i) * STEP;
            ncc(edges.iter().flat_map(|&(_, x, y, g)| {
                // Tâm pixel (x + 0,5) quanh tâm ảnh, rồi trở lại chỉ số pixel.
                let sx = cx + k * (x as f64 + 0.5 - cx) - 0.5;
                let sy = cy + k * (y as f64 + 0.5 - cy) - 0.5;
                let v = sample(&field, w, sx, sy);
                [(v[0], g[0]), (v[1], g[1])]
            }))
        };
        let best = |lo: i32, hi: i32, step: i32| {
            (0..=(hi - lo) / step)
                .into_par_iter()
                .map(|j| lo + j * step)
                .filter_map(|i| score(i).map(|s| (s, i)))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, i)| i)
        };
        let i = best(-MAX_I, MAX_I, COARSE)
            .and_then(|i| best((i - COARSE).max(-MAX_I), (i + COARSE).min(MAX_I), 1));
        1.0 + f64::from(i.unwrap_or(0)) * STEP
    };
    TcaModel::Linear {
        k_r: solve(0),
        k_b: solve(2),
    }
}

/// Ước lượng trên L1 của seed half-size chưa qua N02 (camera-native, 1,0 = clip cảm biến), nên
/// preview và export đo đúng cùng pixel.
#[must_use]
pub fn estimate_tca_seed(seed: &PreviewPyramid) -> TcaModel {
    let identity = TcaModel::Linear { k_r: 1.0, k_b: 1.0 };
    // 0,999: giá trị clip sau phép chia WB của seed có thể lệch một ulp dưới 1.
    seed.level(1)
        .map_or(identity, |l1| estimate_tca(l1, [0.999; 3]))
}

/// `lens.ca = false` ⇒ không sửa; profile có TCA ⇒ dùng profile; còn lại ước lượng.
pub fn resolve_tca(profile: &TcaModel, ca: bool, auto: impl FnOnce() -> TcaModel) -> TcaModel {
    match profile {
        _ if !ca => TcaModel::None,
        TcaModel::None => auto(),
        p => p.clone(),
    }
}

/// Cache TCA tự động theo `(source hash, impl)`.
#[derive(Debug, Default)]
pub struct AutoTcaCache(HashMap<([u8; 32], &'static str), TcaModel>);

impl AutoTcaCache {
    /// Trả mô hình đã cache cho `source`, hoặc gọi `estimate` một lần rồi lưu.
    pub fn get_or_estimate(
        &mut self,
        source: [u8; 32],
        estimate: impl FnOnce() -> TcaModel,
    ) -> &TcaModel {
        self.0.entry((source, OPTICS_IMPL)).or_insert_with(estimate)
    }
}
