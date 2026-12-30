//! 30 mặt tất định từ `canonical_face_model`, mô hình dịch 9 slider và số đo bộ phận.
use crate::{P2, dist, regions as r, smoothstep};

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");
const NOSE_TIP: usize = 4;
const SUBNASALE: usize = 2;
/// Bán kính mống mắt người ≈ 0,585 cm (mô hình chuẩn không có 10 điểm mống mắt).
const IRIS_CM: f64 = 0.585;

pub const SLIDERS: [&str; 9] = [
    "eye_size",
    "eye_distance",
    "face_width",
    "jaw_vline",
    "chin",
    "nose_width",
    "nose_length",
    "mouth_size",
    "smile",
];
/// Trần tuyệt đối REQ-R05-04 (tỉ lệ đổi bộ phận tại t = ±1).
pub const CAPS: [f64; 9] = [0.15, 0.06, 0.10, 0.10, 0.09, 0.12, 0.06, 0.10, 0.04];

/// 478 landmark trong hệ mặt, đơn vị W.
pub struct Face {
    pub pts: Vec<P2>,
    /// H/W.
    pub h: f64,
    /// Độ.
    pub yaw: f64,
    /// Biên độ `face_width`, `jaw_vline`, `chin` so với contract (1 = contract).
    pub amp: [f64; 3],
}

/// `SplitMix64`.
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

fn us(s: &[u16]) -> impl Iterator<Item = usize> + Clone + '_ {
    s.iter().map(|&i| usize::from(i))
}

fn canonical() -> Vec<[f64; 3]> {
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
            std::array::from_fn(|k| us(eye).map(|i| v[i][k]).sum::<f64>() / eye.len() as f64);
        v.push(c);
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
            v.push([c[0] + dx * IRIS_CM, c[1] + dy * IRIS_CM, c[2]]);
        }
    }
    v
}

fn scale_about(v: &mut [[f64; 3]], idx: impl Iterator<Item = usize> + Clone, s: P2) {
    let n = idx.clone().count() as f64;
    let c: P2 = std::array::from_fn(|k| idx.clone().map(|i| v[i][k]).sum::<f64>() / n);
    for i in idx {
        for k in 0..2 {
            v[i][k] = c[k] + s[k] * (v[i][k] - c[k]);
        }
    }
}

/// Mặt 0 = mô hình chuẩn chính diện. Mặt khác: đổi tỉ lệ, yaw ≤ 30°, pitch ≤ 15°, roll ≤ 40°,
/// phối cảnh 40–140 cm; mặt lẻ thêm nhiễu landmark ≤ 0,15 % W.
pub fn faces() -> Vec<Face> {
    (0..30).map(face).collect()
}

fn face(n: u64) -> Face {
    let mut g = Rng(0x5205_0000 + n);
    let on = if n == 0 { 0.0 } else { 1.0 };
    let mut u = |amp: f64| g.next() * amp * on;
    let mut v = canonical();
    let (wide, taper, eye, nose, mouth) = (u(0.08), u(0.10), u(0.12), u(0.15), u(0.12));
    for (e, c) in [(r::EYE_RIGHT, 468), (r::EYE_LEFT, 473)] {
        scale_about(&mut v, us(e).chain(c..c + 5), [1.0 + eye; 2]);
    }
    scale_about(&mut v, us(r::NOSE).chain([NOSE_TIP]), [1.0 + nose, 1.0]);
    scale_about(
        &mut v,
        us(r::LIPS_OUTER).chain(us(r::LIPS_INNER)),
        [1.0 + mouth; 2],
    );
    let (roll, yaw, pitch) = (u(40.0), u(30.0), u(15.0));
    let [(sr, cr), (sy, cy), (sp, cp)] = [roll, yaw, pitch].map(|d: f64| d.to_radians().sin_cos());
    let cam = 90.0 + u(50.0);
    // 14 cm ≈ bề rộng mặt của mô hình chuẩn
    let jitter = if n % 2 == 1 { 0.0015 * 14.0 } else { 0.0 };
    let px: Vec<P2> = v
        .into_iter()
        .map(|[x, y, z]| {
            let x = x * (1.0 + wide) * (1.0 + taper * y / 9.0);
            let (y, z) = (y * cp + z * sp, -y * sp + z * cp);
            let (x, z) = (x * cy - z * sy, x * sy + z * cy);
            let (x, y) = (x * cr - y * sr, x * sr + y * cr);
            let s = cam / (cam - z);
            [x * s + u(jitter), -y * s + u(jitter)]
        })
        .collect();
    to_frame(&px, yaw)
}

fn mean(p: &[P2], idx: &[u16]) -> P2 {
    std::array::from_fn(|k| us(idx).map(|i| p[i][k]).sum::<f64>() / idx.len() as f64)
}

/// Hệ mặt `warp-math.md` §1.
fn to_frame(px: &[P2], yaw: f64) -> Face {
    let c = mean(px, r::FACE_OVAL);
    let (a, b) = (px[468], px[473]);
    let l = dist(a, b);
    let ex = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let mut ey = [-ex[1], ex[0]];
    if (px[152][0] - c[0]) * ey[0] + (px[152][1] - c[1]) * ey[1] < 0.0 {
        ey = ey.map(|t| -t);
    }
    let w = dist(px[454], px[234]);
    let pts = px
        .iter()
        .map(|p| {
            let d = [(p[0] - c[0]) / w, (p[1] - c[1]) / w];
            [d[0] * ex[0] + d[1] * ex[1], d[0] * ey[0] + d[1] * ey[1]]
        })
        .collect();
    Face {
        pts,
        h: dist(px[10], px[152]) / w,
        yaw,
        amp: [1.0; 3],
    }
}

/// Điểm điều khiển: `p` nguồn, `q = p + d` đích.
#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub p: P2,
    pub q: P2,
}

impl Face {
    /// Hệ số đề xuất (CHG-0093): chia theo chính độ rộng/độ dài được đo thay cho W và H.
    #[must_use]
    pub fn rescaled(mut self) -> Self {
        let chin = dist(self.pts[SUBNASALE], self.pts[self.chin_tip()]);
        self.amp = [
            self.width(&self.pts, 0.5),
            self.width(&self.pts, 0.8),
            CAPS[4] * chin / (0.03 * self.h),
        ];
        self
    }

    fn tau(&self, y: f64) -> f64 {
        let eye = f64::midpoint(self.pts[468][1], self.pts[473][1]);
        ((y - eye) / (self.pts[self.chin_tip()][1] - eye)).clamp(0.0, 1.0)
    }

    fn chin_tip(&self) -> usize {
        us(r::FACE_OVAL)
            .max_by(|&a, &b| self.pts[a][1].total_cmp(&self.pts[b][1]))
            .expect("oval")
    }

    /// Cạnh trên của dải cánh mũi.
    fn alar_top(&self) -> f64 {
        self.pts[NOSE_TIP][1] - 0.02 * self.h
    }

    /// `nose_alar_left/right` của `liquify-models.md` §2.
    fn alar(&self) -> [usize; 2] {
        let band = self.alar_top()..=self.pts[SUBNASALE][1] + 0.01 * self.h;
        [1.0, -1.0].map(|s| {
            us(r::NOSE)
                .filter(|&i| band.contains(&self.pts[i][1]))
                .max_by(|&a, &b| (s * self.pts[a][0]).total_cmp(&(s * self.pts[b][0])))
                .expect("alar")
        })
    }

    fn nose_len(p: &[P2]) -> f64 {
        let (a, b) = (mean(p, r::BROW_LEFT), mean(p, r::BROW_RIGHT));
        let mid = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
        dist(mid, p[NOSE_TIP])
    }

    /// `d_i(t)` cho một landmark, `liquify-models.md` §3.
    fn shift(&self, i: usize, t: &[f64; 9]) -> P2 {
        let id = i as u16;
        let p = self.pts[i];
        let mut d = [0.0; 2];
        for (set, centre, out) in [(r::EYE_LEFT, 473, 1.0), (r::EYE_RIGHT, 468, -1.0)] {
            if set.contains(&id) || (centre..centre + 5).contains(&i) {
                let c = self.pts[centre];
                let iod = dist(self.pts[468], self.pts[473]);
                d[0] += 0.15 * t[0] * (p[0] - c[0]) + 0.03 * t[1] * iod * out;
                d[1] += 0.15 * t[0] * (p[1] - c[1]);
            }
        }
        if r::FACE_OVAL.contains(&id) {
            let tau = self.tau(p[1]);
            let w = smoothstep(0.4, 0.75, tau) * (1.0 - smoothstep(0.92, 1.0, tau));
            let out = 0.05 * self.amp[0] * t[2] * (std::f64::consts::PI * tau).sin()
                - 0.05 * self.amp[1] * t[3] * w;
            d[0] += p[0].signum() * out;
            d[1] +=
                self.h * (0.03 * self.amp[2] * t[4] * smoothstep(0.85, 1.0, tau) - 0.01 * t[3] * w);
        }
        if r::NOSE.contains(&id) || i == NOSE_TIP {
            let band = self.alar_top();
            if i != NOSE_TIP {
                let top = us(r::NOSE).map(|k| self.pts[k][1]).fold(f64::MAX, f64::min);
                let v = ((p[1] - top) / (band - top)).clamp(0.0, 1.0);
                let axis = mean(&self.pts, r::NOSE)[0];
                d[0] += 0.12 * t[5] * (p[0] - axis) * (0.3 + 0.7 * v);
            }
            if p[1] > band {
                d[1] += 0.06 * t[6] * Self::nose_len(&self.pts);
            }
        }
        if r::LIPS_OUTER.contains(&id) || r::LIPS_INNER.contains(&id) {
            let (l, rt) = (self.pts[291], self.pts[61]);
            let mw = dist(l, rt);
            d[0] += 0.10 * t[7] * (p[0] - f64::midpoint(l[0], rt[0]));
            for (c, out) in [(l, 1.0), (rt, -1.0)] {
                let w = 1.0 - smoothstep(0.0, 0.25 * mw, dist(p, c));
                d[0] += 0.01 * t[8] * mw * w * out;
                d[1] -= 0.04 * t[8] * mw * w;
            }
        }
        d
    }

    /// Mọi landmark điều khiển (không bị chọn ⇒ d = 0) + 24 neo elip r = 0,95.
    pub fn controls(&self, t: &[f64; 9]) -> Vec<Control> {
        let sets = [
            r::FACE_OVAL,
            r::EYE_LEFT,
            r::EYE_RIGHT,
            r::BROW_LEFT,
            r::BROW_RIGHT,
            r::NOSE,
            r::LIPS_OUTER,
            r::LIPS_INNER,
        ];
        let mut ids: Vec<usize> = sets.into_iter().flat_map(us).chain(468..478).collect();
        ids.push(NOSE_TIP);
        ids.sort_unstable();
        ids.dedup();
        let landmarks = ids.into_iter().map(|i| {
            let (p, d) = (self.pts[i], self.shift(i, t));
            let q = [p[0] + d[0], p[1] + d[1]];
            Control { p, q }
        });
        let ring = (0..24).map(|k| {
            let (s, c) = (f64::from(k) * std::f64::consts::TAU / 24.0).sin_cos();
            let p = [0.95 * 1.1 * c, 0.95 * 0.9 * self.h * s];
            Control { p, q: p }
        });
        landmarks.chain(ring).collect()
    }

    /// Landmark đích theo đúng mô hình dịch (warp nội suy chính xác).
    pub fn ideal(&self, t: &[f64; 9]) -> Vec<P2> {
        (0..self.pts.len())
            .map(|i| {
                let d = self.shift(i, t);
                [self.pts[i][0] + d[0], self.pts[i][1] + d[1]]
            })
            .collect()
    }

    /// Trung điểm hai neo kề nhau trên cung trán và hai mày (nơi "gợn giữa neo" lộ ra).
    pub fn anchor_midpoints(&self) -> Vec<P2> {
        let mut out = Vec::new();
        for ring in [r::FACE_OVAL, r::BROW_LEFT, r::BROW_RIGHT] {
            for (k, &a) in ring.iter().enumerate() {
                let b = self.pts[usize::from(ring[(k + 1) % ring.len()])];
                let a = self.pts[usize::from(a)];
                // viền dưới tầm mắt bị slider dịch nên không phải neo
                if ring.len() != r::FACE_OVAL.len() || self.tau(a[1].max(b[1])) == 0.0 {
                    out.push([f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])]);
                }
            }
        }
        out
    }

    /// Tỉ lệ đổi 9 bộ phận (có dấu) của landmark `q` so với mặt gốc.
    pub fn parts(&self, q: &[P2]) -> [f64; 9] {
        let ratio = |f: &dyn Fn(&[P2]) -> f64| f(q) / f(&self.pts) - 1.0;
        let gap = |a: usize, b: usize| ratio(&|p| dist(p[a], p[b]));
        let [al, ar] = self.alar();
        let mw = dist(self.pts[61], self.pts[291]);
        let lift = |i: usize| (self.pts[i][1] - q[i][1]) / mw;
        [
            f64::midpoint(gap(33, 133), gap(362, 263)),
            gap(468, 473),
            ratio(&|p| self.width(p, 0.5)),
            ratio(&|p| self.width(p, 0.8)),
            gap(SUBNASALE, self.chin_tip()),
            gap(al, ar),
            ratio(&Self::nose_len),
            gap(61, 291),
            f64::midpoint(lift(61), lift(291)),
        ]
    }

    /// Độ rộng viền mặt tại τ: nội suy giữa hai điểm viền kẹp τ trên mặt gốc (điểm vật chất).
    fn width(&self, p: &[P2], tau: f64) -> f64 {
        let n = r::FACE_OVAL.len();
        let mut ends = [0.0; 2];
        for k in 0..n {
            let a = usize::from(r::FACE_OVAL[k]);
            let b = usize::from(r::FACE_OVAL[(k + 1) % n]);
            let (ta, tb) = (self.tau(self.pts[a][1]), self.tau(self.pts[b][1]));
            if (ta - tau) * (tb - tau) <= 0.0 && ta != tb {
                let s = (tau - ta) / (tb - ta);
                ends[usize::from(self.pts[a][0] > 0.0)] = p[a][0] + s * (p[b][0] - p[a][0]);
            }
        }
        ends[1] - ends[0]
    }
}
