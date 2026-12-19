#![allow(clippy::many_single_char_names)] // ma trận/tọa độ ngắn có chủ đích
//! SPEC-P10 D4 `Orientation` — EXIF 1–8, rotate, flip, nhóm (TC-UNIT-GEO-001).
use literaw_core::geom::Orientation;

const ID: Orientation = Orientation {
    m: [[1, 0], [0, 1]],
};

/// Mọi phần tử D4 (8 EXIF) — đủ để kiểm tra luật nhóm.
fn all_exif() -> Vec<Orientation> {
    (1..=8).map(Orientation::from_exif).collect()
}

/// Ánh xạ một điểm ảnh (x,y) của ảnh W×H qua ma trận `m` trên tọa độ tâm
/// (2x+1-W) ⇒ số nguyên lẻ đối xứng. Trả về (x', y', W', H').
fn step(m: [[i8; 2]; 2], w: i64, h: i64, x: i64, y: i64) -> (i64, i64, i64, i64) {
    let px = 2 * x + 1 - w;
    let py = 2 * y + 1 - h;
    let qx = i64::from(m[0][0]) * px + i64::from(m[0][1]) * py;
    let qy = i64::from(m[1][0]) * px + i64::from(m[1][1]) * py;
    let (w2, h2) = if m[0][0] == 0 { (h, w) } else { (w, h) };
    ((qx + w2 - 1) / 2, (qy + h2 - 1) / 2, w2, h2)
}

/// TC-UNIT-GEO-001: góc (0,0) của ảnh lưu trữ 3×2 đến đúng góc hiển thị theo bảng EXIF.
/// Bảng (phải?, dưới?): 1 TL, 2 TR, 3 BR, 4 BL, 5 TL, 6 TR, 7 BR, 8 BL.
#[test]
fn tc_unit_geo_001_exif_corner_table() {
    let table = [
        (false, false),
        (true, false),
        (true, true),
        (false, true),
        (false, false),
        (true, false),
        (true, true),
        (false, true),
    ];
    for (e, (right, bottom)) in (1u8..=8).zip(table) {
        let (x, y, w, h) = step(Orientation::from_exif(e).m, 3, 2, 0, 0);
        assert_eq!(x == w - 1, right, "EXIF {e}: cạnh phải");
        assert_eq!(y == h - 1, bottom, "EXIF {e}: cạnh dưới");
    }
}

/// TC-UNIT-GEO-001: 8 EXIF × 4 rotate × 2 flip = 64 tổ hợp; Ω = F^f ∘ R^r ∘ E
/// phải cho đúng ánh xạ pixel của việc áp E, rồi R, rồi F lần lượt.
#[test]
fn tc_unit_geo_001_64_combinations_match_sequential_pixels() {
    let (w, h) = (3i64, 2i64);
    let mut cases = 0;
    for e in 1u8..=8 {
        for r in 0u8..4 {
            for flip in [false, true] {
                let mut omega = Orientation::from_exif(e);
                omega = Orientation::rotate_cw(r).compose(omega);
                if flip {
                    omega = Orientation::flip_h().compose(omega);
                }
                for y in 0..h {
                    for x in 0..w {
                        let (mut sx, mut sy, mut sw, mut sh) = (x, y, w, h);
                        let mut seq = vec![Orientation::from_exif(e), Orientation::rotate_cw(r)];
                        if flip {
                            seq.push(Orientation::flip_h());
                        }
                        for o in seq {
                            (sx, sy, sw, sh) = step(o.m, sw, sh, sx, sy);
                        }
                        let got = step(omega.m, w, h, x, y);
                        assert_eq!(
                            got,
                            (sx, sy, sw, sh),
                            "e={e} r={r} flip={flip} px=({x},{y})"
                        );
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 64);
}

/// TC-UNIT-GEO-001: tính chất nhóm — đơn vị, đóng, kết hợp, nghịch đảo, định thức, hoán vị trục.
#[test]
fn tc_unit_geo_001_group_laws() {
    let g = all_exif();
    assert_eq!(Orientation::from_exif(1), ID);
    assert_eq!(Orientation::from_exif(0), ID, "ngoài 1..=8 ⇒ 1");
    assert_eq!(Orientation::from_exif(9), ID, "ngoài 1..=8 ⇒ 1");
    for a in &g {
        assert_eq!(a.compose(ID), *a);
        assert_eq!(ID.compose(*a), *a);
        assert_eq!(a.compose(a.inverse()), ID);
        assert_eq!(a.inverse().compose(*a), ID);
        assert!(g.contains(&a.inverse()));
        for b in &g {
            assert!(g.contains(&a.compose(*b)), "không đóng");
            for c in &g {
                assert_eq!(a.compose(*b).compose(*c), a.compose(b.compose(*c)));
            }
        }
    }
    for e in 1u8..=8 {
        let o = Orientation::from_exif(e);
        let expect_det = if matches!(e, 1 | 3 | 6 | 8) { 1 } else { -1 };
        assert_eq!(o.det(), expect_det, "det EXIF {e}");
        assert_eq!(o.swaps_axes(), e >= 5, "swaps_axes EXIF {e}");
    }
    assert_eq!(Orientation::rotate_cw(4), ID);
    assert_eq!(Orientation::rotate_cw(1), Orientation::from_exif(6));
    assert_eq!(Orientation::flip_h().compose(Orientation::flip_h()), ID);
}
