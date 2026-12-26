//! SYN-EDGE: a −4 EV / +2 EV step around 18 % grey with a noise texture on each side
//! (golden-manifest; input of the halo gate, plan §4.4).

// Image sizes are tiny compared with f64/f32 precision.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Vertical,
    /// Bright disc of radius `0.1·LE` in the centre.
    Circle,
    /// Edge tilted 30° from vertical.
    Diagonal30,
}

#[derive(Debug, Clone)]
pub struct EdgeImage {
    pub kind: EdgeKind,
    pub width: usize,
    pub height: usize,
    /// Linear neutral RGB, row-major.
    pub rgb: Vec<[f32; 3]>,
}

impl EdgeImage {
    /// Signed distance in px from the centre of pixel `(x, y)` to the edge; positive = bright.
    #[must_use]
    pub fn distance(&self, x: usize, y: usize) -> f64 {
        let dx = x as f64 + 0.5 - self.width as f64 / 2.0;
        let dy = y as f64 + 0.5 - self.height as f64 / 2.0;
        match self.kind {
            EdgeKind::Vertical => dx,
            EdgeKind::Circle => 0.1 * self.width.max(self.height) as f64 - dx.hypot(dy),
            EdgeKind::Diagonal30 => {
                let (sin, cos) = 30_f64.to_radians().sin_cos();
                dx * cos - dy * sin
            }
        }
    }
}

/// `noise_ev` is the standard deviation of the per-pixel texture (manifest: 0.1 EV).
/// The edge is hard (no anti-aliasing): a pixel takes the side its centre lies on.
#[must_use]
pub fn syn_edge(
    kind: EdgeKind,
    width: usize,
    height: usize,
    noise_ev: f64,
    seed: u64,
) -> EdgeImage {
    let mut img = EdgeImage {
        kind,
        width,
        height,
        rgb: Vec::new(),
    };
    let mut u = crate::uniform(seed);
    img.rgb = (0..width * height)
        .map(|i| {
            let side = if img.distance(i % width, i / width) > 0.0 {
                2.0
            } else {
                -4.0
            };
            let ev = side + noise_ev * crate::normal(&mut u);
            [(0.18 * ev.exp2()) as f32; 3]
        })
        .collect();
    img
}
