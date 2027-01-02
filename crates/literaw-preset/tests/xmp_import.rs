//! SPEC-L02 T-L02-04. Test documents are hand-authored from the mapping contract.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Exact report fractions and test fixtures.

use std::fmt::Write as _;

use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SourceKind};
use literaw_preset::xmp::{Accuracy, ReportField, XmpImport, default_xmp_map, import_xmp};
use literaw_preset::{
    LoadReport, PresetFile, PresetGroup, ProvenanceSource, WbOverlay, load_preset,
};
use serde_json::{Value, json};

fn document(attrs: &str, elements: &str) -> String {
    format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description {attrs}>{elements}</rdf:Description></rdf:RDF>"#
    )
}

fn import(attrs: &str, elements: &str) -> XmpImport {
    import_xmp(document(attrs, elements).as_bytes(), r"C:\Photos\Màu.xmp").unwrap()
}

fn loaded(result: &XmpImport) -> PresetFile {
    let preset = result.preset.as_ref().unwrap();
    let loaded = load_preset(&serde_json::to_vec(preset).unwrap()).unwrap();
    assert_eq!(loaded.report, LoadReport::default());
    assert_eq!(loaded.file.params, preset.params);
    loaded.file
}

fn field<'a>(fields: &'a [ReportField], name: &str) -> &'a ReportField {
    fields.iter().find(|field| field.crs == name).unwrap()
}

fn sequence(name: &str, points: &[&str]) -> String {
    let mut items = String::new();
    for point in points {
        write!(items, "<rdf:li>{point}</rdf:li>").unwrap();
    }
    format!("<crs:{name}><rdf:Seq>{items}</rdf:Seq></crs:{name}>")
}

// TC-UNIT-PRESET-007
#[test]
fn basic_tone_and_custom_white_balance() {
    let result = import(
        r#"crs:WhiteBalance="Custom" crs:Temperature="5200" crs:Tint="+12"
        crs:Exposure2012="+0.35" crs:Contrast2012="+20" crs:Highlights2012="-60"
        crs:Shadows2012="+40" crs:Whites2012="+10" crs:Blacks2012="-15""#,
        "",
    );
    let preset = loaded(&result);
    assert_eq!(preset.groups, [PresetGroup::Tone, PresetGroup::Wb]);
    assert_eq!(
        preset.params,
        json!({"wb":{"mode":"custom","temp_k":5200,"tint":12},"exposure":{"ev":0.35},
               "tone":{"contrast":20,"highlights":-60,"shadows":40,"whites":10,"blacks":-15}})
    );
    assert_eq!(result.report.mapped.len(), 2);
    field(&result.report.mapped, "Temperature");
    field(&result.report.mapped, "Exposure2012");
    field(&result.report.approximated, "Tint");
    assert_eq!(result.report.coverage, 1.0);
}

// TC-UNIT-PRESET-008
#[test]
fn presence_and_color_sliders() {
    let result = import(
        r#"crs:Texture="+10" crs:Clarity2012="-5" crs:Dehaze="8" crs:Vibrance="15" crs:Saturation="-10""#,
        "",
    );
    assert_eq!(
        loaded(&result).params,
        json!({"presence":{"texture":10,"clarity":-5,"dehaze":8},"vibrance":15,"saturation":-10})
    );
    assert_eq!(result.report.approximated.len(), 5);
}

// TC-UNIT-PRESET-009
#[test]
fn curves_use_normalized_points_and_valid_ordered_splits() {
    let dense: Vec<_> = (0..=17)
        .map(|i| format!("{}, {}", i * 15, i * 12))
        .collect();
    let dense: Vec<_> = dense.iter().map(String::as_str).collect();
    let curves = [
        sequence("ToneCurvePV2012", &["255,255", "64,50", "0,0", "192,210"]),
        sequence("ToneCurvePV2012Red", &["0,0", "255,255"]),
        sequence("ToneCurvePV2012Green", &dense),
        sequence(
            "ToneCurvePV2012Blue",
            &["0,0", "64.001,70", "64,80", "255,255"],
        ),
    ]
    .concat();
    let result = import(
        r#"crs:ParametricShadowSplit="25" crs:ToneCurveName2012="Strong Contrast""#,
        &curves,
    );
    let preset = loaded(&result);
    assert_eq!(
        preset.params["curve"]["rgb"],
        json!([[0.0, 0.0], [0.251, 0.1961], [0.7529, 0.8235], [1.0, 1.0]])
    );
    assert_eq!(preset.params["curve"]["b"][1], json!([0.251, 0.3137]));
    assert!(preset.params["curve"].get("r").is_none());
    assert!(result.report.unsupported.is_empty());
    assert_eq!(result.report.coverage, 1.0);
    let green = preset.params["curve"]["g"].as_array().unwrap();
    assert_eq!(green.len(), 16);
    assert_eq!(green[15][0], json!(1.0));
    assert!((green[15][1].as_f64().unwrap() - 0.8).abs() < 1e-7);
    assert!((green[1][0].as_f64().unwrap() - 1.0 / 15.0).abs() < 1e-4);
    assert!((green[1][1].as_f64().unwrap() - 0.8 / 15.0).abs() < 1e-4);
    assert_eq!(
        preset.params["curve"]["parametric"]["splits"],
        json!([0.25, 0.5, 0.75])
    );

    let result = import(
        r#"crs:ParametricShadowSplit="90" crs:ParametricMidtoneSplit="21" crs:ParametricHighlightSplit="100""#,
        "",
    );
    let preset = loaded(&result);
    let splits = preset.params["curve"]["parametric"]["splits"]
        .as_array()
        .unwrap();
    let numbers: Vec<_> = splits.iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((numbers[0] - 0.45).abs() < 1e-5);
    assert!((numbers[2] - 0.95).abs() < 1e-5);
    assert!(numbers.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(result.report.clamped.len(), 3);

    let result = import(r#"crs:ToneCurveName2012="Strong Contrast""#, "");
    assert!(result.preset.is_none());
    let named = field(&result.report.unsupported, "ToneCurveName2012");
    assert_eq!(
        named.note_key.as_deref(),
        Some("common.xmp_import.note.named_curve")
    );
}

// TC-UNIT-PRESET-010
#[test]
fn all_twenty_four_hsl_fields() {
    let mut attrs = String::new();
    let mut hsl = json!({});
    for (i, band) in [
        "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta",
    ]
    .into_iter()
    .enumerate()
    {
        for (src, dst, value) in [
            ("HueAdjustment", "h", i32::try_from(i).unwrap() + 1),
            ("SaturationAdjustment", "s", i32::try_from(i).unwrap() - 20),
            ("LuminanceAdjustment", "l", i32::try_from(i).unwrap() + 30),
        ] {
            write!(attrs, " crs:{src}{band}=\"{value}\"").unwrap();
            hsl[band.to_ascii_lowercase()][dst] = json!(value);
        }
    }
    let result = import(&attrs, "");
    assert_eq!(loaded(&result).params, json!({"hsl":hsl}));
    assert_eq!(result.report.approximated.len(), 24);
}

// TC-UNIT-PRESET-011
#[test]
fn modern_grading_wins_for_shared_paths() {
    let split = r#"crs:SplitToningShadowHue="20" crs:SplitToningShadowSaturation="15"
        crs:SplitToningHighlightHue="190" crs:SplitToningHighlightSaturation="25"
        crs:SplitToningBalance="-12""#;
    let modern = r#"crs:ColorGradeShadowHue="60" crs:ColorGradeShadowSat="40" crs:ColorGradeShadowLum="-2"
        crs:ColorGradeMidtoneHue="70" crs:ColorGradeMidtoneSat="80" crs:ColorGradeMidtoneLum="9"
        crs:ColorGradeHighlightHue="200" crs:ColorGradeHighlightSat="45" crs:ColorGradeHighlightLum="3"
        crs:ColorGradeGlobalHue="10" crs:ColorGradeGlobalSat="5" crs:ColorGradeGlobalLum="-3"
        crs:ColorGradeBlending="70""#;
    for attrs in [format!("{split} {modern}"), format!("{modern} {split}")] {
        let result = import(&attrs, "");
        assert_eq!(
            loaded(&result).params,
            json!({"grading":{"shadows":{"h":60,"s":40,"l":-2},"mids":{"h":70,"s":80,"l":9},
                "highlights":{"h":200,"s":45,"l":3},"global":{"h":10,"s":5,"l":-3},"blending":70,"balance":-12}})
        );
        assert_eq!(result.report.info.len(), 4);
        assert_eq!(
            field(&result.report.info, "SplitToningShadowHue")
                .note_key
                .as_deref(),
            Some("common.xmp_import.note.split_toning_overridden")
        );
    }
    assert_eq!(
        loaded(&import(split, "")).params,
        json!({"grading":{"shadows":{"h":20,"s":15},"highlights":{"h":190,"s":25},"balance":-12}})
    );
}

// TC-UNIT-PRESET-012
#[test]
fn detail_effects_optics_grayscale_and_unsupported_fields() {
    let result = import(
        r#"crs:Sharpness="40" crs:SharpenRadius="1.5" crs:LuminanceSmoothing="10"
        crs:GrainSize="25" crs:GrainFrequency="40" crs:PostCropVignetteAmount="-20"
        crs:PostCropVignetteHighlightContrast="30" crs:PostCropVignetteStyle="1"
        crs:ConvertToGrayscale="True" crs:Saturation="20" crs:LensProfileEnable="1"
        crs:CameraProfile="Camera" crs:RedHue="12" crs:LensManualDistortionAmount="3""#,
        r#"<crs:Look rdf:parseType="Resource"><crs:Name>Example look</crs:Name><crs:Table_1>opaque</crs:Table_1></crs:Look><crs:MaskGroupBasedCorrections/>"#,
    );
    let preset = loaded(&result);
    assert_eq!(
        preset.params,
        json!({"sharpen":{"amount":40,"radius":1.5},"denoise":{"luma":10},"saturation":-100,
            "effects":{"grain":{"size":25,"roughness":60},"vignette":{"amount":-20,"highlights":30}},
            "lens":{"enable":true}})
    );
    assert!(preset.groups.contains(&PresetGroup::Optics));
    assert!(PresetGroup::Optics.opt_in());
    let style = field(&result.report.approximated, "PostCropVignetteStyle");
    assert!(style.target.is_none());
    assert_eq!(
        style.note_key.as_deref(),
        Some("common.xmp_import.note.vignette_style_fixed")
    );
    for name in [
        "CameraProfile",
        "RedHue",
        "LensManualDistortionAmount",
        "MaskGroupBasedCorrections",
    ] {
        field(&result.report.unsupported, name);
    }
    assert_eq!(
        field(&result.report.unsupported, "Look").detail.as_deref(),
        Some("Example look")
    );
    let false_flag = import(r#"crs:ConvertToGrayscale="False" crs:Saturation="20""#, "");
    assert_eq!(loaded(&false_flag).params, json!({"saturation":20}));
    assert_eq!(false_flag.report.coverage, 1.0);
    let invalid = import(r#"crs:PostCropVignetteStyle="NaN""#, "");
    assert!(invalid.preset.is_none());
    field(&invalid.report.invalid, "PostCropVignetteStyle");
}

// TC-UNIT-XMP-003
#[test]
fn partial_overlay_keeps_other_parameters_and_quantizes_integers() {
    let result = import(
        r#"crs:Exposure2012="+0.35" crs:HueAdjustmentOrange="-12.5""#,
        "",
    );
    let preset = loaded(&result);
    assert_eq!(preset.groups, [PresetGroup::Tone, PresetGroup::Color]);
    assert_eq!(
        preset.params,
        json!({"exposure":{"ev":0.35},"hsl":{"orange":{"h":-13}}})
    );
    assert!(preset.params["hsl"]["orange"]["h"].is_i64());

    let current = DevelopParams::default();
    let mut expected = serde_json::to_value(&current).unwrap();
    expected["exposure"]["ev"] = json!(0.35_f32);
    expected["hsl"]["orange"]["h"] = json!(-13);
    let mut store = ParamStore::new(current, SourceKind::Raw);
    store
        .apply_merge_patch(&preset.params, None, None, ChangeSource::Preset)
        .unwrap();
    assert_eq!(serde_json::to_value(store.get()).unwrap(), expected);
}

// TC-UNIT-XMP-004
#[test]
fn white_balance_modes_relative_defaults_and_coverage() {
    let relative = import(r#"crs:IncrementalTemperature="+20""#, "");
    let preset = loaded(&relative);
    let wb: WbOverlay = serde_json::from_value(preset.params["wb"].clone()).unwrap();
    let WbOverlay::Relative { relative } = wb else {
        panic!("expected relative WB")
    };
    assert_eq!(relative.temp_mired_delta, -60.0);
    assert_eq!(relative.tint_delta, 0);
    assert_eq!(preset.groups, [PresetGroup::Wb]);

    let relative = import(r#"crs:IncrementalTint="-200""#, "");
    assert_eq!(
        loaded(&relative).params,
        json!({"wb":{"relative":{"temp_mired_delta":0.0,"tint_delta":-150}}})
    );
    assert_eq!(relative.report.clamped.len(), 1);

    let as_shot = import(
        r#"crs:WhiteBalance="As Shot" crs:Temperature="5300" crs:Tint="12"
        crs:IncrementalTint="2" crs:Exposure2012="1""#,
        "",
    );
    assert_eq!(loaded(&as_shot).params, json!({"exposure":{"ev":1.0}}));
    assert_eq!(as_shot.report.coverage, 1.0);

    let auto = import(
        r#"crs:WhiteBalance="Auto" crs:IncrementalTemperature="+20""#,
        "",
    );
    assert_eq!(loaded(&auto).params, json!({"wb":{"mode":"auto"}}));
    let named = import(
        r#"crs:WhiteBalance="Daylight" crs:Temperature="50000.9"
        crs:Tint="-151" crs:IncrementalTint="22""#,
        "",
    );
    assert_eq!(
        loaded(&named).params,
        json!({"wb":{"mode":"custom","temp_k":50000,"tint":-150}})
    );
    assert_eq!(named.report.clamped.len(), 2);

    let unsupported = import(r#"crs:WhiteBalance="Daylight""#, "");
    assert!(unsupported.preset.is_none());
    field(&unsupported.report.unsupported, "WhiteBalance");
    assert_eq!(unsupported.report.coverage, 0.0);
}

// TC-UNIT-XMP-005
#[test]
fn invalid_clamped_unknown_and_metadata() {
    let raw = "đ".repeat(100);
    let attrs = format!(
        r#"crs:Clarity2012="250" crs:Texture="NaN" crs:Shadows2012="1e2" crs:FutureField2030="{raw}"
        crs:UUID="source-uuid" crs:Copyright="Example" crs:ProcessVersion="15.3""#
    );
    let names = r#"<crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Fallback</rdf:li><rdf:li xml:lang="en">Color</rdf:li><rdf:li xml:lang="vi">Màu</rdf:li></rdf:Alt></crs:Name><crs:Description>Diễn giải</crs:Description>"#;
    let result = import(&attrs, names);
    let preset = loaded(&result);
    assert_eq!(preset.params, json!({"presence":{"clarity":100}}));
    assert_eq!(result.report.process_version.as_deref(), Some("15.3"));
    assert_eq!(field(&result.report.clamped, "Clarity2012").value, "250");
    assert_eq!(
        field(&result.report.clamped, "Clarity2012")
            .detail
            .as_deref(),
        Some("100")
    );
    assert_eq!(result.report.invalid.len(), 2);
    assert_eq!(
        field(&result.report.unknown, "FutureField2030")
            .value
            .chars()
            .count(),
        64
    );
    assert_eq!(preset.extra["xmp_unknown"]["FutureField2030"], raw);
    assert_eq!(preset.extra["xmp_file_name"], "Màu.xmp");
    assert_eq!(preset.extra["xmp_copyright"], "Example");
    assert_eq!(preset.extra["xmp_uuid"], "source-uuid");
    assert_eq!(preset.extra["xmp_accuracy"], "normal");
    assert_eq!(preset.extra["xmp_unsupported_count"], 0);
    assert_eq!(preset.provenance.source, ProvenanceSource::ImportXmp);
    assert_eq!(
        serde_json::to_value(preset.name).unwrap(),
        json!({"vi":"Màu","en":"Color"})
    );
    assert_eq!(
        serde_json::to_value(preset.description).unwrap(),
        json!({"vi":"Diễn giải"})
    );

    let equivalent = document("", "<crs:Exposure2012>1</crs:Exposure2012>");
    let from_element = import_xmp(equivalent.as_bytes(), "other.xmp").unwrap();
    let from_attr = import(r#"crs:Exposure2012="1""#, "");
    assert_eq!(
        from_element.preset.unwrap().id,
        from_attr.preset.unwrap().id
    );
}

// TC-UNIT-XMP-006
#[test]
fn legacy_process_and_common_set_coverage() {
    assert_eq!(default_xmp_map().unwrap().common_set.len(), 68);
    let old = import(
        r#"crs:ProcessVersion="5.7" crs:Exposure="1" crs:FillLight="20""#,
        "",
    );
    assert!(old.preset.is_none());
    assert_eq!(old.report.accuracy, Accuracy::Low);
    assert_eq!(old.report.unsupported.len(), 2);
    assert_eq!(
        field(&old.report.unsupported, "Exposure")
            .note_key
            .as_deref(),
        Some("common.xmp_import.note.legacy_process")
    );
    let mixed = import(
        r#"crs:ProcessVersion="5.7" crs:Exposure="1" crs:Exposure2012="2"
        crs:CameraProfile="Example" crs:WhiteBalance="As Shot" crs:FutureField="a""#,
        "<crs:Exposure2012>3</crs:Exposure2012>",
    );
    let preset = loaded(&mixed);
    assert_eq!(preset.params, json!({"exposure":{"ev":3.0}}));
    assert_eq!(mixed.report.accuracy, Accuracy::Normal);
    assert_eq!(mixed.report.coverage, 0.5);
    assert_eq!(mixed.report.mapped.len(), 1);
    field(&mixed.report.info, "Exposure2012");
    let profile_only = import(r#"crs:CameraProfile="Example""#, "");
    assert!(profile_only.preset.is_none());
    assert_eq!(profile_only.report.coverage, 0.0);
    assert_eq!(
        serde_json::to_value(&profile_only.report).unwrap()["unsupported"][0]["crs"],
        Value::from("CameraProfile")
    );
}
