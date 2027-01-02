//! SPEC-U08 T-U08-02 — clipboard snapshots and per-image sync plans.
#![allow(clippy::unwrap_used)]

use literaw_app::batch::{CopyGroup::*, SettingsClipboard, SkipReason, SyncTarget, plan_sync};
use literaw_core::params::{Aspect, DevelopParams, SourceKind, StepTable, WbMode, canonical_bytes};
use literaw_io::sidecar::{apply_ops, inverse_ops};
use proptest::prelude::*;
use serde_json::{Value, json};

fn target(params: &DevelopParams) -> SyncTarget<'_> {
    SyncTarget {
        image_id: "b",
        params,
        kind: SourceKind::Raw,
        same_orientation: true,
    }
}

fn document(params: &DevelopParams, kind: SourceKind) -> Value {
    let mut doc = json!({"params": params.to_sparse_json(kind)});
    for key in ["masks", "retouch", "heal"] {
        if let Some(v) = doc["params"].as_object_mut().unwrap().remove(key) {
            doc[key] = v;
        }
    }
    doc
}

proptest! {
    // TC-UNIT-BAT-001: absolute values, canonical preservation outside the selection, no-op and undo.
    #[test]
    fn selective_paste(
        groups in prop::sample::subsequence(
            vec![Tone, Color, Look, Detail, Effects, Wb, Optics, CropAspect, Crop, Masks], 1..=10),
        ev in -4i8..=4, hue in -80i16..=80, rgb in any::<bool>()
    ) {
        let mut a: DevelopParams = serde_json::from_value(json!({
            "exposure":{"ev":ev}, "hsl":{"red":{"h":hue}}, "look":{"amount":37},
            "effects":{"grain":{"amount":24}}, "wb":{"mode":"custom","temp_k":4200},
            "lens":{"ca":false}, "geometry":{"crop":{"angle":5,"aspect":"1:1"}},
            "masks":[radial("m7")]
        })).unwrap();
        let kind = if rgb { SourceKind::Rgb } else { SourceKind::Raw };
        let mut b = DevelopParams::defaults_for(kind);
        b.exposure.ev = 1.0;
        b.tone.contrast = 35;
        b.hsl.red.h = 12;
        b.lens.profile_id = "manual".into();
        b.geometry.crop.angle = -3.0;
        b.masks.push(json!({"id":"m1","type":"brush"}));
        b.masks.push(radial("m8"));
        b.retouch.layers.push(json!({"type":"dnb_manual"}));
        b.heal.ops.push(json!({"id":"h1"}));

        let mut expected = b.clone();
        if groups.contains(&Tone) { expected.exposure.ev = a.exposure.ev; expected.tone.contrast = 0; }
        if groups.contains(&Color) { expected.hsl = a.hsl.clone(); }
        if groups.contains(&Look) { expected.look = a.look.clone(); }
        if groups.contains(&Detail) {
            expected.sharpen = a.sharpen.clone();
            expected.denoise = a.denoise.clone();
        }
        if groups.contains(&Effects) { expected.effects = a.effects.clone(); }
        if groups.contains(&Wb) { expected.wb = a.wb.clone(); }
        if groups.contains(&Optics) { expected.lens.ca = false; }
        if groups.contains(&CropAspect) { expected.geometry.crop.aspect = Aspect::R1x1; }
        if groups.contains(&Crop) { expected.geometry = a.geometry.clone(); }
        if groups.contains(&Masks) { expected.masks[1] = radial("m7"); }

        let (clip, result) = SettingsClipboard::copy("a".into(), &a, &groups).unwrap();
        prop_assert_eq!(result.paths as usize, clip.values.len());
        a.exposure.ev = 5.0;
        let (patch, skipped) = plan_sync(&clip, &groups, SyncTarget {kind, ..target(&b)}).unwrap();
        prop_assert!(skipped.is_empty());
        let original = document(&b, kind);
        let mut doc = original.clone();
        apply_ops(&mut doc, &patch, true).unwrap();
        let bytes = |v: &Value| canonical_bytes(v, StepTable::builtin());
        let wanted = document(&expected, kind);
        prop_assert_eq!(bytes(&doc["params"]), bytes(&wanted["params"]));
        prop_assert_eq!(bytes(&doc), bytes(&wanted));
        let (again, _) = plan_sync(&clip, &groups, SyncTarget {kind, ..target(&expected)}).unwrap();
        prop_assert!(again.is_empty());
        apply_ops(&mut doc, &inverse_ops(&patch), true).unwrap();
        prop_assert_eq!(doc, original);
    }
}

fn radial(id: &str) -> Value {
    json!({"id":id, "type":"radial", "c":[0.5,0.5], "rx":0.3, "ry":0.2, "angle_deg":0, "edge":0})
}

// TC-INT-BAT-001: keep target-local masks first, never transfer brush strokes or face references.
#[test]
fn masks_replace_only_portable_masks_and_resolve_collisions() {
    let brush = json!({"id":"m0","type":"brush","future":42});
    let face = json!({"id":"m2","type":"ai","face_ref":{"faceId":"f","bboxNorm":[0,0,1,1]},
        "ai":{"task":"face_parts","classes":["skin"],"model":"f@1","capability":"cpu"}});
    let mut painted = radial("m3");
    painted["components"] = json!([{"cid":"c1","op":"subtract","type":"brush"}]);
    let ai = json!({"task":"sky","model":"s@1","classes":["sky"],"capability":"cpu"});
    let sky = json!({"id":"m4","type":"ai","ai":ai,
        "components":[{"cid":"c1","op":"add","type":"ai","ai":ai}]});
    let mut cached = sky.clone();
    cached["ai"]["maskset_hash"] = json!("old");
    cached["components"][0]["ai"]["maskset_hash"] = json!("old");
    let mut a = DevelopParams::default();
    a.masks.push(json!({"id":"m5","type":"brush"}));
    a.masks
        .extend([face.clone(), painted.clone(), radial("m0"), cached]);
    let mut b = DevelopParams::default();
    b.masks
        .extend([radial("m8"), brush.clone(), painted.clone(), face.clone()]);
    let (clip, result) = SettingsClipboard::copy("a".into(), &a, &[Masks]).unwrap();
    assert_eq!(result.skipped_masks, 3);
    assert_eq!(clip.values["/masks"], json!([radial("m0"), sky]));
    let (patch, skipped) = plan_sync(&clip, &[Masks], target(&b)).unwrap();
    assert!(skipped.is_empty());
    let mut doc = document(&b, SourceKind::Raw);
    apply_ops(&mut doc, &patch, true).unwrap();
    assert_eq!(
        doc["masks"],
        json!([brush, painted, face, radial("m1"), sky])
    );
    let same = plan_sync(&clip, &[Masks], target(&a)).unwrap();
    assert!(same.0.is_empty());
}

// TC-INT-BAT-001: the cap applies after replacement; failures stay local to their group.
#[test]
fn mask_limit_and_orientation_skip_only_affected_groups() {
    let mut a = DevelopParams::default();
    a.geometry.crop.angle = 3.0;
    a.geometry.crop.aspect = Aspect::R4x5;
    a.masks.push(radial("mr"));
    a.exposure.ev = 2.0;
    let groups = [Tone, Crop, Masks];
    let (clip, _) = SettingsClipboard::copy("a".into(), &a, &groups).unwrap();
    let mut b = DevelopParams {
        masks: (0..32)
            .map(|i| json!({"id":format!("m{i}"), "type":"brush"}))
            .collect(),
        ..Default::default()
    };
    let mut portrait = target(&b);
    portrait.same_orientation = false;
    let (patch, skipped) = plan_sync(&clip, &groups, portrait).unwrap();
    assert_eq!(skipped.len(), 2);
    for (group, reason) in [
        (Crop, SkipReason::OrientationMismatch),
        (Masks, SkipReason::TooManyMasks),
    ] {
        assert!(
            skipped
                .iter()
                .any(|s| s.image_id == "b" && s.group == Some(group) && s.reason == reason)
        );
    }
    let mut doc = document(&b, SourceKind::Raw);
    apply_ops(&mut doc, &patch, true).unwrap();
    assert_eq!(
        doc,
        json!({"masks":b.masks, "params":{"exposure":{"ev":2.0}}})
    );

    b.masks[31] = radial("mx");
    let (patch, skipped) = plan_sync(&clip, &[Crop, Masks], target(&b)).unwrap();
    assert!(skipped.is_empty());
    let mut doc = document(&b, SourceKind::Raw);
    apply_ops(&mut doc, &patch, true).unwrap();
    b.masks[31] = radial("mr");
    b.geometry = a.geometry;
    assert_eq!(doc, document(&b, SourceKind::Raw));
}

// TC-UNIT-BAT-001: auto and as-shot resolve on the target; invalid groups never reach a patch.
#[test]
fn mode_only_white_balance_and_unavailable_groups() {
    let mut a = DevelopParams::default();
    a.wb.temp_k = 3200;
    a.wb.tint = 12;
    for mode in [WbMode::Auto, WbMode::AsShot] {
        a.wb.mode = mode;
        let (clip, _) = SettingsClipboard::copy("a".into(), &a, &[Wb]).unwrap();
        assert_eq!(clip.values.len(), 1);
        assert_eq!(clip.values["/wb/mode"], json!(mode));
    }
    assert!(SettingsClipboard::copy("a".into(), &a, &[]).is_err());
    let (liq_clip, _) = SettingsClipboard::copy("a".into(), &a, &[Liquify]).unwrap();
    assert!(plan_sync(&liq_clip, &[Liquify], target(&a)).is_err());
}
