// TC-UNIT-FACE-006: bất biến vùng landmark (contracts/landmark-regions.md §3) trên canonical face model.
use literaw_ai::face::regions as r;

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");

type P = [f32; 2];

/// Toạ độ ảnh chính diện: x giữ nguyên, y hướng xuống.
fn canonical() -> Vec<P> {
    let v: Vec<P> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l.split_whitespace().map(|s| s.parse().unwrap_or(f32::NAN));
            let x = n.next().unwrap_or(f32::NAN);
            [x, -n.next().unwrap_or(f32::NAN)]
        })
        .collect();
    assert_eq!(v.len(), 468);
    v
}

fn pts(v: &[P], idx: &[u16]) -> Vec<P> {
    idx.iter().map(|&i| v[usize::from(i)]).collect()
}

fn cross(a: P, b: P, c: P) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn segments_cross(a: P, b: P, c: P, d: P) -> bool {
    cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0
}

fn edges(p: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()]))
}

fn simple(p: &[P]) -> bool {
    p.len() >= 3 && edges(p).all(|(a, b)| edges(p).all(|(c, d)| !segments_cross(a, b, c, d)))
}

fn contains(poly: &[P], q: P) -> bool {
    edges(poly)
        .filter(|(a, b)| {
            (a[1] > q[1]) != (b[1] > q[1])
                && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        })
        .count()
        % 2
        == 1
}

fn inside(inner: &[P], outer: &[P]) -> bool {
    inner.iter().all(|&q| contains(outer, q))
        && edges(inner).all(|(a, b)| edges(outer).all(|(c, d)| !segments_cross(a, b, c, d)))
}

fn face_w(v: &[P]) -> f32 {
    v[usize::from(r::CHEEK_LEFT)][0] - v[usize::from(r::CHEEK_RIGHT)][0]
}

#[test]
fn polygons_are_simple_and_index_in_range() {
    let v = canonical();
    for (name, idx) in r::POLYGONS {
        assert!(simple(&pts(&v, idx)), "{name} tự cắt");
        let mut s = idx.to_vec();
        s.sort_unstable();
        s.dedup();
        assert_eq!(s.len(), idx.len(), "{name} lặp đỉnh");
    }
}

#[test]
fn containment() {
    let v = canonical();
    let oval = pts(&v, r::FACE_OVAL);
    for eye in [r::EYE_LEFT, r::EYE_RIGHT] {
        assert!(inside(&pts(&v, eye), &oval));
    }
    assert!(inside(&pts(&v, r::LIPS_INNER), &pts(&v, r::LIPS_OUTER)));
    let (up, low) = (pts(&v, r::LIP_UPPER), pts(&v, r::LIP_LOWER));
    for (a, b) in [(&up, &low), (&low, &up)] {
        assert!(edges(a).all(|(p, q)| edges(b).all(|(c, d)| !segments_cross(p, q, c, d))));
    }
    let shared = |i: &u16| r::LIP_LOWER.contains(i);
    for &i in r::LIP_UPPER.iter().filter(|i| !shared(i)) {
        assert!(!contains(&low, v[usize::from(i)]));
    }
}

#[test]
fn left_right_follow_subject_and_mirror() {
    let v = canonical();
    let tol = 0.01 * face_w(&v);
    assert!(tol > 0.0);
    let pairs: [(&[u16], &[u16]); 6] = [
        (r::EYE_LEFT, r::EYE_RIGHT),
        (r::BROW_LEFT, r::BROW_RIGHT),
        (r::UNDER_EYE_LID_LEFT, r::UNDER_EYE_LID_RIGHT),
        (r::NOSTRIL_LEFT, r::NOSTRIL_RIGHT),
        (r::SKIN_PATCH_LEFT, r::SKIN_PATCH_RIGHT),
        (
            &[r::CHEEK_LEFT, r::EYE_CORNER_OUTER_LEFT],
            &[r::CHEEK_RIGHT, r::EYE_CORNER_OUTER_RIGHT],
        ),
    ];
    for (left, right) in pairs {
        assert_eq!(left.len(), right.len());
        // Chủ thể nhìn thẳng máy ảnh: bên trái của họ nằm bên phải ảnh (x > 0).
        assert!(pts(&v, left).iter().all(|p| p[0] > 0.0));
        for p in pts(&v, right) {
            assert!(p[0] < 0.0);
            assert!(
                pts(&v, left)
                    .iter()
                    .any(|q| (q[0] + p[0]).hypot(q[1] - p[1]) < tol),
                "không đối xứng {p:?}"
            );
        }
    }
}

#[test]
fn iris_and_nme_sets() {
    for (c, ring) in [
        (r::IRIS_LEFT_CENTER, r::IRIS_LEFT_RING),
        (r::IRIS_RIGHT_CENTER, r::IRIS_RIGHT_RING),
    ] {
        assert_eq!(ring.len(), 4);
        assert!(ring.iter().all(|&i| i > c && i <= c + 4 && i < 478));
    }
    assert_eq!(
        (r::NME34.len(), r::NME_EYE.len(), r::NME_LIPS.len()),
        (34, 8, 6)
    );
    let all: Vec<u16> = r::NME34.iter().map(|&(_, i)| i).collect();
    let mut uniq = all.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), 34);
    assert!(
        r::NME_EYE
            .iter()
            .chain(r::NME_LIPS)
            .all(|i| all.contains(i))
    );
}

#[test]
fn skin_patches_stay_inside_oval_with_margin() {
    let v = canonical();
    let oval = pts(&v, r::FACE_OVAL);
    let margin = 0.1 * face_w(&v);
    for patch in [
        r::SKIN_PATCH_LEFT,
        r::SKIN_PATCH_RIGHT,
        r::SKIN_PATCH_FOREHEAD,
    ] {
        for p in pts(&v, patch) {
            assert!(contains(&oval, p));
            for (a, b) in edges(&oval) {
                let ab = [b[0] - a[0], b[1] - a[1]];
                let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1])
                    / (ab[0] * ab[0] + ab[1] * ab[1]))
                    .clamp(0.0, 1.0);
                let d = (p[0] - a[0] - t * ab[0]).hypot(p[1] - a[1] - t * ab[1]);
                assert!(d >= margin, "mẫu da sát viền: {d} < {margin}");
            }
        }
    }
}

#[test]
fn under_eye_band_drops_below_lid_along_face_down_axis() {
    let mut v = canonical();
    v.resize(478, [0.0, 0.0]);
    v[usize::from(r::IRIS_RIGHT_CENTER)] = [-3.0, -2.6];
    v[usize::from(r::IRIS_LEFT_CENTER)] = [3.0, -2.6];
    let n = r::UNDER_EYE_LID_LEFT.len();
    let band = r::under_eye(&v, r::UNDER_EYE_LID_LEFT);
    assert_eq!(band.len(), 2 * n);
    assert!(simple(&band));
    // IOD = 6 → dịch 1,5 theo +y.
    assert!((band[2 * n - 1][1] - band[0][1] - 1.5).abs() < 1e-5);
    assert!((band[2 * n - 1][0] - band[0][0]).abs() < 1e-5);
}
