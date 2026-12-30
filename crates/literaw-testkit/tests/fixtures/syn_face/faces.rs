//! SYN-FACE: mặt tất định chiếu từ `canonical_face_model.obj` (MediaPipe, Apache-2.0) cho SPEC-R05.
#![allow(clippy::cast_precision_loss, clippy::expect_used)]

use literaw_ai::face::regions as r;

const OBJ: &str =
    include_str!("../../../../../tools/gen-landmark-regions/data/canonical_face_model.obj");
/// Bán kính mống mắt người, cm (mô hình chuẩn không có 10 điểm mống mắt).
const IRIS_CM: f64 = 0.585;
/// Bề rộng mặt của mô hình chuẩn, cm.
const FACE_CM: f64 = 14.0;
const PX_PER_CM: f64 = 1500.0 / FACE_CM;

/// 478 điểm `[x, y, z]`, px, y hướng xuống, z nhỏ hơn = gần máy ảnh hơn; gốc ở giữa đầu.
pub type SynFace = Vec<[f64; 3]>;

/// `SplitMix64` (NFR-034).
struct Rng(u64);

impl Rng {
    /// Đều trên [−1, 1).
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

fn ids(s: &[u16]) -> impl Iterator<Item = usize> + Clone + '_ {
    s.iter().map(|&i| usize::from(i))
}

/// Mô hình chuẩn, cm, y hướng lên, z về phía máy ảnh.
fn model() -> Vec<[f64; 3]> {
    let mut v: Vec<[f64; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l.split_whitespace().map(|s| s.parse().expect("OBJ number"));
            std::array::from_fn(|_| n.next().expect("x y z"))
        })
        .collect();
    for eye in [r::EYE_RIGHT, r::EYE_LEFT] {
        let c: [f64; 3] =
            std::array::from_fn(|k| ids(eye).map(|i| v[i][k]).sum::<f64>() / eye.len() as f64);
        v.push(c);
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
            v.push([c[0] + dx * IRIS_CM, c[1] + dy * IRIS_CM, c[2]]);
        }
    }
    v
}

/// Mặt chuẩn chính diện, chiếu song song, quay `roll_deg` trên ảnh (dương = theo chiều kim đồng hồ).
pub fn canonical(roll_deg: f64) -> SynFace {
    let (s, c) = roll_deg.to_radians().sin_cos();
    model()
        .into_iter()
        .map(|[x, y, z]| [x * c + y * s, x * s - y * c, -z].map(|t| t * PX_PER_CM))
        .collect()
}

fn scale_about(v: &mut [[f64; 3]], idx: &(impl Iterator<Item = usize> + Clone), s: [f64; 2]) {
    let n = idx.clone().count() as f64;
    for k in 0..2 {
        let c = idx.clone().map(|i| v[i][k]).sum::<f64>() / n;
        for i in idx.clone() {
            v[i][k] = c + s[k] * (v[i][k] - c);
        }
    }
}

/// Biến thể `n`: tỉ lệ mặt/mắt/mũi/miệng, yaw ≤ `max_yaw_deg`, pitch ≤ 15°, roll ≤ 40°, phối cảnh
/// 40–140 cm; mặt lẻ thêm nhiễu landmark ≤ 0,15 % bề rộng mặt.
pub fn variant(n: u64, max_yaw_deg: f64) -> SynFace {
    let mut g = Rng(0x5205_0000 + n);
    let mut u = |amp: f64| g.next() * amp;
    let mut v = model();
    let (wide, taper, eye, nose, mouth) = (u(0.08), u(0.10), u(0.12), u(0.15), u(0.12));
    for (e, c) in [
        (r::EYE_RIGHT, r::IRIS_RIGHT_CENTER),
        (r::EYE_LEFT, r::IRIS_LEFT_CENTER),
    ] {
        let c = usize::from(c);
        scale_about(&mut v, &ids(e).chain(c..c + 5), [1.0 + eye; 2]);
    }
    scale_about(&mut v, &ids(r::NOSE).chain([4]), [1.0 + nose, 1.0]);
    scale_about(
        &mut v,
        &ids(r::LIPS_OUTER).chain(ids(r::LIPS_INNER)),
        [1.0 + mouth; 2],
    );
    let (roll, yaw, pitch) = (u(40.0), u(max_yaw_deg), u(15.0));
    let [(sr, cr), (sy, cy), (sp, cp)] = [roll, yaw, pitch].map(|d| d.to_radians().sin_cos());
    let cam = 90.0 + u(50.0);
    let jitter = if n % 2 == 1 { 0.0015 * FACE_CM } else { 0.0 };
    v.into_iter()
        .map(|[x, y, z]| {
            let x = x * (1.0 + wide) * (1.0 + taper * y / 9.0);
            let (y, z) = (y * cp + z * sp, -y * sp + z * cp);
            let (x, z) = (x * cy - z * sy, x * sy + z * cy);
            let (x, y) = (x * cr - y * sr, x * sr + y * cr);
            let s = cam / (cam - z);
            [x * s + u(jitter), -y * s + u(jitter), -z].map(|t| t * PX_PER_CM)
        })
        .collect()
}
