//! SPEC-P05 T-P05-13 — Kim tự tháp Gaussian/Laplacian (Burt–Adelson 1983) cho LLF (plan §4.5).
//!
//! Kernel 5-tap `[1 4 6 4 1]/16`, tách được, biên kẹp (clamp-to-edge). Mức `j+1` lấy mẫu
//! pixel chẵn của mức `j` ⇒ kích thước `⌈n/2⌉`; pixel `i` ở mức `j` ứng với pixel `i·2^j` ở L0.

const K5: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

/// Ảnh một kênh f32, hàng nối tiếp (`data[y·w + x]`).
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

impl Plane {
    #[must_use]
    pub fn new(w: usize, h: usize, v: f32) -> Self {
        Self {
            w,
            h,
            data: vec![v; w * h],
        }
    }

    #[must_use]
    pub fn from_fn(w: usize, h: usize, f: impl Fn(usize, usize) -> f32) -> Self {
        let data = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y));
        Self {
            w,
            h,
            data: data.collect(),
        }
    }

    #[must_use]
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.w + x]
    }

    #[must_use]
    pub fn map(&self, f: impl Fn(f32) -> f32) -> Self {
        Self {
            w: self.w,
            h: self.h,
            data: self.data.iter().map(|&v| f(v)).collect(),
        }
    }

    /// Cắt vùng `[x0, x0+w) × [y0, y0+h)` (phải nằm trong ảnh).
    #[must_use]
    pub fn crop(&self, x0: usize, y0: usize, w: usize, h: usize) -> Self {
        Self::from_fn(w, h, |x, y| self.at(x0 + x, y0 + y))
    }
}

/// Chỉ số `i + off` kẹp vào `[0, n)`.
fn clamp_idx(i: usize, off: isize, n: usize) -> usize {
    i.saturating_add_signed(off).min(n - 1)
}

/// Làm mờ 5-tap rồi lấy mẫu pixel chẵn: `w × h → ⌈w/2⌉ × ⌈h/2⌉`.
#[must_use]
pub fn downsample(p: &Plane) -> Plane {
    let (w2, h2) = (p.w.div_ceil(2), p.h.div_ceil(2));
    let tap = |n: usize, i: usize, f: &dyn Fn(usize) -> f32| -> f32 {
        (-2..=2_isize)
            .zip(K5)
            .map(|(o, k)| k * f(clamp_idx(2 * i, o, n)))
            .sum()
    };
    let tmp = Plane::from_fn(w2, p.h, |x, y| tap(p.w, x, &|i| p.at(i, y)));
    Plane::from_fn(w2, h2, |x, y| tap(p.h, y, &|i| tmp.at(x, i)))
}

/// Chèn 0 + lọc `2·[1 4 6 4 1]/16` mỗi chiều về kích thước `w × h` (giữ hằng số).
#[must_use]
pub fn expand(p: &Plane, w: usize, h: usize) -> Plane {
    // Pixel mịn `x` lấy các mẫu thô `(x + o)/2` với `x + o` chẵn: x chẵn ⇒ [1 6 1]/8, lẻ ⇒ [1 1]/2.
    let tap = |n: usize, x: usize, f: &dyn Fn(usize) -> f32| -> f32 {
        (-2..=2_isize)
            .zip(K5)
            .filter(|&(o, _)| (x.cast_signed() + o) % 2 == 0)
            .map(|(o, k)| {
                let i = ((x.cast_signed() + o).max(0) / 2).cast_unsigned();
                2.0 * k * f(i.min(n - 1))
            })
            .sum()
    };
    let tmp = Plane::from_fn(w, p.h, |x, y| tap(p.w, x, &|i| p.at(i, y)));
    Plane::from_fn(w, h, |x, y| tap(p.h, y, &|i| tmp.at(x, i)))
}

/// `G_0 = p`, `G_{j+1} = downsample(G_j)`; trả `levels + 1` mức.
#[must_use]
pub fn gaussian_pyramid(p: &Plane, levels: usize) -> Vec<Plane> {
    let mut g = vec![p.clone()];
    for j in 0..levels {
        g.push(downsample(&g[j]));
    }
    g
}

/// `Lap_j = G_j − expand(G_{j+1})` (cần `j + 1 < g.len()`).
#[must_use]
pub fn laplacian(g: &[Plane], j: usize) -> Plane {
    let up = expand(&g[j + 1], g[j].w, g[j].h);
    Plane {
        w: up.w,
        h: up.h,
        data: g[j].data.iter().zip(&up.data).map(|(a, b)| a - b).collect(),
    }
}

/// Ghép lại: `cur = top`; từ mức thô xuống mịn `cur = expand(cur) + laps[j]`.
#[must_use]
pub fn collapse(laps: &[Plane], top: Plane) -> Plane {
    laps.iter().rev().fold(top, |cur, lap| {
        let mut up = expand(&cur, lap.w, lap.h);
        up.data.iter_mut().zip(&lap.data).for_each(|(u, d)| *u += d);
        up
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured(w: usize, h: usize) -> Plane {
        #[allow(clippy::cast_precision_loss)]
        Plane::from_fn(w, h, |x, y| {
            let (xf, yf) = (x as f32, y as f32);
            (xf * 0.37).sin() * 2.0 + (yf * 0.21).cos() + if x > w / 2 { 3.0 } else { -2.0 }
        })
    }

    // T-P05-13: kích thước mức = ⌈n/2⌉, ảnh hằng ⇒ mọi mức hằng, Laplacian = 0
    #[test]
    fn constant_plane_pyramid() {
        let p = Plane::new(37, 20, 1.25);
        let g = gaussian_pyramid(&p, 3);
        let dims: Vec<_> = g.iter().map(|q| (q.w, q.h)).collect();
        assert_eq!(dims, vec![(37, 20), (19, 10), (10, 5), (5, 3)]);
        for q in &g {
            assert!(q.data.iter().all(|v| (v - 1.25).abs() < 1e-6));
        }
        for j in 0..3 {
            assert!(laplacian(&g, j).data.iter().all(|v| v.abs() < 1e-6));
        }
    }

    // T-P05-13: collapse(Laplacian(p), G_J) = p (tái tạo hoàn hảo, sai số làm tròn)
    #[test]
    fn collapse_reconstructs() {
        let p = textured(53, 41);
        let g = gaussian_pyramid(&p, 4);
        let laps: Vec<_> = (0..4).map(|j| laplacian(&g, j)).collect();
        let r = collapse(&laps, g[4].clone());
        assert_eq!((r.w, r.h), (p.w, p.h));
        let max = r
            .data
            .iter()
            .zip(&p.data)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max < 1e-5, "max {max}");
    }

    // T-P05-13: downsample đúng trọng số 5-tap ở tâm; crop đúng vị trí
    #[test]
    fn downsample_weights_and_crop() {
        let mut p = Plane::new(9, 9, 0.0);
        p.data[4 * 9 + 4] = 256.0;
        let d = downsample(&p);
        assert!((d.at(2, 2) - 36.0).abs() < 1e-6);
        assert!((d.at(1, 2) - 6.0).abs() < 1e-6);
        assert!((d.at(1, 1) - 1.0).abs() < 1e-6);
        let c = textured(20, 10).crop(3, 2, 5, 4);
        assert_eq!((c.w, c.h), (5, 4));
        assert_eq!(c.at(1, 1).to_bits(), textured(20, 10).at(4, 3).to_bits());
    }
}
