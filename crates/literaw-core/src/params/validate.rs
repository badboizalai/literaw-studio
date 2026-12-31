//! `DevelopParams::validate` — range, NaN/Inf, curve monotonicity, crop bounds, array limits.
use super::{Curve, CurvePoints, DevelopParams};
use crate::nodes::curve::pchip::{CurveError, check_points};
use thiserror::Error;

/// Validation error; `path` is a JSON Pointer. Maps to IPC `E_INVALID_ARG` (SPEC-F04).
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ParamError {
    #[error("unknown path {path}")]
    UnknownPath { path: String },
    #[error("type mismatch at {path}")]
    Type {
        path: String,
        expected: &'static str,
    },
    #[error("out of range at {path}")]
    Range { path: String, min: f64, max: f64 },
    #[error("non-finite at {path}")]
    NonFinite { path: String },
    /// `rule`: `strictly_increasing` | `single_point` | `crop_bounds` | `max_items`.
    #[error("constraint {rule} at {path}")]
    Constraint { path: String, rule: &'static str },
}

type R = Result<(), ParamError>;

fn range(path: &str, v: f64, min: f64, max: f64) -> R {
    if !v.is_finite() {
        return Err(ParamError::NonFinite { path: path.into() });
    }
    if v < min || v > max {
        return Err(ParamError::Range {
            path: path.into(),
            min,
            max,
        });
    }
    Ok(())
}
fn int(path: &str, v: impl Into<f64>, min: f64, max: f64) -> R {
    range(path, v.into(), min, max)
}
fn max_items(path: &str, len: usize, max: usize) -> R {
    if len > max {
        return Err(ParamError::Constraint {
            path: path.into(),
            rule: "max_items",
        });
    }
    Ok(())
}
fn points(path: &str, pts: &CurvePoints) -> R {
    let Err((i, e)) = check_points(pts) else {
        return Ok(());
    };
    let rule = match e {
        CurveError::TooManyPoints => "max_items",
        CurveError::SinglePoint => "single_point",
        CurveError::NotStrictlyIncreasing => "strictly_increasing",
        CurveError::OutOfRange | CurveError::NonFinite => {
            let [x, y] = pts[i];
            range(&format!("{path}/{i}/0"), f64::from(x), 0.0, 1.0)?;
            return range(&format!("{path}/{i}/1"), f64::from(y), 0.0, 1.0);
        }
    };
    Err(ParamError::Constraint {
        path: path.into(),
        rule,
    })
}
fn curve(c: &Curve) -> R {
    points("/curve/rgb", &c.rgb)?;
    points("/curve/r", &c.r)?;
    points("/curve/g", &c.g)?;
    points("/curve/b", &c.b)?;
    let p = &c.parametric;
    int("/curve/parametric/highlights", p.highlights, -100.0, 100.0)?;
    int("/curve/parametric/lights", p.lights, -100.0, 100.0)?;
    int("/curve/parametric/darks", p.darks, -100.0, 100.0)?;
    int("/curve/parametric/shadows", p.shadows, -100.0, 100.0)?;
    for (i, (lo, hi)) in [(0.05, 0.45), (0.3, 0.7), (0.55, 0.95)]
        .into_iter()
        .enumerate()
    {
        range(
            &format!("/curve/parametric/splits/{i}"),
            f64::from(p.splits[i]),
            lo,
            hi,
        )?;
    }
    if p.splits.windows(2).any(|w| w[1] <= w[0]) {
        return Err(ParamError::Constraint {
            path: "/curve/parametric/splits".into(),
            rule: "strictly_increasing",
        });
    }
    int("/curve/lift_blacks", c.lift_blacks, 0.0, 100.0)
}

/// Validates one curve (the `curve` subtree of `DevelopParams`), for `curve_sample` (REQ-P06-12).
///
/// # Errors
/// [`ParamError`] naming the first invalid path.
pub fn validate_curve(c: &Curve) -> R {
    curve(c)
}

impl DevelopParams {
    /// Checks every leaf against `params.schema.json`. Returns the first failing JSON Pointer
    /// (declaration order). Regex `pattern`s and envelope item shapes are not checked here.
    ///
    /// # Errors
    /// [`ParamError`] naming the first invalid path.
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)] // flat leaf table mirrors the schema
    pub fn validate(&self) -> R {
        let s100 = |p: &str, v: i16| int(p, v, -100.0, 100.0);
        let u100 = |p: &str, v: i16| int(p, v, 0.0, 100.0);
        int("/wb/temp_k", self.wb.temp_k, 2000.0, 50000.0)?;
        int("/wb/tint", self.wb.tint, -150.0, 150.0)?;
        int("/profile/intensity", self.profile.intensity, 0.0, 200.0)?;
        range("/exposure/ev", f64::from(self.exposure.ev), -5.0, 5.0)?;
        let t = &self.tone;
        s100("/tone/highlights", t.highlights)?;
        s100("/tone/shadows", t.shadows)?;
        s100("/tone/whites", t.whites)?;
        s100("/tone/blacks", t.blacks)?;
        s100("/tone/contrast", t.contrast)?;
        curve(&self.curve)?;
        let p = &self.presence;
        s100("/presence/texture", p.texture)?;
        s100("/presence/clarity", p.clarity)?;
        s100("/presence/dehaze", p.dehaze)?;
        let h = &self.hsl;
        for (name, b) in [
            ("red", &h.red),
            ("orange", &h.orange),
            ("yellow", &h.yellow),
            ("green", &h.green),
            ("aqua", &h.aqua),
            ("blue", &h.blue),
            ("purple", &h.purple),
            ("magenta", &h.magenta),
        ] {
            s100(&format!("/hsl/{name}/h"), b.h)?;
            s100(&format!("/hsl/{name}/s"), b.s)?;
            s100(&format!("/hsl/{name}/l"), b.l)?;
        }
        s100("/vibrance", self.vibrance)?;
        s100("/saturation", self.saturation)?;
        let g = &self.grading;
        for (name, w) in [
            ("shadows", &g.shadows),
            ("mids", &g.mids),
            ("highlights", &g.highlights),
            ("global", &g.global),
        ] {
            int(&format!("/grading/{name}/h"), w.h, 0.0, 360.0)?;
            u100(&format!("/grading/{name}/s"), w.s)?;
            s100(&format!("/grading/{name}/l"), w.l)?;
        }
        u100("/grading/blending", g.blending)?;
        s100("/grading/balance", g.balance)?;
        int("/look/amount", self.look.amount, 0.0, 200.0)?;
        u100("/look/skin_protect", self.look.skin_protect)?;
        let d = &self.denoise;
        u100("/denoise/luma", d.luma)?;
        u100("/denoise/luma_detail", d.luma_detail)?;
        u100("/denoise/chroma", d.chroma)?;
        u100("/denoise/ai_strength", d.ai_strength)?;
        int("/sharpen/amount", self.sharpen.amount, 0.0, 150.0)?;
        range("/sharpen/radius", f64::from(self.sharpen.radius), 0.5, 3.0)?;
        u100("/sharpen/detail", self.sharpen.detail)?;
        u100("/sharpen/mask", self.sharpen.mask)?;
        let l = &self.lens;
        int("/lens/distortion", l.distortion, 0.0, 200.0)?;
        int("/lens/vignette", l.vignette, 0.0, 200.0)?;
        let c = &self.geometry.crop;
        range("/geometry/crop/x", f64::from(c.x), 0.0, 1.0)?;
        range("/geometry/crop/y", f64::from(c.y), 0.0, 1.0)?;
        range("/geometry/crop/w", f64::from(c.w), 0.001, 1.0)?;
        range("/geometry/crop/h", f64::from(c.h), 0.001, 1.0)?;
        range("/geometry/crop/angle", f64::from(c.angle), -45.0, 45.0)?;
        // 1e-6 slack: f32 sums such as 0.7 + 0.3 must not trip the bound.
        if c.x + c.w > 1.0 + 1e-6 || c.y + c.h > 1.0 + 1e-6 {
            return Err(ParamError::Constraint {
                path: "/geometry/crop".into(),
                rule: "crop_bounds",
            });
        }
        if ![0, 90, 180, 270].contains(&self.geometry.rotate) {
            return Err(ParamError::Range {
                path: "/geometry/rotate".into(),
                min: 0.0,
                max: 270.0,
            });
        }
        let pe = &self.geometry.perspective;
        s100("/geometry/perspective/v", pe.v)?;
        s100("/geometry/perspective/h", pe.h)?;
        range(
            "/geometry/perspective/rotate",
            f64::from(pe.rotate),
            -10.0,
            10.0,
        )?;
        int("/geometry/perspective/scale", pe.scale, 50.0, 150.0)?;
        let e = &self.effects;
        u100("/effects/grain/amount", e.grain.amount)?;
        u100("/effects/grain/size", e.grain.size)?;
        u100("/effects/grain/roughness", e.grain.roughness)?;
        s100("/effects/vignette/amount", e.vignette.amount)?;
        u100("/effects/vignette/midpoint", e.vignette.midpoint)?;
        u100("/effects/vignette/feather", e.vignette.feather)?;
        s100("/effects/vignette/roundness", e.vignette.roundness)?;
        u100("/effects/vignette/highlights", e.vignette.highlights)?;
        u100("/effects/glow/amount", e.glow.amount)?;
        u100("/effects/glow/radius", e.glow.radius)?;
        u100("/effects/glow/threshold", e.glow.threshold)?;
        u100("/effects/halation/amount", e.halation.amount)?;
        u100("/effects/halation/radius", e.halation.radius)?;
        int(
            "/ai/face/max_landmark_faces",
            self.ai.face.max_landmark_faces,
            1.0,
            32.0,
        )?;
        int(
            "/ai/parsing/max_parse_faces",
            self.ai.parsing.max_parse_faces,
            1.0,
            16.0,
        )?;
        max_items("/masks", self.masks.len(), 32)?;
        max_items("/retouch/layers", self.retouch.layers.len(), 64)?;
        max_items("/heal/ops", self.heal.ops.len(), 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DevelopParams, SourceKind};
    use super::ParamError;

    type Set = fn(&mut DevelopParams, Vec<serde_json::Value>);

    fn err(p: &DevelopParams) -> ParamError {
        p.validate().unwrap_err()
    }
    fn range_path(e: ParamError) -> String {
        match e {
            ParamError::Range { path, .. } => path,
            other => panic!("expected Range, got {other:?}"),
        }
    }

    // TC-UNIT-PARAM-004 (validate)
    #[test]
    fn defaults_are_valid_for_both_kinds() {
        for k in [SourceKind::Raw, SourceKind::Rgb] {
            assert_eq!(DevelopParams::defaults_for(k).validate(), Ok(()));
        }
    }

    #[test]
    fn rgb_defaults_differ_only_in_default_rgb_leaves() {
        let raw = DevelopParams::defaults_for(SourceKind::Raw);
        let rgb = DevelopParams::defaults_for(SourceKind::Rgb);
        assert_eq!((raw.sharpen.amount, rgb.sharpen.amount), (40, 0));
        assert_eq!((raw.denoise.chroma, rgb.denoise.chroma), (25, 0));
        assert_eq!(
            rgb.exposure.hl_reconstruct,
            super::super::HlReconstruct::Off
        ); // REQ-P02-22
        assert_ne!(raw.exposure.hl_reconstruct, rgb.exposure.hl_reconstruct);
    }

    // TC-UNIT-PARAM-004 (first failing path, AC-P02-05)
    #[test]
    fn reports_first_error_path_with_bounds() {
        let mut p = DevelopParams::default();
        p.tone.shadows = 250;
        p.tone.highlights = 10;
        assert_eq!(
            err(&p),
            ParamError::Range {
                path: "/tone/shadows".into(),
                min: -100.0,
                max: 100.0
            }
        );
        p.wb.tint = 151; // earlier in declaration order -> reported first
        assert_eq!(range_path(err(&p)), "/wb/tint");
    }

    // TC-UNIT-PARAM-004 (NaN/Inf)
    #[test]
    fn rejects_non_finite() {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut p = DevelopParams::default();
            p.exposure.ev = v;
            assert_eq!(
                err(&p),
                ParamError::NonFinite {
                    path: "/exposure/ev".into()
                }
            );
        }
    }

    // TC-UNIT-PARAM-004 (curve x strictly increasing)
    #[test]
    fn curve_x_must_strictly_increase() {
        let mut p = DevelopParams::default();
        p.curve.rgb = vec![[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]];
        assert_eq!(p.validate(), Ok(()));
        for bad in [vec![[0.5, 0.1], [0.5, 0.9]], vec![[0.6, 0.1], [0.2, 0.9]]] {
            p.curve.rgb = bad;
            assert_eq!(
                err(&p),
                ParamError::Constraint {
                    path: "/curve/rgb".into(),
                    rule: "strictly_increasing"
                }
            );
        }
        p.curve.rgb = vec![[0.0, 1.5]];
        assert_eq!(range_path(err(&p)), "/curve/rgb/0/1");
    }

    // TC-UNIT-PARAM-004 (crop bounds)
    #[test]
    fn crop_must_stay_inside_frame() {
        let mut p = DevelopParams::default();
        p.geometry.crop.x = 0.5;
        p.geometry.crop.w = 0.6;
        assert_eq!(
            err(&p),
            ParamError::Constraint {
                path: "/geometry/crop".into(),
                rule: "crop_bounds"
            }
        );
        p.geometry.crop.w = 0.5;
        assert_eq!(p.validate(), Ok(()));
        p.geometry.crop.w = 0.0;
        assert_eq!(range_path(err(&p)), "/geometry/crop/w");
    }

    // TC-UNIT-PARAM-004 (maxItems)
    #[test]
    fn array_limits() {
        let v = serde_json::json!({});
        let cases: [(&str, Set, usize); 3] = [
            ("/masks", |p, v| p.masks = v, 32),
            ("/retouch/layers", |p, v| p.retouch.layers = v, 64),
            ("/heal/ops", |p, v| p.heal.ops = v, 1000),
        ];
        for (path, set, max) in cases {
            let mut p = DevelopParams::default();
            set(&mut p, vec![v.clone(); max]);
            assert_eq!(p.validate(), Ok(()));
            set(&mut p, vec![v.clone(); max + 1]);
            assert_eq!(
                err(&p),
                ParamError::Constraint {
                    path: path.into(),
                    rule: "max_items"
                }
            );
        }
        let mut p = DevelopParams::default();
        p.curve.r = vec![[0.0, 0.0]; 17];
        assert_eq!(
            err(&p),
            ParamError::Constraint {
                path: "/curve/r".into(),
                rule: "max_items"
            }
        );
    }

    // TC-UNIT-PARAM-001 (REQ-P02-31: ai.face / ai.parsing bounds)
    #[test]
    fn ai_section_bounds() {
        let mut p = DevelopParams::default();
        for ok in [1, 16, 32] {
            p.ai.face.max_landmark_faces = ok;
            assert_eq!(p.validate(), Ok(()));
        }
        for bad in [0, 33] {
            p.ai.face.max_landmark_faces = bad;
            assert_eq!(
                err(&p),
                ParamError::Range {
                    path: "/ai/face/max_landmark_faces".into(),
                    min: 1.0,
                    max: 32.0
                }
            );
        }
        p.ai.face.max_landmark_faces = 16;

        for ok in [1, 8, 16] {
            p.ai.parsing.max_parse_faces = ok;
            assert_eq!(p.validate(), Ok(()));
        }
        for bad in [0, 17] {
            p.ai.parsing.max_parse_faces = bad;
            assert_eq!(
                err(&p),
                ParamError::Range {
                    path: "/ai/parsing/max_parse_faces".into(),
                    min: 1.0,
                    max: 16.0
                }
            );
        }
    }
}
