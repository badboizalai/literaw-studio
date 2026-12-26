//! Separable 2D sliding-window min filter (SPEC-P05 T-P05-17, plan §5.1).
//!
//! Used by N10 dehaze dark channel prior (`min_{y ∈ Ω_ρ(x)}`). Each row/column uses an O(n)
//! monotonic deque with clamp-to-edge boundaries and parallelizes deterministically across rows.

use std::collections::VecDeque;

use rayon::prelude::*;

use crate::ops::pyramid::Plane;

#[inline]
fn sanitize(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// 1D sliding-window minimum with radius `r` and clamp-to-edge boundaries.
fn min_1d(src: &[f32], dst: &mut [f32], r: usize) {
    let n = src.len();
    if n == 0 {
        return;
    }
    if r == 0 {
        for (o, &v) in dst.iter_mut().zip(src) {
            *o = sanitize(v);
        }
        return;
    }

    let mut deque: VecDeque<(usize, f32)> = VecDeque::with_capacity((2 * r + 1).min(n));
    let push = |deque: &mut VecDeque<(usize, f32)>, idx: usize, val: f32| {
        while let Some(&(_, back)) = deque.back() {
            if back >= val {
                deque.pop_back();
            } else {
                break;
            }
        }
        deque.push_back((idx, val));
    };

    let init_end = r.min(n - 1);
    for (j, &v) in src.iter().enumerate().take(init_end + 1) {
        push(&mut deque, j, sanitize(v));
    }

    for (i, out) in dst.iter_mut().enumerate() {
        if i > 0 {
            let enter = i + r;
            if enter < n {
                push(&mut deque, enter, sanitize(src[enter]));
            }
        }
        let min_idx = i.saturating_sub(r);
        while let Some(&(idx, _)) = deque.front() {
            if idx < min_idx {
                deque.pop_front();
            } else {
                break;
            }
        }
        *out = deque.front().map_or(0.0, |&(_, v)| v);
    }
}

fn transpose(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut dst = vec![0.0_f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        for (x, &v) in row.iter().enumerate() {
            dst[x * h + y] = v;
        }
    }
    dst
}

/// Separable 2D min filter with square window `(2r + 1) × (2r + 1)` and clamp-to-edge boundaries.
#[must_use]
pub fn min_filter_plane(src: &Plane, r: usize) -> Plane {
    if src.w == 0 || src.h == 0 {
        return Plane::new(src.w, src.h, 0.0);
    }
    if r == 0 {
        return Plane {
            w: src.w,
            h: src.h,
            data: src.data.iter().map(|&v| sanitize(v)).collect(),
        };
    }

    let mut tmp = vec![0.0_f32; src.w * src.h];
    tmp.par_chunks_mut(src.w)
        .zip(src.data.par_chunks(src.w))
        .for_each(|(dst, row)| min_1d(row, dst, r));

    let trans = transpose(&tmp, src.w, src.h);
    let mut trans_out = vec![0.0_f32; src.w * src.h];
    trans_out
        .par_chunks_mut(src.h)
        .zip(trans.par_chunks(src.h))
        .for_each(|(dst, col)| min_1d(col, dst, r));

    Plane {
        w: src.w,
        h: src.h,
        data: transpose(&trans_out, src.h, src.w),
    }
}
