//! SPEC-P03 T-P03-12 — Khử màu giả hậu kỳ bằng median chênh màu 3×3 (plan §3.5, Q-P03-06).
//!
//! `Δr = R − G`, `Δb = B − G`; `Δr' = median_{3×3}(Δr)`, `Δb' = median_{3×3}(Δb)`;
//! `R = G + Δr'`, `B = G + Δb'`. Dùng mạng so sánh cố định 19 compare-swap (không phân nhánh),
//! khớp từng phép toán với `crates/literaw-gpu/shaders/demosaic/falsecolor.wgsl`.

/// Median của 9 số `f32` bằng mạng so sánh cố định 19 compare-swap (không phân nhánh).
#[must_use]
pub fn median9(_v: [f32; 9]) -> f32 {
    unimplemented!("T-P03-12: median9")
}

/// Áp bộ lọc median chênh màu 3×3 lên ảnh RGB `width × height` (row-major).
/// Biên ảnh kẹp toạ độ vào `[0, width - 1] × [0, height - 1]` (khớp `falsecolor.wgsl`).
///
/// # Panics
/// Nếu `rgb.len() != (width as usize).saturating_mul(height as usize)`.
#[must_use]
pub fn median_chroma_cpu(_rgb: &[[f32; 3]], _width: u32, _height: u32) -> Vec<[f32; 3]> {
    unimplemented!("T-P03-12: median_chroma_cpu")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    // TC-UNIT-DEMOS-010: median mạng so sánh 19 compare-swap == phần tử thứ 4 sau sắp xếp.
    proptest! {
        #[test]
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
            let want = if mask.count_ones() >= 5 { 1.0 } else { 0.0 };
            assert_eq!(median9(xs), want, "mask={mask:#011b}");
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
            assert_eq!(p[1], orig[1], "kênh G phải giữ nguyên tại {i}");
            assert!((p[0] - 0.4).abs() < 1e-6, "R tại {i}: {}", p[0]);
            assert!((p[2] - 0.6).abs() < 1e-6, "B tại {i}: {}", p[2]);
        }
    }

    // TC-UNIT-DEMOS-010: falsecolor.wgsl hợp lệ qua naga (entry `median_chroma`, WG 8×8).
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
    }
}
