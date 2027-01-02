use super::{
    FaceMetrics, Status, background_status, face_status, measure_face, monk_gap_ok, run_status,
};

fn face(before_hue: f64, after_hue: f64) -> FaceMetrics {
    FaceMetrics {
        before_hue,
        after_hue,
        delta_l: 0.0,
        newly_clipped: 0,
        pixels: 200,
        nonfinite: 0,
    }
}

// TC-GOLD-TRD-001
#[test]
fn hue_moves_toward_the_band_on_the_short_arc() {
    use Status::{Fail, Pass};
    for (before, after, expected) in [
        (38.0, 41.0, Pass),
        (38.0, 35.0, Fail),
        (50.0, 56.0, Fail),
        (58.0, 51.0, Pass),
        (358.0, 4.0, Pass),
        (38.0, 47.0, Fail),
        (42.0, 50.0, Pass),
        (55.0, 55.0, Pass),
    ] {
        assert_eq!(face_status(face(before, after), false, false), expected);
    }
}

// TC-GOLD-TRD-001
#[test]
fn intentional_cast_only_waives_hue() {
    let cast = face(50.0, 180.0);
    assert_eq!(face_status(cast, false, false), Status::Fail);
    assert_eq!(face_status(cast, true, false), Status::Pass);
    for bad in [
        FaceMetrics {
            delta_l: -8.01,
            ..cast
        },
        FaceMetrics {
            newly_clipped: 2,
            ..cast
        },
        FaceMetrics {
            nonfinite: 1,
            ..cast
        },
    ] {
        assert_eq!(face_status(bad, true, false), Status::Fail);
    }
    let clip_edge = FaceMetrics {
        newly_clipped: 1,
        ..cast
    };
    assert_eq!(face_status(clip_edge, true, false), Status::Pass);
    let luminance = FaceMetrics {
        delta_l: 5.0,
        ..cast
    };
    assert_eq!(face_status(luminance, true, false), Status::Pass);
    assert_eq!(face_status(luminance, true, true), Status::Fail);
}

// TC-GOLD-TRD-001
#[test]
fn measures_only_the_same_skin_pixels_and_requires_evidence() {
    let before = [[50., 10., 10.], [50., 10., 10.], [99., -50., -50.]];
    let after = [[52., 10., 10.], [54., 10., 10.], [0., 100., 100.]];
    let clips = [false, true, true];
    let skin = [true, true, false];
    let got = measure_face(&before, &after, &clips, &skin).unwrap();
    assert!((got.before_hue - 45.0).abs() < 1e-9);
    assert!((got.after_hue - 45.0).abs() < 1e-9);
    assert!((got.delta_l - 3.0).abs() < 1e-9);
    assert_eq!((got.newly_clipped, got.pixels, got.nonfinite), (1, 2, 0));
    assert!(measure_face(&before, &after, &clips, &[false; 3]).is_none());
    assert!(measure_face(&before, &after[..2], &clips, &skin).is_none());

    let mut invalid = after;
    invalid[0][0] = f64::NAN;
    let got = measure_face(&before, &invalid, &clips, &skin).unwrap();
    assert_eq!(face_status(got, true, false), Status::Fail);
}

// TC-GOLD-TRD-001
#[test]
fn monk_gap_and_backgrounds_are_checked_per_amount() {
    let all_pass = [(20, 20); 4];
    assert!(monk_gap_ok([(20, 20), (20, 19), (40, 39), (40, 38)]));
    assert!(!monk_gap_ok([(20, 20), (20, 18), (20, 19), (20, 20)]));
    assert!(!monk_gap_ok([(20, 20), (20, 20), (0, 0), (20, 20)]));
    assert_eq!(run_status(all_pass, &[Status::Pass], true), Status::Pass);
    assert_eq!(
        run_status(all_pass, &[Status::Pass], false),
        Status::Pending
    );
    assert_eq!(
        run_status(all_pass, &[Status::Pending], true),
        Status::Pending
    );
    assert_eq!(run_status(all_pass, &[Status::Fail], true), Status::Fail);
    assert_eq!(
        run_status(
            [(20, 19), (20, 20), (20, 20), (20, 20)],
            &[Status::Pass],
            true
        ),
        Status::Fail
    );
    assert_eq!(background_status(0, 1, 100), Status::Pass);
    assert_eq!(background_status(0, 2, 100), Status::Fail);
    assert_eq!(background_status(1, 0, 100), Status::Fail);
    assert_eq!(background_status(0, 0, 0), Status::Pending);
}
