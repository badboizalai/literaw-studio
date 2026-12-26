//! `cc-synth` — sinh dữ liệu ColorChecker tổng hợp SYN-CC (SPEC-P04 T-P04-17, plan §3.11)
//! và cung cấp mô hình camera ảo + phổ dùng chung cho SPEC-P05 T-P05-02.
#![forbid(unsafe_code)]

pub mod camera;
pub mod spectral;
pub mod synth;

#[cfg(test)]
mod tests {
    use literaw_color::primaries::{D65_XY, xyz_to_xy};

    use crate::camera::{VirtualCamera, fit_dng_matrices};
    use crate::spectral::{IlluminantKind, colorchecker_24};
    use crate::synth::{generate_syn_cc, reference_lab_d50};

    #[test]
    fn illuminant_white_points_match_cie() {
        let d65 = xyz_to_xy(IlluminantKind::D65.white_xyz()).unwrap();
        assert!(
            (d65.x - D65_XY.x).abs() < 5e-4 && (d65.y - D65_XY.y).abs() < 5e-4,
            "{d65:?}"
        );

        let stda = xyz_to_xy(IlluminantKind::StdA.white_xyz()).unwrap();
        assert!(
            (stda.x - 0.44757).abs() < 5e-4 && (stda.y - 0.40745).abs() < 5e-4,
            "{stda:?}"
        );
    }

    #[test]
    fn colorchecker_reflectances_are_physical_and_skin_hue_in_range() {
        let patches = colorchecker_24();
        for p in &patches {
            assert!(
                p.reflectance.iter().all(|&r| (0.01..=0.98).contains(&r)),
                "patch {} out of [0.01, 0.98]",
                p.name
            );
        }
        // Ô 19–24 là thang xám phẳng giảm dần.
        for pair in patches[18..24].windows(2) {
            assert!(pair[0].reflectance[0] > pair[1].reflectance[0]);
        }
        // Ô da 1–2 nằm trong dải hue Lab 42°–55° (trục C Beauty model, spec §6).
        let (labs, _) = reference_lab_d50(&patches, IlluminantKind::D65).unwrap();
        for idx in [0usize, 1] {
            let lab = labs[idx];
            let hue = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
            assert!(
                (40.0..=58.0).contains(&hue),
                "skin patch {} hue={hue:.1}° lab={lab:?}",
                idx + 1
            );
        }
    }

    #[test]
    fn virtual_cameras_are_non_negative_and_fit_dng() {
        let patches = colorchecker_24();
        for cam in VirtualCamera::ALL {
            let q = cam.sensitivities();
            assert!(q.iter().flatten().all(|&v| v.is_finite() && v >= 0.0));
            let fitted = fit_dng_matrices(cam, &patches).unwrap();
            assert!(fitted.cm1_stda.iter().flatten().all(|v| v.is_finite()));
            assert!(fitted.cm2_d65.iter().flatten().all(|v| v.is_finite()));
            assert!(fitted.fm1_stda.iter().flatten().all(|v| v.is_finite()));
            assert!(fitted.fm2_d65.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn syn_cc_generation_is_deterministic() {
        let a = generate_syn_cc().unwrap();
        let b = generate_syn_cc().unwrap();
        assert_eq!(a.manifest.cases.len(), 4);
        for (ca, cb) in a.manifest.cases.iter().zip(&b.manifest.cases) {
            assert_eq!(ca.blake3, cb.blake3);
            assert_eq!(a.mosaics[&ca.mosaic_file], b.mosaics[&cb.mosaic_file]);
        }
    }

    #[test]
    fn committed_syn_cc_fixtures_match_generator() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/color/syn-cc");
        let on_disk = std::fs::read_to_string(dir.join("manifest.json"))
            .expect("testdata/color/syn-cc/manifest.json must exist");
        let fresh = generate_syn_cc().unwrap();
        let fresh_json = format!(
            "{}\n",
            serde_json::to_string_pretty(&fresh.manifest).unwrap()
        );
        assert_eq!(
            on_disk, fresh_json,
            "manifest.json out of sync with cc-synth"
        );
        for (name, bytes) in &fresh.mosaics {
            let disk_bytes = std::fs::read(dir.join(name)).expect("mosaic file");
            assert_eq!(
                &disk_bytes, bytes,
                "mosaic {name} out of sync with cc-synth"
            );
        }
    }
}
