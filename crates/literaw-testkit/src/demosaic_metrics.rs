//! Demosaic quality metrics (SPEC-P03 plan §7). Images are row-major.

/// CPSNR in dB over RGB in [0,1], ignoring `border` pixels on every side.
#[must_use]
pub fn cpsnr(_gt: &[[f32; 3]], _out: &[[f32; 3]], _w: usize, _h: usize, _border: usize) -> f64 {
    unimplemented!()
}

/// Mean |a*| + |b*| over the masked pixels of a CIELAB image.
#[must_use]
pub fn false_color(_lab: &[[f32; 3]], _mask: &[bool]) -> f64 {
    unimplemented!()
}

/// Share of edge pixels whose R−G alternates with a 2 px period.
#[must_use]
pub fn zipper(_rgb: &[[f32; 3]], _w: usize, _h: usize, _edge_mask: &[bool]) -> f64 {
    unimplemented!()
}

/// Spectral energy at 1/6 and 1/3 cyc/px relative to the neighbouring rings.
#[must_use]
pub fn maze_ratio(_g: &[f32], _w: usize, _h: usize) -> f64 {
    unimplemented!()
}
