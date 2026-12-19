//! SPEC-P03 T-P03-12 — Khử màu giả hậu kỳ bằng median chênh màu 3×3 (plan §3.5, Q-P03-06).
//!
//! `Δr = R − G`, `Δb = B − G`; `Δr' = median_{3×3}(Δr)`, `Δb' = median_{3×3}(Δb)`;
//! `R = G + Δr'`, `B = G + Δb'`. Dùng mạng so sánh cố định 19 compare-swap (không phân nhánh),
//! khớp từng phép toán với `crates/literaw-gpu/shaders/demosaic/falsecolor.wgsl`.

#[inline]
fn cswap(v: &mut [f32; 9], a: usize, b: usize) {
    let lo = v[a].min(v[b]);
    let hi = v[a].max(v[b]);
    v[a] = lo;
    v[b] = hi;
}

/// Median của 9 số `f32` bằng mạng so sánh cố định 19 compare-swap (không phân nhánh).
///
/// Thứ tự chuẩn (3×3 bộ ba → max hàng nhỏ → min hàng lớn → sắp hàng giữa → median 3 ứng viên),
/// trùng từng bước với `median9_vec2` trong `falsecolor.wgsl`.
#[must_use]
pub fn median9(mut v: [f32; 9]) -> f32 {
    // 3 bộ ba (9 compare-swap)
    cswap(&mut v, 0, 1);
    cswap(&mut v, 1, 2);
    cswap(&mut v, 0, 1);

    cswap(&mut v, 3, 4);
    cswap(&mut v, 4, 5);
    cswap(&mut v, 3, 4);

    cswap(&mut v, 6, 7);
    cswap(&mut v, 7, 8);
    cswap(&mut v, 6, 7);

    // max của 3 phần tử nhỏ nhất → v[6] (2 compare-swap)
    cswap(&mut v, 0, 3);
    cswap(&mut v, 3, 6);

    // min của 3 phần tử lớn nhất → v[2] (2 compare-swap)
    cswap(&mut v, 5, 8);
    cswap(&mut v, 2, 5);

    // median của 3 phần tử giữa → v[4] (3 compare-swap)
    cswap(&mut v, 1, 4);
    cswap(&mut v, 4, 7);
    cswap(&mut v, 1, 4);

    // median của 3 ứng viên còn lại {v[2], v[4], v[6]} → v[4] (3 compare-swap)
    cswap(&mut v, 2, 4);
    cswap(&mut v, 4, 6);
    cswap(&mut v, 2, 4);

    v[4]
}

/// Áp bộ lọc median chênh màu 3×3 lên vùng `(x0..x0+out_w, y0..y0+out_h)` trong ảnh RGB
/// `width × height` (row-major). Biên ảnh kẹp toạ độ vào `[0, width - 1] × [0, height - 1]`
/// (khớp `falsecolor.wgsl`).
///
/// # Panics
/// Nếu `rgb.len() != width * height` hoặc vùng cắt vượt quá `width × height`.
#[must_use]
pub(crate) fn median_chroma_crop_cpu(
    rgb: &[[f32; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    out_w: u32,
    out_h: u32,
) -> Vec<[f32; 3]> {
    let w = width as usize;
    let h = height as usize;
    assert_eq!(rgb.len(), w.saturating_mul(h));
    let ox = x0 as usize;
    let oy = y0 as usize;
    let ow = out_w as usize;
    let oh = out_h as usize;
    assert!(ox.saturating_add(ow) <= w && oy.saturating_add(oh) <= h);
    if ow == 0 || oh == 0 {
        return Vec::new();
    }

    let chroma: Vec<[f32; 2]> = rgb.iter().map(|&[r, g, b]| [r - g, b - g]).collect();
    let max_x = w - 1;
    let max_y = h - 1;
    let mut out = Vec::with_capacity(ow.saturating_mul(oh));
    for y in oy..oy + oh {
        let ys = [y.saturating_sub(1), y, (y + 1).min(max_y)];
        for x in ox..ox + ow {
            let xs = [x.saturating_sub(1), x, (x + 1).min(max_x)];
            let mut dr = [0.0f32; 9];
            let mut db = [0.0f32; 9];
            let mut k = 0;
            for &yy in &ys {
                let row = yy * w;
                for &xx in &xs {
                    let c = chroma[row + xx];
                    dr[k] = c[0];
                    db[k] = c[1];
                    k += 1;
                }
            }
            let g = rgb[y * w + x][1];
            out.push([g + median9(dr), g, g + median9(db)]);
        }
    }
    out
}

/// Áp bộ lọc median chênh màu 3×3 lên toàn bộ ảnh RGB `width × height` (row-major).
/// Biên ảnh kẹp toạ độ vào `[0, width - 1] × [0, height - 1]` (khớp `falsecolor.wgsl`).
///
/// # Panics
/// Nếu `rgb.len() != (width as usize).saturating_mul(height as usize)`.
#[must_use]
pub fn median_chroma_cpu(rgb: &[[f32; 3]], width: u32, height: u32) -> Vec<[f32; 3]> {
    median_chroma_crop_cpu(rgb, width, height, 0, 0, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    // TC-UNIT-DEMOS-010: median mạng so sánh 19 compare-swap == phần tử thứ 4 sau sắp xếp.
    proptest! {
        #[test]
        #[allow(clippy::float_cmp)]
        fn median9_matches_sorted_proptest(
            xs in prop::array::uniform9(-1e6f32..=1e6f32),
        ) {
            let mut sorted = xs;
            sorted.sort_by(f32::total_cmp);
            let got = median9(xs);
            prop_assert_eq!(got, sorted[4]);
        }
    }

    // TC-UNIT-DEMOS-010: nguyên lý 0-1 (Knuth) — đúng trên mọi 2^9 = 512 vector nhị phân
    // đồng nghĩa đúng trên mọi 9! hoán vị.
    #[test]
    fn median9_zero_one_principle() {
        for mask in 0u16..512 {
            let xs: [f32; 9] = std::array::from_fn(|i| f32::from((mask >> i) & 1));
            let want = if mask.count_ones() >= 5 {
                1.0f32
            } else {
                0.0f32
            };
            assert_eq!(median9(xs).to_bits(), want.to_bits(), "mask={mask:#011b}");
        }
    }

    // TC-UNIT-DEMOS-010: median_chroma_cpu loại xung màu giả 1 px, giữ nguyên G và vùng phẳng.
    #[test]
    fn median_chroma_removes_impulse_and_preserves_green() {
        let (w, h) = (5u32, 5u32);
        let mut rgb = vec![[0.4f32, 0.5, 0.6]; (w * h) as usize];
        // Đưa xung false-color mạnh vào pixel giữa (2, 2); G giữ nguyên.
        rgb[12] = [0.95, 0.5, 0.05];
        let out = median_chroma_cpu(&rgb, w, h);
        assert_eq!(out.len(), rgb.len());
        for (i, (&p, &orig)) in out.iter().zip(&rgb).enumerate() {
            assert_eq!(
                p[1].to_bits(),
                orig[1].to_bits(),
                "kênh G phải giữ nguyên tại {i}"
            );
            assert!((p[0] - 0.4).abs() < 1e-6, "R tại {i}: {}", p[0]);
            assert!((p[2] - 0.6).abs() < 1e-6, "B tại {i}: {}", p[2]);
        }
    }

    // TC-UNIT-DEMOS-010: falsecolor.wgsl hợp lệ qua naga (entry `median_chroma`, WG 8×8, shared 800 B).
    #[test]
    fn falsecolor_wgsl_validates_with_naga() {
        let src = format!(
            "{}\n{}\n",
            include_str!("../../../../literaw-gpu/shaders/demosaic/common.wgsl"),
            include_str!("../../../../literaw-gpu/shaders/demosaic/falsecolor.wgsl"),
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| {
            panic!(
                "falsecolor.wgsl không parse được: {}",
                e.emit_to_string(&src)
            )
        });
        let flags = naga::valid::ValidationFlags::all();
        if let Err(err) =
            naga::valid::Validator::new(flags, naga::valid::Capabilities::empty()).validate(&module)
        {
            panic!("falsecolor.wgsl không validate: {err}");
        }
        let ep = module
            .entry_points
            .iter()
            .find(|e| e.name == "median_chroma")
            .expect("thiếu entry point median_chroma");
        assert_eq!(ep.stage, naga::ShaderStage::Compute);
        assert_eq!(ep.workgroup_size, [8, 8, 1]);
        let has_wg_shared = module.global_variables.iter().any(|(_, g)| {
            g.space == naga::AddressSpace::WorkGroup && g.name.as_deref() == Some("tile_chroma")
        });
        assert!(
            has_wg_shared,
            "thiếu bộ nhớ dùng chung tile_chroma (10×10×2 f32)"
        );
    }
}
