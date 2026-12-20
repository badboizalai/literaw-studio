//! TC-UNIT-RAW-001 — Orientation EXIF 1–8 → ma trận xoay đúng (REQ-P01-02, REQ-P01-04).

use literaw_raw::orientation::{Transform, flip_to_exif};

/// Upright position of stored pixel (0,0) for a stored image of `h × w` (H=2, W=3 here).
/// Expected corners follow the EXIF 2.3 spec figure for each orientation value.
#[test]
// TC-UNIT-RAW-001
fn exif_1_to_8_maps_stored_origin_to_correct_corner() {
    let (h, w) = (2usize, 3usize);
    // (row, col) of stored (0,0) after rotation/mirror, per EXIF orientation 1..=8.
    let expected = [
        (0, 0), // 1: normal
        (0, 2), // 2: mirror horizontal
        (1, 2), // 3: rotate 180
        (1, 0), // 4: mirror vertical
        (0, 0), // 5: transpose
        (0, 1), // 6: rotate 90 CW (upright is 3×2, so the top-right of the stored image lands at row 0, col H-1)
        (2, 1), // 7: transverse
        (2, 0), // 8: rotate 270 CW
    ];
    for (i, want) in expected.iter().enumerate() {
        let t = Transform::from_exif(u8::try_from(i + 1).unwrap()).unwrap();
        let got = t.map(h, w, 0, 0);
        assert_eq!(got, *want, "EXIF {} maps (0,0) to {:?}", i + 1, got);
    }
}

#[test]
// TC-UNIT-RAW-001
fn exif_out_of_range_is_none() {
    assert!(Transform::from_exif(0).is_none());
    assert!(Transform::from_exif(9).is_none());
}

#[test]
// TC-UNIT-RAW-001
fn libraw_flip_maps_to_exif() {
    assert_eq!(flip_to_exif(0), Some(1));
    assert_eq!(flip_to_exif(3), Some(3));
    assert_eq!(flip_to_exif(5), Some(8));
    assert_eq!(flip_to_exif(6), Some(6));
    assert_eq!(flip_to_exif(4), None);
    assert_eq!(flip_to_exif(-1), None);
}
