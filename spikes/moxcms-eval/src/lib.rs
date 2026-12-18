//! SPEC-P04 T-P04-08 spike: evaluate `moxcms` vs `lcms2` across matrix/TRC, v2, and mAB/mBA LUT profiles.
#![forbid(unsafe_code)]

pub mod delta_e;
pub mod profiles;

use std::time::Instant;

use delta_e::{DeltaEStats, delta_e_2000, xyz_d50_to_lab};
use literaw_color::primaries::mat_vec;
use moxcms::{
    BarycentricWeightScale, ColorProfile, InterpolationMethod, Layout, RenderingIntent,
    TransformOptions,
};
use profiles::{
    StandardSpace, build_lcms2_v2_srgb_bytes, build_moxcms_standard,
    build_synthetic_lut_monitor_icc,
};

/// Generate a uniform `n³` RGB f32 grid in `[0.0, 1.0]³` (length `n * n * n * 3`).
#[must_use]
pub fn make_grid_f32(n: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(n * n * n * 3);
    #[allow(clippy::cast_precision_loss)]
    let denom = (n - 1) as f32;
    for r in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let rf = r as f32 / denom;
        for g in 0..n {
            #[allow(clippy::cast_precision_loss)]
            let gf = g as f32 / denom;
            for b in 0..n {
                #[allow(clippy::cast_precision_loss)]
                let bf = b as f32 / denom;
                out.push(rf);
                out.push(gf);
                out.push(bf);
            }
        }
    }
    out
}

/// Run an f32 RGB→RGB transform with `moxcms` (RelativeColorimetric, no BPC, Tetrahedral).
///
/// # Errors
/// Returns an error if parsing or transform execution fails.
pub fn run_moxcms_f32(src_icc: &[u8], dst_icc: &[u8], input: &[f32]) -> Result<Vec<f32>, String> {
    let src =
        ColorProfile::new_from_slice(src_icc).map_err(|e| format!("moxcms src parse: {e}"))?;
    let dst =
        ColorProfile::new_from_slice(dst_icc).map_err(|e| format!("moxcms dst parse: {e}"))?;
    let opts = TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        allow_use_cicp_transfer: false,
        prefer_fixed_point: false,
        interpolation_method: InterpolationMethod::Tetrahedral,
        barycentric_weight_scale: BarycentricWeightScale::High,
    };
    let xform = src
        .create_transform_f32(Layout::Rgb, &dst, Layout::Rgb, opts)
        .map_err(|e| format!("moxcms create_transform_f32: {e}"))?;
    let mut out = vec![0.0_f32; input.len()];
    xform
        .transform(input, &mut out)
        .map_err(|e| format!("moxcms transform: {e}"))?;
    Ok(out)
}

/// Run an f32 RGB→RGB transform with `lcms2` (RelativeColorimetric, no BPC).
///
/// # Errors
/// Returns an error if parsing or transform creation fails.
pub fn run_lcms2_f32(src_icc: &[u8], dst_icc: &[u8], input: &[f32]) -> Result<Vec<f32>, String> {
    let src = lcms2::Profile::new_icc(src_icc).map_err(|e| format!("lcms2 src parse: {e}"))?;
    let dst = lcms2::Profile::new_icc(dst_icc).map_err(|e| format!("lcms2 dst parse: {e}"))?;
    let xform = lcms2::Transform::<[f32; 3], [f32; 3]>::new_flags(
        &src,
        lcms2::PixelFormat::RGB_FLT,
        &dst,
        lcms2::PixelFormat::RGB_FLT,
        lcms2::Intent::RelativeColorimetric,
        lcms2::Flags::NO_CACHE | lcms2::Flags::NO_OPTIMIZE,
    )
    .map_err(|e| format!("lcms2 transform: {e}"))?;

    let pixel_count = input.len() / 3;
    let src_px: Vec<[f32; 3]> = input.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let mut dst_px = vec![[0.0_f32; 3]; pixel_count];
    xform.transform_pixels(&src_px, &mut dst_px);

    let mut out = Vec::with_capacity(input.len());
    for p in dst_px {
        out.extend_from_slice(&p);
    }
    Ok(out)
}

/// Result of comparing `moxcms` vs `lcms2` on one transform scenario.
#[derive(Debug, Clone)]
pub struct ComparisonResult {
    pub name: String,
    pub stats: DeltaEStats,
    pub max_rgb_diff: f32,
}

/// Compare `moxcms` vs `lcms2` on a 17³ grid, converting output RGB to CIE XYZ D50 via `to_xyz`.
///
/// # Errors
/// Returns an error if either CMS fails.
pub fn compare_grid<F>(
    name: &str,
    src_icc: &[u8],
    dst_icc: &[u8],
    grid: &[f32],
    to_xyz_d50: F,
) -> Result<ComparisonResult, String>
where
    F: Fn([f32; 3]) -> Result<[f64; 3], String>,
{
    let mox = run_moxcms_f32(src_icc, dst_icc, grid)?;
    let lcms = run_lcms2_f32(src_icc, dst_icc, grid)?;

    let mut des = Vec::with_capacity(grid.len() / 3);
    let mut max_rgb_diff = 0.0_f32;
    for (m, l) in mox.chunks_exact(3).zip(lcms.chunks_exact(3)) {
        let m_rgb = [m[0], m[1], m[2]];
        let l_rgb = [l[0], l[1], l[2]];
        for c in 0..3 {
            max_rgb_diff = max_rgb_diff.max((m_rgb[c] - l_rgb[c]).abs());
        }
        let lab_m = xyz_d50_to_lab(to_xyz_d50(m_rgb)?);
        let lab_l = xyz_d50_to_lab(to_xyz_d50(l_rgb)?);
        des.push(delta_e_2000(lab_m, lab_l));
    }

    Ok(ComparisonResult {
        name: name.to_owned(),
        stats: DeltaEStats::from_samples(des),
        max_rgb_diff,
    })
}

/// Result of timing `moxcms` transform creation + 3D LUT bake.
#[derive(Debug, Clone)]
pub struct BakeTiming {
    pub label: String,
    pub grid_dim: usize,
    pub elapsed_ms: f64,
}

/// Measure `moxcms` transform setup + f32 LUT bake time in milliseconds.
///
/// # Errors
/// Returns an error if transform creation or execution fails.
pub fn benchmark_lut_bake(
    label: &str,
    src_icc: &[u8],
    dst_icc: &[u8],
    grid_dim: usize,
) -> Result<BakeTiming, String> {
    let grid = make_grid_f32(grid_dim);
    let start = Instant::now();
    let _out = run_moxcms_f32(src_icc, dst_icc, &grid)?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok(BakeTiming {
        label: label.to_owned(),
        grid_dim,
        elapsed_ms,
    })
}

/// Run the full spike comparison suite on a 17³ grid (4,913 samples per transform).
///
/// # Errors
/// Returns an error if any profile construction or transform fails.
pub fn run_full_suite() -> Result<Vec<ComparisonResult>, String> {
    let grid = make_grid_f32(17);

    let rec2020_lin_icc = build_moxcms_standard(StandardSpace::Rec2020Linear)?
        .encode()
        .map_err(|e| format!("encode rec2020 lin: {e}"))?;
    let srgb_icc = build_moxcms_standard(StandardSpace::Srgb)?
        .encode()
        .map_err(|e| format!("encode srgb: {e}"))?;
    let p3_icc = build_moxcms_standard(StandardSpace::DisplayP3)?
        .encode()
        .map_err(|e| format!("encode p3: {e}"))?;
    let adobe_icc = build_moxcms_standard(StandardSpace::AdobeRgbCompat)?
        .encode()
        .map_err(|e| format!("encode adobe: {e}"))?;
    let rec2020_g24_icc = build_moxcms_standard(StandardSpace::Rec2020Gamma24)?
        .encode()
        .map_err(|e| format!("encode rec2020 g24: {e}"))?;
    let v2_srgb_icc = build_lcms2_v2_srgb_bytes()?;
    let lut_monitor_icc = build_synthetic_lut_monitor_icc()?;

    let p3_to_xyz = StandardSpace::DisplayP3.expected_d50_colorants()?;
    let lut_monitor_to_xyz = move |rgb: [f32; 3]| -> Result<[f64; 3], String> {
        let lin = [
            f64::from(rgb[0]).clamp(0.0, 1.0).powf(2.2),
            f64::from(rgb[1]).clamp(0.0, 1.0).powf(2.15),
            f64::from(rgb[2]).clamp(0.0, 1.0).powf(2.25),
        ];
        Ok(mat_vec(&p3_to_xyz, lin))
    };

    let results = vec![
        // Forward: Working Rec.2020 linear -> target
        compare_grid(
            "Rec2020-lin -> sRGB (v4)",
            &rec2020_lin_icc,
            &srgb_icc,
            &grid,
            |rgb| StandardSpace::Srgb.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "Rec2020-lin -> Display P3 (v4)",
            &rec2020_lin_icc,
            &p3_icc,
            &grid,
            |rgb| StandardSpace::DisplayP3.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "Rec2020-lin -> AdobeRGB-compat (v4)",
            &rec2020_lin_icc,
            &adobe_icc,
            &grid,
            |rgb| StandardSpace::AdobeRgbCompat.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "Rec2020-lin -> Rec2020 g2.4 (v4)",
            &rec2020_lin_icc,
            &rec2020_g24_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Gamma24.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "Rec2020-lin -> LUT monitor (mBA)",
            &rec2020_lin_icc,
            &lut_monitor_icc,
            &grid,
            lut_monitor_to_xyz,
        )?,
        // Reverse (N06-RGB): source -> Working Rec.2020 linear
        compare_grid(
            "sRGB (v4) -> Rec2020-lin",
            &srgb_icc,
            &rec2020_lin_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Linear.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "sRGB (lcms2 v2.4) -> Rec2020-lin",
            &v2_srgb_icc,
            &rec2020_lin_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Linear.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "Display P3 (v4) -> Rec2020-lin",
            &p3_icc,
            &rec2020_lin_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Linear.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "AdobeRGB-compat (v4) -> Rec2020-lin",
            &adobe_icc,
            &rec2020_lin_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Linear.encoded_rgb_to_xyz_d50(rgb),
        )?,
        compare_grid(
            "LUT monitor (mAB) -> Rec2020-lin",
            &lut_monitor_icc,
            &rec2020_lin_icc,
            &grid,
            |rgb| StandardSpace::Rec2020Linear.encoded_rgb_to_xyz_d50(rgb),
        )?,
    ];

    Ok(results)
}
