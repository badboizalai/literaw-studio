//! CLI runner printing the SPEC-P04 T-P04-08 `moxcms` vs `lcms2` spike report.
#![forbid(unsafe_code)]

use moxcms::ColorProfile;
use moxcms_eval::profiles::{
    StandardSpace, build_lcms2_v2_srgb_bytes, build_moxcms_standard,
    build_synthetic_lut_monitor_icc, header_icc_version, tag_type_signature,
    verify_encoded_colorants,
};
use moxcms_eval::{benchmark_lut_bake, run_full_suite};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("# moxcms 0.9.3 vs lcms2 6.3.0 — Spike Report (T-P04-08)\n");

    println!("## 1. ICC Encode (v2 vs v4)");
    let v2_in = build_lcms2_v2_srgb_bytes()?;
    let v2_reencoded = ColorProfile::new_from_slice(&v2_in)?.encode()?;
    let srgb_v4 = build_moxcms_standard(StandardSpace::Srgb)?.encode()?;
    println!(
        "- Input lcms2 v2.4 ({:?}, {} B) -> moxcms re-encode: {:?} ({} B) [moxcms promotes < V4_0 to V4_0; no v2 encode]",
        header_icc_version(&v2_in),
        v2_in.len(),
        header_icc_version(&v2_reencoded),
        v2_reencoded.len()
    );
    println!(
        "- New default profile encode: {:?} ({} B)",
        header_icc_version(&srgb_v4),
        srgb_v4.len()
    );

    for space in [
        StandardSpace::Srgb,
        StandardSpace::DisplayP3,
        StandardSpace::AdobeRgbCompat,
        StandardSpace::Rec2020Gamma24,
    ] {
        let bytes = build_moxcms_standard(space)?.encode()?;
        let max_err = verify_encoded_colorants(&bytes, space, 1e-4)?;
        let lcms_prof = lcms2::Profile::new_icc(&bytes)?;
        let desc = lcms_prof
            .info(lcms2::InfoType::Description, lcms2::Locale::none())
            .unwrap_or_default();
        println!(
            "- `{desc}`: {} B, v{:.1}, matrix_shaper={}, max_colorant_err={max_err:.2e}",
            bytes.len(),
            lcms_prof.version(),
            lcms_prof.is_matrix_shaper()
        );
    }

    println!("\n## 2. Synthetic mAB/mBA LUT Monitor Profile");
    let lut_bytes = build_synthetic_lut_monitor_icc()?;
    let lcms_lut = lcms2::Profile::new_icc(&lut_bytes)?;
    println!(
        "- Size: {} B, version: {:?}, A2B1 type: {:?}, B2A1 type: {:?}, lcms2 is_clut(A2B)={}, is_clut(B2A)={}",
        lut_bytes.len(),
        header_icc_version(&lut_bytes),
        tag_type_signature(&lut_bytes, b"A2B1").map(|s| String::from_utf8_lossy(&s).into_owned()),
        tag_type_signature(&lut_bytes, b"B2A1").map(|s| String::from_utf8_lossy(&s).into_owned()),
        lcms_lut.is_clut(lcms2::Intent::RelativeColorimetric, 0),
        lcms_lut.is_clut(lcms2::Intent::RelativeColorimetric, 1),
    );

    println!("\n## 3. Accuracy: 17^3 grid (4,913 pts) f32 RelativeColorimetric (no BPC)");
    println!("| Transform | Mean dE00 | p95 dE00 | Max dE00 | Max |dRGB| |");
    println!("|---|---:|---:|---:|---:|");
    for r in run_full_suite()? {
        println!(
            "| {} | {:.5} | {:.5} | {:.5} | {:.6} |",
            r.name, r.stats.mean, r.stats.p95, r.stats.max, r.max_rgb_diff
        );
    }

    println!("\n## 4. LUT Bake CPU Timing (moxcms f32)");
    let rec2020_lin = build_moxcms_standard(StandardSpace::Rec2020Linear)?.encode()?;
    for (label, dst) in [("sRGB v4", &srgb_v4), ("LUT monitor mBA", &lut_bytes)] {
        for dim in [33_usize, 65_usize] {
            let t = benchmark_lut_bake(label, &rec2020_lin, dst, dim)?;
            println!("- {} ({}^3): {:.2} ms", t.label, t.grid_dim, t.elapsed_ms);
        }
    }

    Ok(())
}
