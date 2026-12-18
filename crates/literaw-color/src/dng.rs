//! DNG camera colour model: mired interpolation, neutral ↔ xy, and `cam_to_work`
//! (SPEC-P04 REQ-P04-04..07, plan §3.3).
//!
//! Follows the Adobe DNG Specification (1.6/1.7) "Mapping Camera Color Space to CIE XYZ Space"
//! with `AnalogBalance = CameraCalibration = I` (Q-P04-09).

use crate::ColorError;
use crate::cat::bradford;
use crate::cct::cct_duv_from_xy;
use crate::primaries::{
    D50_XY, D65_XY, Mat3, REC2020, Vec3, Xy, mat_inv, mat_mul, mat_vec, xyz_to_xy,
};

/// ICC / DNG Profile Connection Space D50 white point (plan §3.1, §3.3).
pub const D50_PCS_XYZ: Vec3 = [0.9642, 1.0, 0.8249];
/// Default correlated colour temperature (K) for D65 (EXIF LightSource 21, plan §3.3).
pub const D65_CCT: f64 = 6504.0;
/// Maximum fixed-point iterations for [`CameraColorModel::xy_for_neutral`] (REQ-P04-05).
pub const MAX_NEUTRAL_ITERS: usize = 30;
/// Euclidean chromaticity convergence tolerance `|Δxy|` (REQ-P04-05).
pub const NEUTRAL_TOL: f64 = 1e-7;

const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn lerp_mat(a: &Mat3, b: &Mat3, g: f64) -> Mat3 {
    let w = 1.0 - g;
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| g * a[i][j] + w * b[i][j]))
}

fn scale_mat(m: &Mat3, s: f64) -> Mat3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| m[i][j] * s))
}

fn is_valid_cct(t: f64) -> bool {
    t.is_finite() && t > 0.0
}

fn finite_xy_to_xyz(xy: Xy) -> Result<Vec3, ColorError> {
    if !xy.x.is_finite() || !xy.y.is_finite() {
        return Err(ColorError::InvalidChromaticity);
    }
    xy.to_xyz()
}

fn normalise_green(v: Vec3) -> Result<Vec3, ColorError> {
    if !v.iter().all(|c| c.is_finite()) || v[1] == 0.0 {
        return Err(ColorError::InvalidChromaticity);
    }
    Ok([v[0] / v[1], 1.0, v[2] / v[1]])
}

/// Map an EXIF `LightSource` tag value to its calibration CCT in Kelvin (plan §3.3).
///
/// Returns `None` for unknown (`0`), other (`255`), or unrecognised codes.
pub const fn illuminant_cct(light_source: u16) -> Option<f64> {
    match light_source {
        1 | 4 | 9 => Some(5500.0), // Daylight / Flash / Fine weather
        2 => Some(4200.0),         // Fluorescent
        3 => Some(2850.0),         // Tungsten (incandescent)
        10 => Some(6500.0),        // Cloudy weather
        11 => Some(7500.0),        // Shade
        12 => Some(6430.0),        // Daylight fluorescent (CIE F1)
        13 => Some(5000.0),        // Day white fluorescent (CIE F8)
        14 => Some(4230.0),        // Cool white fluorescent (CIE F2)
        15 => Some(3450.0),        // White fluorescent (CIE F3)
        16 => Some(2940.0),        // Warm white fluorescent (CIE F4)
        17 => Some(2856.0),        // Standard light A
        18 => Some(4874.0),        // Standard light B
        19 => Some(6774.0),        // Standard light C
        20 => Some(5503.0),        // D55
        21 => Some(D65_CCT),       // D65
        22 => Some(7504.0),        // D75
        23 => Some(5003.0),        // D50
        24 => Some(3200.0),        // ISO studio tungsten
        _ => None,
    }
}

/// Linear interpolation weight `g ∈ [0, 1]` in mired space for `T` between `t1` and `t2`
/// (REQ-P04-04): `g = clamp((1/T − 1/t2) / (1/t1 − 1/t2), 0, 1)`.
///
/// Returns `1.0` when `t == t1` and `0.0` when `t == t2`, clamping outside `[t1, t2]`.
pub fn mired_weight(t_k: f64, t1: f64, t2: f64) -> f64 {
    if !is_valid_cct(t1) || !is_valid_cct(t2) {
        return 1.0;
    }
    let denom = (1.0 / t1) - (1.0 / t2);
    if denom.abs() < 1e-12 {
        return 1.0;
    }
    if t_k.is_nan() {
        return 0.5;
    }
    if t_k <= 0.0 {
        return if t1 < t2 { 1.0 } else { 0.0 };
    }
    if t_k.is_infinite() {
        return if t1 < t2 { 0.0 } else { 1.0 };
    }
    (((1.0 / t_k) - (1.0 / t2)) / denom).clamp(0.0, 1.0)
}

/// DNG / DCP camera matrices for 1 or 2 calibration illuminants.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DngMatrices {
    /// `ColorMatrix1/2`: CIE XYZ → camera native.
    pub cm: [Option<Mat3>; 2],
    /// Optional `ForwardMatrix1/2`: white-balanced camera → CIE XYZ D50 PCS.
    pub fm: [Option<Mat3>; 2],
    /// Calibration illuminant CCTs in Kelvin (from EXIF `LightSource`).
    pub illum_cct: [Option<f64>; 2],
}

impl DngMatrices {
    /// Build a single-illuminant matrix set from LibRaw `cam_xyz` (XYZ D65 → camera, plan §3.3).
    pub const fn from_libraw(cam_xyz: Mat3) -> Self {
        Self {
            cm: [Some(cam_xyz), None],
            fm: [None, None],
            illum_cct: [Some(D65_CCT), None],
        }
    }
}

/// Which metadata source supplied the active camera matrices (REQ-P04-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatrixSource {
    /// User-selected DCP profile matrices (highest priority).
    Dcp,
    /// Embedded DNG `ColorMatrix`/`ForwardMatrix` tags.
    DngTags,
    /// LibRaw `cam_xyz` single-illuminant D65 matrix (lowest priority).
    LibRawCamXyz,
}

/// Candidate matrix sources passed to [`CameraColorModel::resolve`].
///
/// Decoupled from `literaw-raw::ColorData` so `literaw-color` stays a leaf crate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MatrixCandidates {
    /// Matrices from an active user DCP profile, if any.
    pub dcp: Option<DngMatrices>,
    /// Matrices from embedded DNG tags, if any.
    pub dng: Option<DngMatrices>,
    /// LibRaw `cam_xyz` (XYZ D65 → camera), if present.
    pub libraw_cam_xyz: Option<Mat3>,
}

/// Resolved camera colour model ready for interpolation and matrix construction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraColorModel {
    /// Selected source in priority order (REQ-P04-07).
    pub source: MatrixSource,
    /// Normalised matrices (`cm[0]` is always `Some`; for dual-illuminant, `t1 <= t2`).
    pub mats: DngMatrices,
}

impl CameraColorModel {
    /// Construct a validated model from an explicit source and matrix set.
    pub fn new(source: MatrixSource, mut mats: DngMatrices) -> Result<Self, ColorError> {
        let Some(cm0) = mats.cm[0] else {
            return Err(ColorError::MissingColorMatrix);
        };
        let _ = mat_inv(&cm0)?;
        if let Some(cm1) = mats.cm[1] {
            let _ = mat_inv(&cm1)?;
            if let [Some(t1), Some(t2)] = mats.illum_cct
                && is_valid_cct(t1)
                && is_valid_cct(t2)
                && t1 > t2
            {
                mats.cm.swap(0, 1);
                mats.fm.swap(0, 1);
                mats.illum_cct.swap(0, 1);
            }
        }
        Ok(Self { source, mats })
    }

    /// Resolve matrices using the REQ-P04-07 priority: DCP → DNG tags → LibRaw `cam_xyz`.
    pub fn resolve(candidates: &MatrixCandidates) -> Result<Self, ColorError> {
        if let Some(dcp) = candidates.dcp
            && dcp.cm[0].is_some()
        {
            return Self::new(MatrixSource::Dcp, dcp);
        }
        if let Some(dng) = candidates.dng
            && dng.cm[0].is_some()
        {
            return Self::new(MatrixSource::DngTags, dng);
        }
        if let Some(cam_xyz) = candidates.libraw_cam_xyz {
            return Self::new(
                MatrixSource::LibRawCamXyz,
                DngMatrices::from_libraw(cam_xyz),
            );
        }
        Err(ColorError::MissingColorMatrix)
    }

    fn dual_ccts(&self) -> Option<(f64, f64)> {
        if let ([Some(_), Some(_)], [Some(t1), Some(t2)]) = (self.mats.cm, self.mats.illum_cct)
            && is_valid_cct(t1)
            && is_valid_cct(t2)
        {
            Some((t1, t2))
        } else {
            None
        }
    }

    /// Mired interpolation weight `g(T)` for slot 0 (REQ-P04-04); `1.0` for single-illuminant.
    pub fn weight(&self, t_k: f64) -> f64 {
        match self.dual_ccts() {
            Some((t1, t2)) => mired_weight(t_k, t1, t2),
            None => 1.0,
        }
    }

    /// Interpolated `ColorMatrix(T)` (XYZ → camera).
    pub fn color_matrix(&self, t_k: f64) -> Mat3 {
        match (self.mats.cm, self.dual_ccts()) {
            ([Some(c0), Some(c1)], Some((t1, t2))) => lerp_mat(&c0, &c1, mired_weight(t_k, t1, t2)),
            ([Some(c0), _], _) => c0,
            _ => IDENTITY,
        }
    }

    /// Interpolated `ForwardMatrix(T)` (white-balanced camera → XYZ D50 PCS), if available.
    pub fn forward_matrix(&self, t_k: f64) -> Option<Mat3> {
        match (self.mats.fm, self.dual_ccts()) {
            ([Some(f0), Some(f1)], Some((t1, t2))) => {
                Some(lerp_mat(&f0, &f1, mired_weight(t_k, t1, t2)))
            }
            ([Some(f), None] | [None, Some(f)], Some(_)) | ([Some(f), _], None) => Some(f),
            _ => None,
        }
    }

    /// Camera neutral `CN(xy)` normalised so `G = 1` (plan §3.3).
    pub fn neutral_for_xy(&self, xy: Xy) -> Result<Vec3, ColorError> {
        let xyz = finite_xy_to_xyz(xy)?;
        let (t_k, _) = cct_duv_from_xy(xy);
        normalise_green(mat_vec(&self.color_matrix(t_k), xyz))
    }

    /// Invert camera neutral `cn` to `(xy, converged)` via fixed-point iteration
    /// (≤ 30 iterations, `|Δxy| < 1e-7`; REQ-P04-05).
    ///
    /// If iteration does not converge, logs a `warn` event and returns `Ok((last_xy, false))`.
    pub fn xy_for_neutral(&self, cn: Vec3) -> Result<(Xy, bool), ColorError> {
        if !cn.iter().all(|c| c.is_finite()) || cn.iter().all(|&c| c == 0.0) {
            return Err(ColorError::InvalidChromaticity);
        }
        let mut xy = D50_XY;
        for _ in 0..MAX_NEUTRAL_ITERS {
            let (t_k, _) = cct_duv_from_xy(xy);
            let inv = mat_inv(&self.color_matrix(t_k))?;
            let next = xyz_to_xy(mat_vec(&inv, cn))?;
            if !next.x.is_finite() || !next.y.is_finite() {
                return Err(ColorError::InvalidChromaticity);
            }
            let delta = (next.x - xy.x).hypot(next.y - xy.y);
            xy = next;
            if delta < NEUTRAL_TOL {
                return Ok((xy, true));
            }
        }
        tracing::warn!(
            x = xy.x,
            y = xy.y,
            max_iters = MAX_NEUTRAL_ITERS,
            "DNG neutral-to-xy fixed-point iteration did not converge"
        );
        Ok((xy, false))
    }

    /// Matrix mapping white-balanced camera RGB to CIE XYZ D50 PCS (plan §3.3 `M_bal`).
    pub fn cam_to_xyz_d50(&self, white_xy: Xy) -> Result<Mat3, ColorError> {
        let white_xyz = finite_xy_to_xyz(white_xy)?;
        let (t_w, _) = cct_duv_from_xy(white_xy);
        if let Some(fm) = self.forward_matrix(t_w) {
            return Ok(fm);
        }
        let cm = self.color_matrix(t_w);
        let cn = normalise_green(mat_vec(&cm, white_xyz))?;
        let diag_cn: Mat3 = [[cn[0], 0.0, 0.0], [0.0, cn[1], 0.0], [0.0, 0.0, cn[2]]];
        let cat = bradford(white_xyz, D50_PCS_XYZ)?;
        let m_bal = mat_mul(&cat, &mat_mul(&mat_inv(&cm)?, &diag_cn));
        let y_sum = m_bal[1][0] + m_bal[1][1] + m_bal[1][2];
        if !y_sum.is_finite() || y_sum == 0.0 {
            return Err(ColorError::SingularMatrix);
        }
        Ok(scale_mat(&m_bal, 1.0 / y_sum))
    }

    /// Matrix mapping white-balanced camera RGB to linear Rec.2020 D65 working space (REQ-P04-06).
    pub fn cam_to_work(&self, white_xy: Xy) -> Result<Mat3, ColorError> {
        let m_bal = self.cam_to_xyz_d50(white_xy)?;
        let cat_d50_d65 = bradford(D50_PCS_XYZ, D65_XY.to_xyz()?)?;
        Ok(mat_mul(
            &REC2020.xyz_to_rgb()?,
            &mat_mul(&cat_d50_d65, &m_bal),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Level, Metadata, Subscriber};

    use super::*;
    use crate::cat::bradford;
    use crate::cct::planck_xy;
    use crate::primaries::{D50_XY, D65_XY, mat_inv, mat_mul, mat_vec};

    const STDA_CCT: f64 = 2856.0;
    const STDA_XY: Xy = Xy::new(0.44757, 0.40745);

    /// Realistic synthetic dual-illuminant ColorMatrix1 (StdA) and ColorMatrix2 (D65).
    fn sample_cm() -> (Mat3, Mat3) {
        let cm_a: Mat3 = [
            [0.8200, -0.2600, -0.0450],
            [-0.4100, 1.2400, 0.1950],
            [-0.0700, 0.1800, 0.7100],
        ];
        let cm_d65: Mat3 = [
            [0.7400, -0.2100, -0.0750],
            [-0.4600, 1.2800, 0.2100],
            [-0.0950, 0.1650, 0.7600],
        ];
        (cm_a, cm_d65)
    }

    /// Build a DNG-spec-compliant ForwardMatrix (`FM * [1,1,1] == D50_PCS_XYZ`) from `cm` and `xy`.
    fn make_fm(cm: &Mat3, white_xy: Xy) -> Mat3 {
        let w = white_xy.to_xyz().unwrap();
        let cn = mat_vec(cm, w);
        let diag: Mat3 = [[cn[0], 0.0, 0.0], [0.0, cn[1], 0.0], [0.0, 0.0, cn[2]]];
        let cat = bradford(w, D50_PCS_XYZ).unwrap();
        mat_mul(&cat, &mat_mul(&mat_inv(cm).unwrap(), &diag))
    }

    fn dual_model(with_fm: bool) -> CameraColorModel {
        let (cm_a, cm_d65) = sample_cm();
        let fm = if with_fm {
            [
                Some(make_fm(&cm_a, STDA_XY)),
                Some(make_fm(&cm_d65, D65_XY)),
            ]
        } else {
            [None, None]
        };
        CameraColorModel::new(
            MatrixSource::DngTags,
            DngMatrices {
                cm: [Some(cm_a), Some(cm_d65)],
                fm,
                illum_cct: [illuminant_cct(17), illuminant_cct(21)],
            },
        )
        .unwrap()
    }

    fn mat_close(a: &Mat3, b: &Mat3, tol: f64) -> bool {
        (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() <= tol))
    }

    /// Minimal `tracing::Subscriber` counting `WARN` events without extra dev-dependencies.
    struct WarnCounter(Arc<AtomicUsize>);

    impl Subscriber for WarnCounter {
        fn enabled(&self, meta: &Metadata<'_>) -> bool {
            *meta.level() <= Level::WARN
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, event: &Event<'_>) {
            if *event.metadata().level() == Level::WARN {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    // TC-UNIT-COLOR-015: mired interpolation, endpoints, clamping, single illuminant, swapped order
    #[test]
    fn mired_interpolation_endpoints_clamping_and_order() {
        assert_eq!(illuminant_cct(17), Some(2856.0));
        assert_eq!(illuminant_cct(21), Some(6504.0));
        assert_eq!(illuminant_cct(23), Some(5003.0));
        assert_eq!(illuminant_cct(0), None);
        assert_eq!(illuminant_cct(255), None);

        let (cm_a, cm_d65) = sample_cm();
        let model = dual_model(true);

        // Exact endpoints
        assert!((model.weight(STDA_CCT) - 1.0).abs() < 1e-12);
        assert!(model.weight(D65_CCT).abs() < 1e-12);
        assert!(mat_close(&model.color_matrix(STDA_CCT), &cm_a, 1e-12));
        assert!(mat_close(&model.color_matrix(D65_CCT), &cm_d65, 1e-12));

        // Clamping outside [T1, T2]
        assert_eq!(model.weight(1500.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(model.weight(0.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(model.weight(12_000.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(model.weight(f64::INFINITY).to_bits(), 0.0_f64.to_bits());
        assert!(mat_close(&model.color_matrix(1500.0), &cm_a, 1e-12));
        assert!(mat_close(&model.color_matrix(12_000.0), &cm_d65, 1e-12));

        // 4000 K mired weight and interpolated entries strictly between CM1 and CM2
        let t = 4000.0;
        let expected_g = ((1.0 / t) - (1.0 / D65_CCT)) / ((1.0 / STDA_CCT) - (1.0 / D65_CCT));
        assert!((model.weight(t) - expected_g).abs() < 1e-12);
        let cm_mid = model.color_matrix(t);
        for i in 0..3 {
            for j in 0..3 {
                let lo = cm_a[i][j].min(cm_d65[i][j]);
                let hi = cm_a[i][j].max(cm_d65[i][j]);
                assert!(
                    cm_mid[i][j] >= lo && cm_mid[i][j] <= hi,
                    "entry ({i},{j}) = {} outside [{lo}, {hi}]",
                    cm_mid[i][j]
                );
                let exp = expected_g * cm_a[i][j] + (1.0 - expected_g) * cm_d65[i][j];
                assert!((cm_mid[i][j] - exp).abs() < 1e-12);
            }
        }

        // Swapped input order (T1 > T2) normalises to identical interpolated matrix
        let swapped = CameraColorModel::new(
            MatrixSource::DngTags,
            DngMatrices {
                cm: [Some(cm_d65), Some(cm_a)],
                fm: [
                    Some(make_fm(&cm_d65, D65_XY)),
                    Some(make_fm(&cm_a, STDA_XY)),
                ],
                illum_cct: [Some(D65_CCT), Some(STDA_CCT)],
            },
        )
        .unwrap();
        assert!(mat_close(&swapped.color_matrix(t), &cm_mid, 1e-12));
        assert!(mat_close(
            &swapped.forward_matrix(t).unwrap(),
            &model.forward_matrix(t).unwrap(),
            1e-12
        ));

        // Single illuminant: no interpolation
        let single =
            CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm_d65))
                .unwrap();
        assert_eq!(single.weight(2856.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(single.weight(10_000.0).to_bits(), 1.0_f64.to_bits());
        assert!(mat_close(&single.color_matrix(2856.0), &cm_d65, 1e-12));
    }

    // TC-UNIT-COLOR-016: neutral <-> xy round-trip converges <= 30, |ΔCN| < 1e-6; non-convergence warns
    #[test]
    fn neutral_xy_round_trip_and_non_convergence_warn() {
        let model = dual_model(false);
        let test_whites = [
            STDA_XY,
            planck_xy(3500.0),
            planck_xy(4000.0),
            D50_XY,
            D65_XY,
            planck_xy(8500.0),
            Xy::new(0.35, 0.37), // slightly green off-locus
        ];
        for xy in test_whites {
            let cn = model.neutral_for_xy(xy).unwrap();
            assert!(
                (cn[1] - 1.0).abs() < 1e-12,
                "G channel not normalised: {cn:?}"
            );
            let (xy_rt, converged) = model.xy_for_neutral(cn).unwrap();
            assert!(converged, "failed to converge for xy={xy:?}");
            let cn_rt = model.neutral_for_xy(xy_rt).unwrap();
            for c in 0..3 {
                assert!(
                    (cn_rt[c] - cn[c]).abs() < 1e-6,
                    "CN round-trip err at xy={xy:?} ch={c}: {} vs {}",
                    cn_rt[c],
                    cn[c]
                );
            }
        }

        // Non-converging 2-cycle oscillator: T1 < T2 straddle 4550 K while CM1 maps D65 -> [1,1,1]
        // and CM2 maps StdA -> [1,1,1], so starting at D50 alternates D65 <-> StdA forever.
        let v_a = STDA_XY.to_xyz().unwrap();
        let v_d = D65_XY.to_xyz().unwrap();
        let diag_inv = |v: Vec3| {
            [
                [1.0 / v[0], 0.0, 0.0],
                [0.0, 1.0 / v[1], 0.0],
                [0.0, 0.0, 1.0 / v[2]],
            ]
        };
        let osc = CameraColorModel::new(
            MatrixSource::DngTags,
            DngMatrices {
                cm: [Some(diag_inv(v_d)), Some(diag_inv(v_a))],
                fm: [None, None],
                illum_cct: [Some(4500.0), Some(4600.0)],
            },
        )
        .unwrap();

        let warns = Arc::new(AtomicUsize::new(0));
        let sub = WarnCounter(Arc::clone(&warns));
        let (last_xy, converged) =
            tracing::subscriber::with_default(sub, || osc.xy_for_neutral([1.0, 1.0, 1.0]).unwrap());
        assert!(!converged, "expected non-convergence");
        assert!(last_xy.x.is_finite() && last_xy.y.is_finite());
        assert_eq!(
            warns.load(Ordering::Relaxed),
            1,
            "expected exactly 1 warn log"
        );
    }

    // TC-UNIT-COLOR-017: 3 sources map white (1,1,1) -> (1,1,1) ± 1e-5, Y-row sum = 1, priority order
    #[test]
    fn cam_to_work_three_sources_and_priority() {
        let (cm_a, cm_d65) = sample_cm();
        let dng_with_fm = DngMatrices {
            cm: [Some(cm_a), Some(cm_d65)],
            fm: [
                Some(make_fm(&cm_a, STDA_XY)),
                Some(make_fm(&cm_d65, D65_XY)),
            ],
            illum_cct: [Some(STDA_CCT), Some(D65_CCT)],
        };
        let dng_no_fm = DngMatrices {
            fm: [None, None],
            ..dng_with_fm
        };
        let dcp_mats = DngMatrices::from_libraw(cm_a);

        // Priority: DCP > DNG > LibRaw
        let m_dcp = CameraColorModel::resolve(&MatrixCandidates {
            dcp: Some(dcp_mats),
            dng: Some(dng_with_fm),
            libraw_cam_xyz: Some(cm_d65),
        })
        .unwrap();
        assert_eq!(m_dcp.source, MatrixSource::Dcp);

        let m_dng_fm = CameraColorModel::resolve(&MatrixCandidates {
            dcp: None,
            dng: Some(dng_with_fm),
            libraw_cam_xyz: Some(cm_d65),
        })
        .unwrap();
        assert_eq!(m_dng_fm.source, MatrixSource::DngTags);

        let m_dng_no_fm = CameraColorModel::resolve(&MatrixCandidates {
            dcp: None,
            dng: Some(dng_no_fm),
            libraw_cam_xyz: Some(cm_d65),
        })
        .unwrap();
        assert_eq!(m_dng_no_fm.source, MatrixSource::DngTags);

        let m_libraw = CameraColorModel::resolve(&MatrixCandidates {
            dcp: None,
            dng: None,
            libraw_cam_xyz: Some(cm_d65),
        })
        .unwrap();
        assert_eq!(m_libraw.source, MatrixSource::LibRawCamXyz);

        // Empty candidates error
        assert_eq!(
            CameraColorModel::resolve(&MatrixCandidates::default()),
            Err(ColorError::MissingColorMatrix)
        );

        // All 3 paths (DNG with FM, DNG without FM, LibRaw) preserve white at arbitrary WB
        let whites = [
            STDA_XY,
            planck_xy(4000.0),
            D50_XY,
            D65_XY,
            planck_xy(9000.0),
        ];
        for (label, model) in [
            ("dng_fm", m_dng_fm),
            ("dng_no_fm", m_dng_no_fm),
            ("libraw", m_libraw),
        ] {
            for w in whites {
                let m_d50 = model.cam_to_xyz_d50(w).unwrap();
                let y_sum = m_d50[1][0] + m_d50[1][1] + m_d50[1][2];
                assert!(
                    (y_sum - 1.0).abs() <= 1e-5,
                    "{label} at {w:?}: M_bal Y-row sum = {y_sum}"
                );
                let m_work = model.cam_to_work(w).unwrap();
                let out = mat_vec(&m_work, [1.0, 1.0, 1.0]);
                for (c, &v) in out.iter().enumerate() {
                    assert!(
                        (v - 1.0).abs() <= 1e-5,
                        "{label} at {w:?}: ch {c} = {v} (expected 1.0)"
                    );
                }
            }
        }
    }
}
