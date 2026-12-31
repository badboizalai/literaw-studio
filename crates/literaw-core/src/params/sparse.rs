//! Sparse JSON (de)serialization for `DevelopParams` relative to `defaults_for(kind)` (REQ-P02-04).

use serde_json::{Map, Value};

use super::{DevelopParams, ParamError, SourceKind};

fn prune_against_default(cur: Value, def: &Value) -> Option<Value> {
    match (cur, def) {
        (Value::Object(cur_map), Value::Object(def_map)) => {
            let mut out = Map::new();
            for (k, v) in cur_map {
                match def_map.get(&k) {
                    Some(def_v) => {
                        if let Some(pruned) = prune_against_default(v, def_v) {
                            out.insert(k, pruned);
                        }
                    }
                    None => {
                        out.insert(k, v);
                    }
                }
            }
            if out.is_empty() {
                None
            } else {
                Some(Value::Object(out))
            }
        }
        (cur_val, def_val) => {
            if &cur_val == def_val {
                None
            } else {
                Some(cur_val)
            }
        }
    }
}

fn overlay(base: &mut Value, sparse: &Value, prefix: &str) -> Result<(), ParamError> {
    let (Some(base_map), Some(sparse_map)) = (base.as_object_mut(), sparse.as_object()) else {
        return Err(ParamError::Type {
            path: prefix.to_owned(),
            expected: "object",
        });
    };

    for (k, v) in sparse_map {
        let path = format!("{prefix}/{k}");
        let Some(slot) = base_map.get_mut(k) else {
            return Err(ParamError::UnknownPath { path });
        };
        if slot.is_object() {
            if !v.is_object() {
                return Err(ParamError::Type {
                    path,
                    expected: "object",
                });
            }
            overlay(slot, v, &path)?;
        } else {
            *slot = v.clone();
        }
    }
    Ok(())
}

fn find_first_type_error(default_base: &Value, sparse: &Value, prefix: &str) -> Option<ParamError> {
    let sparse_map = sparse.as_object()?;
    for (k, v) in sparse_map {
        let path = format!("{prefix}/{k}");
        if v.is_object() && default_base.pointer(&path).is_some_and(Value::is_object) {
            if let Some(err) = find_first_type_error(default_base, v, &path) {
                return Some(err);
            }
        } else {
            let mut trial = default_base.clone();
            if let Some(slot) = trial.pointer_mut(&path) {
                *slot = v.clone();
                if serde_json::from_value::<DevelopParams>(trial).is_err() {
                    return Some(ParamError::Type {
                        path,
                        expected: "valid parameter value",
                    });
                }
            }
        }
    }
    None
}

impl DevelopParams {
    /// Serializes only leaves that differ from `DevelopParams::defaults_for(kind)` (REQ-P02-04).
    /// Empty sections and default-equal arrays are omitted; default params produce `{}`.
    #[must_use]
    pub fn to_sparse_json(&self, kind: SourceKind) -> Value {
        let Ok(cur) = serde_json::to_value(self) else {
            return Value::Object(Map::new());
        };
        let Ok(def) = serde_json::to_value(Self::defaults_for(kind)) else {
            return cur;
        };
        prune_against_default(cur, &def).unwrap_or_else(|| Value::Object(Map::new()))
    }

    /// Loads `DevelopParams` from a sparse JSON object by overlaying onto `defaults_for(kind)`
    /// and running [`DevelopParams::validate`] (REQ-P02-04).
    ///
    /// # Errors
    /// Returns [`ParamError`] on non-object input, unknown paths, type mismatches, or invalid values.
    pub fn from_sparse_json(v: &Value, kind: SourceKind) -> Result<Self, ParamError> {
        if !v.is_object() {
            return Err(ParamError::Type {
                path: String::new(),
                expected: "object",
            });
        }
        let default_base =
            serde_json::to_value(Self::defaults_for(kind)).map_err(|_| ParamError::Type {
                path: String::new(),
                expected: "object",
            })?;
        let mut merged = default_base.clone();
        overlay(&mut merged, v, "")?;

        let params: Self = match serde_json::from_value(merged) {
            Ok(p) => p,
            Err(_) => {
                return Err(find_first_type_error(&default_base, v, "").unwrap_or(
                    ParamError::Type {
                        path: String::new(),
                        expected: "DevelopParams",
                    },
                ));
            }
        };
        params.validate()?;
        Ok(params)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use super::super::{
        Ai, AiFace, AiParsing, Aspect, Capability, Crop, Curve, CurvePoints, Demosaic,
        DemosaicMethod, Denoise, DenoiseMode, DevelopParams, EffVignette, Effects, Exposure,
        Geometry, Glow, GlowMode, Grading, Grain, Halation, HealEnvelope, HlReconstruct, Hsl,
        HslBand, Lens, Look, ParamError, Parametric, Perspective, Presence, Profile,
        RetouchEnvelope, Sharpen, SkinProtectScope, SourceKind, Tone, ToneMethod, Wb, WbMode,
        Wheel,
    };

    fn arb_source_kind() -> impl Strategy<Value = SourceKind> {
        prop_oneof![Just(SourceKind::Raw), Just(SourceKind::Rgb)]
    }

    fn arb_curve_points() -> impl Strategy<Value = CurvePoints> {
        let xs = prop::collection::btree_set(0u16..=1000u16, 0..=16)
            .prop_filter("single_point", |xs| xs.len() != 1);
        xs.prop_flat_map(|xs| {
            let len = xs.len();
            let xs_vec: Vec<f32> = xs.into_iter().map(|x| f32::from(x) / 1000.0).collect();
            prop::collection::vec(0u16..=1000u16, len).prop_map(move |ys| {
                xs_vec
                    .iter()
                    .zip(ys)
                    .map(|(&x, y)| [x, f32::from(y) / 1000.0])
                    .collect()
            })
        })
    }

    fn arb_hsl_band() -> impl Strategy<Value = HslBand> {
        (-100i16..=100, -100i16..=100, -100i16..=100).prop_map(|(h, s, l)| HslBand { h, s, l })
    }

    fn arb_wheel() -> impl Strategy<Value = Wheel> {
        (0i16..=360, 0i16..=100, -100i16..=100).prop_map(|(h, s, l)| Wheel { h, s, l })
    }

    fn arb_crop() -> impl Strategy<Value = Crop> {
        (
            0u16..=990,
            0u16..=990,
            1u16..=1000,
            1u16..=1000,
            -4500i16..=4500,
            prop_oneof![
                Just(Aspect::Free),
                Just(Aspect::Original),
                Just(Aspect::R1x1),
                Just(Aspect::R4x5),
                Just(Aspect::R5x4),
                Just(Aspect::R3x2),
                Just(Aspect::R2x3),
                Just(Aspect::R4x3),
                Just(Aspect::R3x4),
                Just(Aspect::R16x9),
                Just(Aspect::R9x16),
                Just(Aspect::Custom),
            ],
        )
            .prop_map(|(x_u, y_u, w_raw, h_raw, ang, aspect)| {
                let x = f32::from(x_u) / 1000.0;
                let y = f32::from(y_u) / 1000.0;
                let max_w = 1000 - x_u;
                let max_h = 1000 - y_u;
                let w = f32::from((w_raw % max_w).max(1)) / 1000.0;
                let h = f32::from((h_raw % max_h).max(1)) / 1000.0;
                Crop {
                    x,
                    y,
                    w,
                    h,
                    angle: f32::from(ang) / 100.0,
                    aspect,
                }
            })
    }

    #[allow(clippy::too_many_lines)]
    fn arb_develop_params() -> impl Strategy<Value = DevelopParams> {
        let wb = (
            prop_oneof![
                Just(WbMode::AsShot),
                Just(WbMode::Auto),
                Just(WbMode::Custom),
                Just(WbMode::Picker),
            ],
            2000u16..=50000,
            -150i16..=150,
        )
            .prop_map(|(mode, temp_k, tint)| Wb { mode, temp_k, tint });

        let profile = (
            prop_oneof![
                Just("vn_neutral".to_string()),
                Just("camera_matrix".to_string()),
                Just("camera_std".to_string()),
            ],
            0i16..=200,
        )
            .prop_map(|(id, intensity)| Profile { id, intensity });

        let exposure = (
            -500i16..=500,
            prop_oneof![
                Just(HlReconstruct::Off),
                Just(HlReconstruct::Clip),
                Just(HlReconstruct::Opposed),
            ],
        )
            .prop_map(|(ev, hl_reconstruct)| Exposure {
                ev: f32::from(ev) / 100.0,
                hl_reconstruct,
            });

        let tone = (
            -100i16..=100,
            -100i16..=100,
            -100i16..=100,
            -100i16..=100,
            -100i16..=100,
            prop_oneof![
                Just(ToneMethod::Auto),
                Just(ToneMethod::Llf),
                Just(ToneMethod::Guided),
            ],
        )
            .prop_map(
                |(highlights, shadows, whites, blacks, contrast, method)| Tone {
                    highlights,
                    shadows,
                    whites,
                    blacks,
                    contrast,
                    method,
                },
            );

        let curve = (
            arb_curve_points(),
            arb_curve_points(),
            arb_curve_points(),
            arb_curve_points(),
            (
                -100i16..=100,
                -100i16..=100,
                -100i16..=100,
                -100i16..=100,
                (5u16..=45, 30u16..=70, 55u16..=95)
                    .prop_filter("splits", |&(a, b, c)| a < b && b < c),
            ),
            0i16..=100,
        )
            .prop_map(
                |(rgb, r, g, b, (hi, li, da, sh, (s0, s1, s2)), lift)| Curve {
                    rgb,
                    r,
                    g,
                    b,
                    parametric: Parametric {
                        highlights: hi,
                        lights: li,
                        darks: da,
                        shadows: sh,
                        splits: [
                            f32::from(s0) / 100.0,
                            f32::from(s1) / 100.0,
                            f32::from(s2) / 100.0,
                        ],
                    },
                    lift_blacks: lift,
                },
            );

        let presence = (-100i16..=100, -100i16..=100, -100i16..=100, any::<bool>()).prop_map(
            |(texture, clarity, dehaze, skin_protect)| Presence {
                texture,
                clarity,
                dehaze,
                skin_protect,
            },
        );

        let hsl = (
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
            arb_hsl_band(),
        )
            .prop_map(
                |(red, orange, yellow, green, aqua, blue, purple, magenta)| Hsl {
                    red,
                    orange,
                    yellow,
                    green,
                    aqua,
                    blue,
                    purple,
                    magenta,
                },
            );

        let grading = (
            arb_wheel(),
            arb_wheel(),
            arb_wheel(),
            arb_wheel(),
            0i16..=100,
            -100i16..=100,
        )
            .prop_map(
                |(shadows, mids, highlights, global, blending, balance)| Grading {
                    shadows,
                    mids,
                    highlights,
                    global,
                    blending,
                    balance,
                },
            );

        let look = (
            prop::option::of(Just("vn_film_01".to_string())),
            0i16..=200,
            0i16..=100,
            prop::option::of(Just("classic_chrome".to_string())),
            prop_oneof![
                Just(SkinProtectScope::Lut),
                Just(SkinProtectScope::ColorStack),
            ],
        )
            .prop_map(
                |(lut_id, amount, skin_protect, film_sim, skin_protect_scope)| Look {
                    lut_id,
                    amount,
                    skin_protect,
                    film_sim,
                    skin_protect_scope,
                },
            );

        let denoise = (
            0i16..=100,
            0i16..=100,
            0i16..=100,
            prop_oneof![Just(DenoiseMode::Classic), Just(DenoiseMode::Ai)],
            0i16..=100,
        )
            .prop_map(|(luma, luma_detail, chroma, mode, ai_strength)| Denoise {
                luma,
                luma_detail,
                chroma,
                mode,
                ai_strength,
            });

        let sharpen = (0i16..=150, 5u16..=30, 0i16..=100, 0i16..=100).prop_map(
            |(amount, r, detail, mask)| Sharpen {
                amount,
                radius: f32::from(r) / 10.0,
                detail,
                mask,
            },
        );

        let lens = (
            any::<bool>(),
            prop_oneof![Just("auto".to_string()), Just("none".to_string())],
            0i16..=200,
            0i16..=200,
            any::<bool>(),
        )
            .prop_map(|(enable, profile_id, distortion, vignette, ca)| Lens {
                enable,
                profile_id,
                distortion,
                vignette,
                ca,
            });

        let geometry = (
            arb_crop(),
            prop_oneof![Just(0u16), Just(90), Just(180), Just(270)],
            any::<bool>(),
            (-100i16..=100, -100i16..=100, -100i16..=100, 50i16..=150),
        )
            .prop_map(|(crop, rotate, flip_h, (v, h, pr, scale))| Geometry {
                crop,
                rotate,
                flip_h,
                perspective: Perspective {
                    v,
                    h,
                    rotate: f32::from(pr) / 10.0,
                    scale,
                },
            });

        let effects = (
            (0i16..=100, 0i16..=100, 0i16..=100, any::<u32>()),
            (
                -100i16..=100,
                0i16..=100,
                0i16..=100,
                -100i16..=100,
                0i16..=100,
            ),
            (
                0i16..=100,
                0i16..=100,
                0i16..=100,
                prop_oneof![Just(GlowMode::Bloom), Just(GlowMode::Orton)],
            ),
            (0i16..=100, 0i16..=100),
        )
            .prop_map(
                |(
                    (ga, gs, gr, seed),
                    (va, vm, vf, vr, highlights),
                    (gla, glr, glt, mode),
                    (ha, hr),
                )| Effects {
                    grain: Grain {
                        amount: ga,
                        size: gs,
                        roughness: gr,
                        seed,
                    },
                    vignette: EffVignette {
                        amount: va,
                        midpoint: vm,
                        feather: vf,
                        roundness: vr,
                        highlights,
                    },
                    glow: Glow {
                        amount: gla,
                        radius: glr,
                        threshold: glt,
                        mode,
                    },
                    halation: Halation {
                        amount: ha,
                        radius: hr,
                    },
                },
            );

        let demosaic = prop_oneof![
            Just(DemosaicMethod::Auto),
            Just(DemosaicMethod::Rcd),
            Just(DemosaicMethod::Hq),
            Just(DemosaicMethod::Markesteijn1),
            Just(DemosaicMethod::Markesteijn3),
        ]
        .prop_map(|method| Demosaic { method });

        let ai = (
            any::<bool>(),
            1i16..=32,
            1i16..=16,
            prop_oneof![
                Just(Capability::Auto),
                Just(Capability::Full),
                Just(Capability::Lite),
            ],
        )
            .prop_map(
                |(group_mode, max_landmark_faces, max_parse_faces, capability)| Ai {
                    face: AiFace {
                        group_mode,
                        max_landmark_faces,
                    },
                    parsing: AiParsing {
                        max_parse_faces,
                        capability,
                    },
                },
            );

        let group1 = (
            wb,
            profile,
            exposure,
            tone,
            curve,
            presence,
            hsl,
            -100i16..=100,
            -100i16..=100,
        );
        let group2 = (
            grading, look, denoise, sharpen, lens, geometry, effects, demosaic, ai,
        );

        (group1, group2).prop_map(
            |(
                (wb, profile, exposure, tone, curve, presence, hsl, vibrance, saturation),
                (grading, look, denoise, sharpen, lens, geometry, effects, demosaic, ai),
            )| {
                DevelopParams {
                    wb,
                    profile,
                    exposure,
                    tone,
                    curve,
                    presence,
                    hsl,
                    vibrance,
                    saturation,
                    grading,
                    look,
                    denoise,
                    sharpen,
                    lens,
                    geometry,
                    effects,
                    demosaic,
                    ai,
                    masks: vec![],
                    retouch: RetouchEnvelope::default(),
                    heal: HealEnvelope::default(),
                }
            },
        )
    }

    fn assert_no_default_leaves(sparse: &Value, default: &Value, path: &str) {
        match (sparse, default) {
            (Value::Object(sm), Value::Object(dm)) => {
                if !path.is_empty() {
                    assert!(!sm.is_empty(), "empty object at {path}");
                }
                for (k, sv) in sm {
                    let child = format!("{path}/{k}");
                    if let Some(dv) = dm.get(k) {
                        assert_no_default_leaves(sv, dv, &child);
                    }
                }
            }
            (sv, dv) => {
                assert_ne!(sv, dv, "sparse contains default-equal leaf at {path}");
            }
        }
    }

    // TC-UNIT-PARAM-003 (save(default) == {})
    #[test]
    fn default_serializes_to_empty_object() {
        for kind in [SourceKind::Raw, SourceKind::Rgb] {
            let def = DevelopParams::defaults_for(kind);
            assert_eq!(def.to_sparse_json(kind), json!({}));
            let loaded = DevelopParams::from_sparse_json(&json!({}), kind).unwrap();
            assert_eq!(loaded, def);
        }
    }

    // TC-UNIT-PARAM-003 (source-kind default differences)
    #[test]
    fn sparse_respects_source_kind_defaults() {
        let raw_def = DevelopParams::defaults_for(SourceKind::Raw);
        let as_rgb = raw_def.to_sparse_json(SourceKind::Rgb);
        assert_eq!(
            as_rgb,
            json!({
                "exposure": { "hl_reconstruct": "opposed" },
                "denoise": { "chroma": 25 },
                "sharpen": { "amount": 40 }
            })
        );
        let loaded = DevelopParams::from_sparse_json(&as_rgb, SourceKind::Rgb).unwrap();
        assert_eq!(loaded, raw_def);
    }

    // TC-UNIT-PARAM-003 (error reporting on invalid sparse JSON)
    #[test]
    fn from_sparse_rejects_invalid_inputs() {
        assert!(matches!(
            DevelopParams::from_sparse_json(&json!([]), SourceKind::Raw),
            Err(ParamError::Type { path, .. }) if path.is_empty()
        ));
        assert!(matches!(
            DevelopParams::from_sparse_json(&json!({"nope": 1}), SourceKind::Raw),
            Err(ParamError::UnknownPath { path }) if path == "/nope"
        ));
        assert!(matches!(
            DevelopParams::from_sparse_json(&json!({"tone": {"nope": 1}}), SourceKind::Raw),
            Err(ParamError::UnknownPath { path }) if path == "/tone/nope"
        ));
        assert!(matches!(
            DevelopParams::from_sparse_json(&json!({"tone": {"shadows": "bad"}}), SourceKind::Raw),
            Err(ParamError::Type { path, .. }) if path == "/tone/shadows"
        ));
        assert!(matches!(
            DevelopParams::from_sparse_json(&json!({"tone": {"shadows": 250}}), SourceKind::Raw),
            Err(ParamError::Range { path, .. }) if path == "/tone/shadows"
        ));
    }

    // TC-UNIT-PARAM-003 (proptest 10,000 random valid DevelopParams: round-trip, idempotent, no default leaves)
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]
        #[test]
        fn sparse_roundtrip_and_idempotence(
            p in arb_develop_params(),
            kind in arb_source_kind(),
        ) {
            let def_val = serde_json::to_value(DevelopParams::defaults_for(kind)).unwrap();
            let sparse = p.to_sparse_json(kind);
            assert_no_default_leaves(&sparse, &def_val, "");
            let loaded = DevelopParams::from_sparse_json(&sparse, kind).unwrap();
            prop_assert_eq!(&loaded, &p);
            let sparse2 = loaded.to_sparse_json(kind);
            prop_assert_eq!(sparse2, sparse);
        }
    }
}
