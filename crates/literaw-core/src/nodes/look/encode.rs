//! SPEC-P08 T-P08-06 — mã hóa/giải mã `input_space` cho LUT (REQ-P08-06/-07, plan §2.6).
//! CPU tham chiếu; phần vượt gamut (ρ), vượt kẹp (δ) và phần âm đi vòng nên LUT đồng nhất
//! trả lại đúng đầu vào. NaN/±Inf → 0.
use literaw_color::ColorError;
use literaw_color::curvespace::{self, Residual};
use literaw_color::drt::DrtV1;
use literaw_color::primaries::{Mat3, REC2020, SRGB, mat_inv, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;

/// Không gian mã hóa đầu vào của LUT (bản sao `LutInputSpace` của `literaw-io`; core không phụ thuộc io).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputSpace {
    DisplaySrgb,
    DisplayRec709G24,
    SceneLogLiteraw,
}

/// Phần đi vòng của một điểm ảnh: dùng lại ở [`Codec::decode`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bypass {
    Display {
        res: Residual,
        rho: [f32; 3],
    },
    /// `delta[c]` = δ (kênh > 0) hoặc `x_c` (kênh ≤ 0, `neg[c]`).
    Log {
        delta: [f32; 3],
        neg: [bool; 3],
    },
}

const MID: f64 = 0.1845;
const STOPS: f64 = 16.0;
const MIN_EV: f64 = -10.0;
const FLOOR: f64 = 1.0 / 1_048_576.0; // 2⁻²⁰

pub struct Codec {
    drt: DrtV1,
    to709: Mat3,
    to2020: Mat3,
}

fn finite(x: f32) -> f64 {
    if x.is_finite() { f64::from(x) } else { 0.0 }
}

/// OETF/EOTF mở rộng lẻ (khớp `curvespace`).
fn odd(t: Transfer, y: f64, enc: bool) -> f64 {
    let a = y.abs();
    (if enc { t.encode(a) } else { t.decode(a) }).copysign(y)
}

fn display_tf(space: InputSpace) -> Transfer {
    if space == InputSpace::DisplayRec709G24 {
        Transfer::Rec2020 // γ 2,4 thuần
    } else {
        Transfer::Srgb
    }
}

impl Codec {
    /// # Errors
    /// Ma trận primaries suy biến.
    pub fn new(drt: DrtV1) -> Result<Self, ColorError> {
        let to709 = mat_mul(&SRGB.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?);
        Ok(Self {
            drt,
            to709,
            to2020: mat_inv(&to709)?,
        })
    }

    /// Tuyến tính Rec.2020 `x` → `e ∈ [0,1]³` (đầu vào LUT) + phần đi vòng.
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub fn encode(&self, space: InputSpace, x: [f32; 3]) -> ([f32; 3], Bypass) {
        if space == InputSpace::SceneLogLiteraw {
            let mut e = [0.0f32; 3];
            let mut delta = [0.0f32; 3];
            let mut neg = [false; 3];
            for c in 0..3 {
                let v = finite(x[c]);
                neg[c] = v <= 0.0;
                if neg[c] {
                    delta[c] = v as f32;
                } else {
                    let l = (v.max(FLOOR) / MID).log2() - MIN_EV;
                    let ec = (l / STOPS).clamp(0.0, 1.0);
                    e[c] = ec as f32;
                    delta[c] = (l - STOPS * ec) as f32;
                }
            }
            return (e, Bypass::Log { delta, neg });
        }
        let t = display_tf(space);
        let (q, res) = curvespace::encode(&self.drt, x);
        let y = q.map(|q| odd(Transfer::Srgb, f64::from(q), false));
        let y7 = mat_vec(&self.to709, y);
        let yc = y7.map(|v| v.clamp(0.0, 1.0));
        let rho = [0, 1, 2].map(|i| (y7[i] - yc[i]) as f32);
        (yc.map(|v| t.encode(v) as f32), Bypass::Display { res, rho })
    }

    /// Đầu ra LUT `o` → tuyến tính Rec.2020.
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub fn decode(&self, space: InputSpace, o: [f32; 3], by: Bypass) -> [f32; 3] {
        match by {
            Bypass::Log { delta, neg } => [0, 1, 2].map(|c| {
                let o = finite(o[c]).clamp(0.0, 1.0);
                let d = f64::from(delta[c]);
                let x = if neg[c] {
                    MID * ((STOPS * o + MIN_EV).exp2() - MIN_EV.exp2()) + d
                } else {
                    MID * (STOPS * o + MIN_EV + d).exp2()
                };
                x as f32
            }),
            Bypass::Display { res, rho } => {
                let t = display_tf(space);
                let lin = [0, 1, 2].map(|c| t.decode(finite(o[c])) + f64::from(rho[c]));
                let y = mat_vec(&self.to2020, lin);
                let q = y.map(|v| odd(Transfer::Srgb, v, true) as f32);
                curvespace::decode(&self.drt, q, res).0
            }
        }
    }
}
