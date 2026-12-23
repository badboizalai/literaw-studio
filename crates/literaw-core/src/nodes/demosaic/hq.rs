//! SPEC-P03 T-P03-15 — HQ-Bayer CPU reference (REQ-P03-05, plan §3.3).
//! Clean-room: cài đặt chỉ từ plan §3.3 (Menon, Andriani, Calvagno, IEEE TIP 16(1), 2007); không đọc mã GPL.

// Toạ độ ảnh ≤ 2^24 nên cast index ↔ i32 chính xác; tên 1 ký tự theo ký hiệu plan §3.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use super::falsecolor::median_chroma_crop_cpu;
use super::normalize::NormMosaic;
use super::pad::Cfa;
use super::rcd::RcdError;
use rayon::prelude::*;

/// Halo HQ (plan §3.3, REQ-P03-11). Bán kính phụ thuộc thật là 10 px: hướng 5 → R/B 7 → tinh chỉnh 9 →
/// median 10.
pub const HALO_HQ: u32 = 16;
/// `AlgoParams.decide_tau` (contracts/demosaic_uniforms.wgsl).
const DECIDE_TAU: f32 = 0.1;

/// HQ-Bayer CPU reference trên toàn `m` (đầu ra RGB cùng miền `×wb_ref` với `m`, ≥ 0, không kẹp trên).
///
/// # Errors
/// `UnsupportedCfa` nếu `m.cfa` không phải Bayer hợp lệ; `BufferTooSmall` nếu `m.data` rỗng hoặc ngắn
/// hơn `width · height`.
#[allow(clippy::too_many_lines)] // chuỗi pass tuyến tính, tách ra không dễ đọc hơn
pub fn hq_cpu(m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, RcdError> {
    if !matches!(
        *m.cfa,
        Cfa::Bayer([[0, 1], [1, 2]] | [[2, 1], [1, 0]] | [[1, 0], [2, 1]] | [[1, 2], [0, 1]])
    ) {
        return Err(RcdError::UnsupportedCfa);
    }
    let expected = (m.width as usize * m.height as usize).max(1);
    if m.data.len() < expected {
        return Err(RcdError::BufferTooSmall {
            expected,
            got: m.data.len(),
        });
    }

    // Miền đệm; toạ độ ra ngoài thì kẹp (chỉ chạm tới ngoài vùng phụ thuộc của lõi).
    let pad = HALO_HQ as i32;
    let (w, h) = (m.width as i32 + 2 * pad, m.height as i32 + 2 * pad);
    let idx = |x: i32, y: i32| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
    let color = |x: i32, y: i32| usize::from(m.cfa.color_at_signed(y - pad, x - pad));
    let mos = pass(w, h, |x, y| m.sample(x - pad, y - pad));
    let at = |x: i32, y: i32| mos[idx(x, y)];

    // Bước 1: green theo H và V tại R/B, FIR [−¼, ½, ½, ½, −¼].
    let fir = |x: i32, y: i32, dx: i32, dy: i32| {
        if color(x, y) == 1 {
            return at(x, y);
        }
        0.5 * (at(x - dx, y - dy) + at(x, y) + at(x + dx, y + dy))
            - 0.25 * (at(x - 2 * dx, y - 2 * dy) + at(x + 2 * dx, y + 2 * dy))
    };
    let green_hv = pass(w, h, |x, y| [fir(x, y, 1, 0), fir(x, y, 0, 1)]);

    // Bước 2: trọng số hướng H ∈ {0, ½, 1} tại R/B. Chênh màu bằng 0 tại G nên sai phân trung tâm chỉ
    // khác 0 giữa hai mẫu cùng màu.
    let diff = |x: i32, y: i32, dir: usize| {
        let i = idx(x, y);
        mos[i] - green_hv[i][dir]
    };
    let horiz = pass(w, h, |x, y| {
        if color(x, y) == 1 {
            return 0.0;
        }
        let (mut ch, mut cv) = (0.0f32, 0.0f32);
        for v in y - 2..=y + 2 {
            for u in x - 2..=x + 2 {
                ch += (diff(u + 1, v, 0) - diff(u - 1, v, 0)).abs();
                cv += (diff(u, v + 1, 1) - diff(u, v - 1, 1)).abs();
            }
        }
        // `<=` để vùng phẳng (ch = cv = 0) lấy trung bình.
        if (ch - cv).abs() <= DECIDE_TAU * (ch + cv) {
            0.5
        } else if ch < cv {
            1.0
        } else {
            0.0
        }
    });
    // Trộn giá trị `f(dx, dy)` của trục H và V theo hướng đã chọn tại (x, y).
    let along = |x: i32, y: i32, f: &dyn Fn(i32, i32) -> f32| {
        let k = horiz[idx(x, y)];
        k * f(1, 0) + (1.0 - k) * f(0, 1)
    };

    // Bước 3: R/B theo chênh màu với G; tại G trước, rồi màu còn lại tại R/B theo hướng đã chọn.
    let fill_g = |src: &[[f32; 3]]| {
        pass(w, h, |x, y| {
            let mut out = src[idx(x, y)];
            if color(x, y) == 1 {
                for (dx, dy) in [(1, 0), (0, 1)] {
                    let c = color(x + dx, y + dy);
                    let d = |s: i32| {
                        let p = src[idx(x + s * dx, y + s * dy)];
                        p[c] - p[1]
                    };
                    out[c] = out[1] + 0.5 * (d(-1) + d(1));
                }
            }
            out
        })
    };
    let green = pass(w, h, |x, y| {
        let mut out = [0.0; 3];
        out[color(x, y)] = at(x, y);
        let [gh, gv] = green_hv[idx(x, y)];
        out[1] = along(x, y, &|dx, _| if dx == 1 { gh } else { gv });
        out
    });
    let at_g = fill_g(&green);
    let rgb = pass(w, h, |x, y| {
        let mut out = at_g[idx(x, y)];
        let c = color(x, y);
        if c != 1 {
            let o = 2 - c;
            out[o] = out[1]
                + along(x, y, &|dx, dy| {
                    let d = |s: i32| {
                        let p = at_g[idx(x + s * dx, y + s * dy)];
                        p[o] - p[1]
                    };
                    0.5 * (d(-1) + d(1))
                });
        }
        out
    });

    // Bước 4: tại R/B, thay thành phần cao tần của kênh `t` bằng cao tần của mẫu CFA:
    // t = C + LP(t − C), LP = [⅓, ⅓, ⅓] theo hướng đã chọn. Lần lượt: G, R/B tại G, màu còn lại.
    let refine = |src: &[[f32; 3]], green: bool| {
        pass(w, h, |x, y| {
            let mut out = src[idx(x, y)];
            let c = color(x, y);
            if c != 1 {
                let t = if green { 1 } else { 2 - c };
                out[t] = out[c]
                    + along(x, y, &|dx, dy| {
                        let d = |s: i32| {
                            let p = src[idx(x + s * dx, y + s * dy)];
                            p[t] - p[c]
                        };
                        (d(-1) + d(0) + d(1)) / 3.0
                    });
            }
            out
        })
    };
    let rgb = refine(&fill_g(&refine(&rgb, true)), false);

    // Bước 5: median chênh màu 3×3 (plan §3.5), cắt lại lõi, kẹp âm.
    let mut out = median_chroma_crop_cpu(
        &rgb, w as u32, h as u32, HALO_HQ, HALO_HQ, m.width, m.height,
    );
    for v in out.as_flattened_mut() {
        *v = v.max(0.0);
    }
    Ok(out)
}

/// Một pass: tính `f(x, y)` cho mọi pixel (thứ tự đầu ra cố định → tất định).
fn pass<T: Send>(w: i32, h: i32, f: impl Fn(i32, i32) -> T + Sync) -> Vec<T> {
    (0..w * h)
        .into_par_iter()
        .map(|i| f(i % w, i / w))
        .collect()
}
