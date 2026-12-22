//! SPEC-M01 T-M01-03 — kết hợp thành phần trong một mask (REQ-M01-10).

use crate::params::mask::Component;
pub use crate::params::mask::combine;

/// Áp tuần tự các thành phần lên `base` (α thành phần gốc): mỗi `b` được `invert`, nhân `opacity`,
/// rồi kết hợp theo `op`. Mọi plane cùng lưới với `base`.
///
/// # Panics
/// Khi một plane khác độ dài `base`.
pub fn combine_components(base: &mut [f32], layers: &[(&Component, &[f32])]) {
    for (c, plane) in layers {
        assert_eq!(base.len(), plane.len());
        let opacity = f32::from(c.opacity) / 100.0;
        for (a, &b) in base.iter_mut().zip(*plane) {
            let b = if c.invert { 1.0 - b } else { b };
            *a = combine(c.op, *a, b * opacity);
        }
    }
}
