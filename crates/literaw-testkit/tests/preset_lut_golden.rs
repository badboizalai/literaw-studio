//! SPEC-L01 AC-L01-12: render the imported 33³ LUT against direct application.
#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::sync::Arc;

use literaw_color::measure::{Mt0, image_stats};
use literaw_core::library::luts::LutLibrary;
use literaw_core::nodes::look::{LookResolved, encode::InputSpace};
use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SkinProtectScope, SourceKind};
use literaw_io::lut::{LutInputSpace, cube, lutbin};
use literaw_preset::{import_lut_asset, load_preset};
use serde_json::json;

// TC-GOLD-PRESET-002
#[test]
fn preset_lut_matches_direct_application() {
    let mut src = String::from("LUT_3D_SIZE 33\n");
    for b in 0..33 {
        for g in 0..33 {
            for r in 0..33 {
                writeln!(src, "0.{b:02} 0.{g:02} 0.{r:02}").unwrap();
            }
        }
    }
    let src = src.as_bytes();
    let mut preset = load_preset(
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "id": "embedded_lut",
            "version": "1.0.0",
            "name": {"vi": "LUT"},
            "amount_default": 100,
            "groups": ["look"],
            "params_schema_version": 2,
            "params": {"look": {"lut_id": "pack_lut", "amount": 100}},
            "assets": {"lut": {
                "file": "assets/look.cube",
                "sha256": "580fccf26ba2ac638ce4bca6066ae4fdd43d525da8e2f608c5ea08b153bb672f",
                "input_space": "display_rec709_g24",
                "license": "CC0-1.0"
            }}
        }))
        .unwrap(),
    )
    .unwrap()
    .file;
    let dir = tempfile::tempdir().unwrap();
    let library = LutLibrary::open(dir.path()).unwrap();
    let id = import_lut_asset(&mut preset, src, &library)
        .unwrap()
        .unwrap();
    let mut store = ParamStore::new(
        DevelopParams::defaults_for(SourceKind::Raw),
        SourceKind::Raw,
    );
    store
        .apply_merge_patch(&preset.params, None, None, ChangeSource::Preset)
        .unwrap();
    let (from_preset, missing) = LookResolved::from_look(&store.get().look, |lookup_id| {
        assert_eq!(lookup_id, id);
        let (lut, space) = lutbin::decode(&library.read_lutbin(lookup_id).unwrap()).unwrap();
        assert_eq!(space, LutInputSpace::DisplayRec709G24);
        assert_eq!(lut.lut3d.as_ref().unwrap().size, 33);
        Some((Arc::new(lut), InputSpace::DisplayRec709G24))
    });
    assert!(missing.is_empty());
    let direct = LookResolved {
        chain: vec![(
            Arc::new(cube::parse(src).unwrap()),
            InputSpace::DisplayRec709G24,
        )],
        amount: 1.0,
        skin_protect: 0.0,
        skin_scope: SkinProtectScope::Lut,
    };

    let mt = Mt0::new().unwrap();
    let chart: Vec<_> = (1..=8u8)
        .flat_map(|r| (1..=8u8).map(move |g| [f32::from(r) / 8.0, f32::from(g) / 8.0, 0.18]))
        .collect();
    let render = |look: &LookResolved| -> Vec<_> {
        chart
            .iter()
            .map(|&px| mt.mt1(look.apply(px, None)))
            .collect()
    };
    let stats = image_stats(&render(&from_preset), &render(&direct), None);
    eprintln!("TC-GOLD-PRESET-002 max ΔE00 = {:.6}", stats.max);
    assert!(stats.max <= 0.05, "{stats:?}");
}
