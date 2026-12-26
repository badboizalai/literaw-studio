//! Dữ liệu phổ cho SYN-CC (SPEC-P04 plan §3.11, Q-P04-12):
//! - CIE 1931 2° CMF (ISO 11664-1, 380–730 nm bước 10 nm, 36 điểm).
//! - CIE Illuminant D65 (ISO 11664-2) và CIE Standard Illuminant A (công thức Planck 2856 K).
//! - 24 đường cong phản xạ phổ mượt, hợp lệ vật lý (`R(λ) ∈ [0.02, 0.95]`) do dự án tự sinh cho
//!   bảng ColorChecker 24 ô (18 ô màu + 6 ô xám trung tính; không sao chép bảng độc quyền).

use literaw_color::primaries::Vec3;

/// Số bước sóng (380..=730 nm, bước 10 nm).
pub const N_BANDS: usize = 36;

/// Lưới bước sóng (nm): 380, 390, ..., 730.
pub const WAVELENGTHS_NM: [f64; N_BANDS] = [
    380.0, 390.0, 400.0, 410.0, 420.0, 430.0, 440.0, 450.0, 460.0, 470.0, 480.0, 490.0, 500.0,
    510.0, 520.0, 530.0, 540.0, 550.0, 560.0, 570.0, 580.0, 590.0, 600.0, 610.0, 620.0, 630.0,
    640.0, 650.0, 660.0, 670.0, 680.0, 690.0, 700.0, 710.0, 720.0, 730.0,
];

/// CIE 1931 2° Standard Observer CMF `(x̄, ȳ, z̄)` tại 380–730 nm bước 10 nm (ISO 11664-1).
#[rustfmt::skip]
#[allow(clippy::unreadable_literal)]
pub const CIE_1931_2DEG: [[f64; 3]; N_BANDS] = [
    [0.001368, 0.000039, 0.006450], // 380
    [0.004243, 0.000120, 0.020050], // 390
    [0.014310, 0.000396, 0.067850], // 400
    [0.043510, 0.001210, 0.207400], // 410
    [0.134380, 0.004000, 0.645600], // 420
    [0.283900, 0.011600, 1.385600], // 430
    [0.348280, 0.023000, 1.747060], // 440
    [0.336200, 0.038000, 1.772110], // 450
    [0.290800, 0.060000, 1.669200], // 460
    [0.195360, 0.090980, 1.287640], // 470
    [0.095640, 0.139020, 0.812950], // 480
    [0.032010, 0.208020, 0.465180], // 490
    [0.004900, 0.323000, 0.272000], // 500
    [0.009300, 0.503000, 0.158200], // 510
    [0.063270, 0.710000, 0.078250], // 520
    [0.165500, 0.862000, 0.042160], // 530
    [0.290400, 0.954000, 0.020300], // 540
    [0.433450, 0.994950, 0.008750], // 550
    [0.594500, 0.995000, 0.003900], // 560
    [0.762100, 0.952000, 0.002100], // 570
    [0.916300, 0.870000, 0.001650], // 580
    [1.026300, 0.757000, 0.001100], // 590
    [1.062200, 0.631000, 0.000800], // 600
    [1.002600, 0.503000, 0.000340], // 610
    [0.854450, 0.381000, 0.000190], // 620
    [0.642400, 0.265000, 0.000050], // 630
    [0.447900, 0.175000, 0.000020], // 640
    [0.283500, 0.107000, 0.000000], // 650
    [0.164900, 0.061000, 0.000000], // 660
    [0.087400, 0.032000, 0.000000], // 670
    [0.046770, 0.017000, 0.000000], // 680
    [0.022700, 0.008210, 0.000000], // 690
    [0.011359, 0.004102, 0.000000], // 700
    [0.005790, 0.002091, 0.000000], // 710
    [0.002899, 0.001047, 0.000000], // 720
    [0.001440, 0.000520, 0.000000], // 730
];

/// CIE Standard Illuminant D65 SPD tại 380–730 nm bước 10 nm (ISO 11664-2).
#[rustfmt::skip]
pub const ILLUM_D65: [f64; N_BANDS] = [
    49.9755, 54.6482, 82.7549, 91.4860, 93.4318, 86.6823, 104.8650, 117.0080, 117.8120, 114.8610,
    115.9230, 108.8110, 109.3540, 107.8020, 104.7900, 107.6890, 104.4050, 104.0460, 100.0000,
    96.3342, 95.7880, 88.6856, 90.0062, 89.5991, 87.6987, 83.2886, 83.6992, 80.0268, 80.2146,
    82.2778, 78.2842, 69.7213, 71.6091, 74.3490, 61.6040, 69.8856,
];

/// Nguồn sáng chuẩn cho SYN-CC (plan §3.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IlluminantKind {
    D65,
    StdA,
}

impl IlluminantKind {
    pub const ALL: [Self; 2] = [Self::D65, Self::StdA];

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::D65 => "d65",
            Self::StdA => "stda",
        }
    }

    /// Nhiệt độ màu chuẩn (K) theo EXIF LightSource (plan §3.3).
    #[must_use]
    pub const fn cct_k(self) -> f64 {
        match self {
            Self::D65 => 6504.0,
            Self::StdA => 2856.0,
        }
    }

    /// Mã EXIF `LightSource` tương ứng.
    #[must_use]
    pub const fn exif_light_source(self) -> u16 {
        match self {
            Self::D65 => 21,
            Self::StdA => 17,
        }
    }

    /// Phân bố phổ tương đối `S(λ)` trên 380–730 nm.
    #[must_use]
    pub fn spd(self) -> [f64; N_BANDS] {
        match self {
            Self::D65 => ILLUM_D65,
            Self::StdA => planck_spd(2856.0),
        }
    }

    /// Điểm trắng CIE XYZ chuẩn hóa `Y_w = 1`.
    #[must_use]
    pub fn white_xyz(self) -> Vec3 {
        let s = self.spd();
        let flat = [1.0; N_BANDS];
        reflectance_to_xyz(&flat, &s)
    }
}

/// Phân bố phổ Planck chuẩn CIE (`c2 = 1.4388e-2 m·K`), chuẩn hóa `100.0` tại 560 nm.
#[must_use]
pub fn planck_spd(temp_k: f64) -> [f64; N_BANDS] {
    const C2: f64 = 1.4388e-2;
    let raw = |nm: f64| {
        let l = nm * 1e-9;
        1.0 / (l.powi(5) * ((C2 / (l * temp_k)).exp() - 1.0))
    };
    let ref_560 = raw(560.0);
    std::array::from_fn(|i| 100.0 * raw(WAVELENGTHS_NM[i]) / ref_560)
}

/// Tích phân phổ `R(λ) · S(λ) · CMF(λ)` chuẩn hóa sao cho phản xạ phẳng `R ≡ 1` có `Y = 1`.
#[must_use]
pub fn reflectance_to_xyz(reflectance: &[f64; N_BANDS], spd: &[f64; N_BANDS]) -> Vec3 {
    let mut y_white = 0.0;
    let mut xyz = [0.0; 3];
    for i in 0..N_BANDS {
        let w = spd[i];
        y_white += w * CIE_1931_2DEG[i][1];
        let rs = reflectance[i] * w;
        for c in 0..3 {
            xyz[c] += rs * CIE_1931_2DEG[i][c];
        }
    }
    xyz.map(|v| v / y_white)
}

/// Mô tả một ô trong bảng ColorChecker 24 ô tổng hợp.
#[derive(Debug, Clone)]
pub struct PatchSpec {
    /// Chỉ số 1-based (1..=24).
    pub index: usize,
    pub name: &'static str,
    pub reflectance: [f64; N_BANDS],
}

fn gauss(nm: f64, mu: f64, sigma: f64) -> f64 {
    let d = (nm - mu) / sigma;
    (-0.5 * d * d).exp()
}

fn sigmoid(nm: f64, center: f64, width: f64) -> f64 {
    1.0 / (1.0 + (-(nm - center) / width).exp())
}

/// Tạo đường cong phản xạ phổ mượt bằng hàm tổng hợp, kẹp trong `[0.015, 0.95]`.
fn curve(f: impl Fn(f64) -> f64) -> [f64; N_BANDS] {
    std::array::from_fn(|i| f(WAVELENGTHS_NM[i]).clamp(0.015, 0.95))
}

/// 24 ô ColorChecker tổng hợp (dự án tự sinh theo đặc tính vật lý mượt — 18 ô màu + 6 ô xám).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn colorchecker_24() -> [PatchSpec; 24] {
    [
        // Hàng 1: tông tự nhiên (mô phỏng phổ da có hấp thụ nhẹ quanh 555 nm và tăng ở đỏ > 590 nm)
        PatchSpec {
            index: 1,
            name: "dark_skin",
            reflectance: curve(|l| {
                0.045 + 0.165 * sigmoid(l, 592.0, 34.0) - 0.008 * gauss(l, 555.0, 28.0)
            }),
        },
        PatchSpec {
            index: 2,
            name: "light_skin",
            reflectance: curve(|l| {
                0.18 + 0.45 * sigmoid(l, 588.0, 34.0) - 0.03 * gauss(l, 555.0, 28.0)
            }),
        },
        PatchSpec {
            index: 3,
            name: "blue_sky",
            reflectance: curve(|l| {
                0.08 + 0.29 * gauss(l, 465.0, 55.0) + 0.05 * gauss(l, 535.0, 45.0)
            }),
        },
        PatchSpec {
            index: 4,
            name: "foliage",
            reflectance: curve(|l| {
                0.055 + 0.13 * gauss(l, 545.0, 42.0) + 0.03 * sigmoid(l, 680.0, 25.0)
            }),
        },
        PatchSpec {
            index: 5,
            name: "blue_flower",
            reflectance: curve(|l| {
                0.12 + 0.32 * gauss(l, 450.0, 48.0) + 0.14 * sigmoid(l, 635.0, 35.0)
            }),
        },
        PatchSpec {
            index: 6,
            name: "bluish_green",
            reflectance: curve(|l| {
                0.14 + 0.42 * gauss(l, 510.0, 58.0) + 0.05 * gauss(l, 450.0, 40.0)
            }),
        },
        // Hàng 2: màu trung gian (phản xạ sơn mờ Munsell thực tế, không bão hòa kiểu laser)
        PatchSpec {
            index: 7,
            name: "orange",
            reflectance: curve(|l| 0.09 + 0.52 * sigmoid(l, 585.0, 32.0)),
        },
        PatchSpec {
            index: 8,
            name: "purplish_blue",
            reflectance: curve(|l| {
                0.08 + 0.28 * gauss(l, 455.0, 46.0) + 0.07 * sigmoid(l, 670.0, 32.0)
            }),
        },
        PatchSpec {
            index: 9,
            name: "moderate_red",
            reflectance: curve(|l| {
                0.10 + 0.42 * sigmoid(l, 608.0, 30.0) + 0.04 * gauss(l, 445.0, 42.0)
            }),
        },
        PatchSpec {
            index: 10,
            name: "purple",
            reflectance: curve(|l| {
                0.055 + 0.12 * gauss(l, 440.0, 46.0) + 0.12 * sigmoid(l, 645.0, 34.0)
            }),
        },
        PatchSpec {
            index: 11,
            name: "yellow_green",
            reflectance: curve(|l| {
                0.12 + 0.42 * gauss(l, 555.0, 54.0) + 0.12 * sigmoid(l, 610.0, 36.0)
            }),
        },
        PatchSpec {
            index: 12,
            name: "orange_yellow",
            reflectance: curve(|l| 0.11 + 0.56 * sigmoid(l, 558.0, 34.0)),
        },
        // Hàng 3: RGB + YMC
        PatchSpec {
            index: 13,
            name: "blue",
            reflectance: curve(|l| 0.065 + 0.24 * gauss(l, 455.0, 44.0)),
        },
        PatchSpec {
            index: 14,
            name: "green",
            reflectance: curve(|l| 0.07 + 0.26 * gauss(l, 535.0, 46.0)),
        },
        PatchSpec {
            index: 15,
            name: "red",
            reflectance: curve(|l| 0.075 + 0.44 * sigmoid(l, 618.0, 28.0)),
        },
        PatchSpec {
            index: 16,
            name: "yellow",
            reflectance: curve(|l| 0.13 + 0.62 * sigmoid(l, 538.0, 28.0)),
        },
        PatchSpec {
            index: 17,
            name: "magenta",
            reflectance: curve(|l| {
                0.10 + 0.22 * gauss(l, 448.0, 48.0) + 0.38 * sigmoid(l, 618.0, 30.0)
            }),
        },
        PatchSpec {
            index: 18,
            name: "cyan",
            reflectance: curve(|l| 0.08 + 0.30 * gauss(l, 488.0, 52.0)),
        },
        // Hàng 4: thang xám 19–24 (phẳng phổ)
        PatchSpec {
            index: 19,
            name: "white_9_5",
            reflectance: [0.900; N_BANDS],
        },
        PatchSpec {
            index: 20,
            name: "neutral_8",
            reflectance: [0.591; N_BANDS],
        },
        PatchSpec {
            index: 21,
            name: "neutral_6_5",
            reflectance: [0.362; N_BANDS],
        },
        PatchSpec {
            index: 22,
            name: "neutral_5",
            reflectance: [0.198; N_BANDS],
        },
        PatchSpec {
            index: 23,
            name: "neutral_3_5",
            reflectance: [0.090; N_BANDS],
        },
        PatchSpec {
            index: 24,
            name: "black_2",
            reflectance: [0.031; N_BANDS],
        },
    ]
}
