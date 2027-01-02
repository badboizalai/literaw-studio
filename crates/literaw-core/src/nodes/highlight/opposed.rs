//! SPEC-P05 §3 — tái tạo highlight theo sắc độ lan từ các pixel lân cận chưa clip.

use rayon::prelude::*;

use super::super::demosaic::normalize::NormMosaic;
use super::super::demosaic::{CLIP_FRAC, clip_bits};
use super::super::exposure::{HL_CONSTS_V1, HlConsts};
use super::super::tone::smoothstep;

impl HlConsts {
    const FIELD_SCALE: usize = 4;
    const EPS: f32 = 1e-8;
}

struct Field {
    width: usize,
    height: usize,
    cells: Vec<[f32; 4]>,
}

/// Tọa độ theo tâm pixel, clamped tại biên lưới thô.
fn sample_axis(i: usize, scale: usize, len: usize) -> (usize, usize, f32) {
    let k = i / scale;
    // scale chỉ là 2 hoặc 4, nên phần dư biểu diễn chính xác bằng f32.
    #[allow(clippy::cast_precision_loss)]
    let offset = ((i % scale) as f32 + 0.5) / scale as f32 - 0.5;
    if offset < 0.0 {
        (k.saturating_sub(1), k, offset + 1.0)
    } else {
        (k, (k + 1).min(len - 1), offset)
    }
}

impl Field {
    fn zeroed(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![[0.0; 4]; width * height],
        }
    }

    fn sample(&self, x: usize, y: usize, scale: usize) -> [f32; 3] {
        let (x0, x1, tx) = sample_axis(x, scale, self.width);
        let (y0, y1, ty) = sample_axis(y, scale, self.height);
        let top_left = self.cells[y0 * self.width + x0];
        let top_right = self.cells[y0 * self.width + x1];
        let bottom_left = self.cells[y1 * self.width + x0];
        let bottom_right = self.cells[y1 * self.width + x1];
        let lerp = |a, b, t| a * (1.0 - t) + b * t;
        std::array::from_fn(|c| {
            let top = lerp(top_left[c], top_right[c], tx);
            let bottom = lerp(bottom_left[c], bottom_right[c], tx);
            lerp(top, bottom, ty)
        })
    }

    fn push_pull(mut self) -> Self {
        if self.cells.len() == 1 {
            let [r, g, b, w] = self.cells[0];
            self.cells[0] = if w > 0.0 {
                [r / w, g / w, b / w, w]
            } else {
                [1.0, 1.0, 1.0, 0.0]
            };
            return self;
        }

        let mut coarse = Self::zeroed(self.width.div_ceil(2), self.height.div_ceil(2));
        for (i, cell) in self.cells.iter().enumerate() {
            let (x, y) = (i % self.width, i / self.width);
            let dst = &mut coarse.cells[(y / 2) * coarse.width + x / 2];
            // Pull 2×2; pixel thiếu ở cạnh lẻ có trọng số 0.
            for (acc, v) in dst.iter_mut().zip(cell) {
                *acc += 0.25 * v;
            }
        }
        let coarse = coarse.push_pull();
        for (i, cell) in self.cells.iter_mut().enumerate() {
            let prior = coarse.sample(i % self.width, i / self.width, 2);
            let w = cell[3];
            let alpha = w.min(1.0);
            for (v, c) in cell[..3].iter_mut().zip(prior) {
                *v = (*v / w.max(HlConsts::EPS)) * alpha + c * (1.0 - alpha);
            }
        }
        self
    }
}

/// `rgb` miền `×wb_ref`, cùng kích thước toàn ảnh với `mosaic`.
pub(super) fn apply(mosaic: &NormMosaic<'_>, rgb: &mut [[f32; 3]]) {
    if rgb.is_empty() {
        return;
    }
    let cfg = HL_CONSTS_V1;
    let levels = mosaic.wb_ref.map(|wb| CLIP_FRAC * wb);
    let [red, green, blue] = levels;
    let l_min = red.min(green).min(blue);
    let (width, height) = (mosaic.width as usize, mosaic.height as usize);
    let scale = HlConsts::FIELD_SCALE;
    #[allow(clippy::cast_precision_loss)]
    let cell_area = (scale * scale) as f32;
    let mut field = Field::zeroed(width.div_ceil(scale), height.div_ceil(scale));
    let mask = |x: usize, y: usize| {
        // Kích thước ảnh dùng tọa độ i32 trong P03, cùng cửa sổ với finalize.
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        clip_bits(mosaic, x as i32 - 1, y as i32 - 1, 3)
    };

    field
        .cells
        .par_chunks_mut(field.width)
        .enumerate()
        .for_each(|(fy, field_row)| {
            let y0 = fy * scale;
            let y1 = (y0 + scale).min(height);
            for y in y0..y1 {
                let rgb_row = &rgb[y * width..][..width];
                for (x, px) in rgb_row.iter().enumerate() {
                    let mean = px.iter().sum::<f32>() / 3.0;
                    let rel = mean / l_min;
                    if (cfg.ring_lo..=1.0).contains(&rel) && mask(x, y) == 0 {
                        let weight = smoothstep(cfg.ring_lo, cfg.ring_hi, rel) / cell_area;
                        let dst = &mut field_row[x / scale];
                        for (acc, v) in dst[..3].iter_mut().zip(px) {
                            *acc += weight * (v / mean);
                        }
                        dst[3] += weight;
                    }
                }
            }
        });
    let field = field.push_pull();

    rgb.par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, rgb_row)| {
            for (x, px) in rgb_row.iter_mut().enumerate() {
                let bits = mask(x, y);
                if bits != 0 {
                    recover(px, field.sample(x, y, scale), levels, bits);
                }
            }
        });
}

fn recover(px: &mut [f32; 3], chroma: [f32; 3], levels: [f32; 3], bits: u8) {
    let mut unclipped = 0.0;
    let mut unclipped_chroma = 0.0;
    let mut peak = 0.0_f32;
    for c in 0..3 {
        if bits & (1 << c) == 0 {
            unclipped += px[c];
            unclipped_chroma += chroma[c];
        } else {
            peak = peak.max(px[c] / levels[c]);
        }
    }
    let scale = if bits == 0b111 {
        (0..3)
            .map(|c| px[c] / chroma[c].max(HlConsts::EPS))
            .fold(0.0_f32, f32::max)
    } else {
        unclipped / unclipped_chroma.max(HlConsts::EPS)
    };
    let cfg = HL_CONSTS_V1;
    let alpha = smoothstep(cfg.blend_lo, 1.0, peak);
    for c in 0..3 {
        if bits & (1 << c) != 0 {
            let target = (scale * chroma[c]).min(cfg.max_gain * levels[c]);
            if target > px[c] {
                px[c] = (px[c] + alpha * (target - px[c])).min(target);
            }
        }
    }
}
