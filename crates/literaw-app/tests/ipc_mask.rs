//! T-M01-10: `mask_*` atomicity, History/autosave, stroke budget and merge (REQ-M01-15, -16, -18).
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(clippy::cast_precision_loss)] // small pixel and point counts

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::events::DevMaskState;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::compare::SourceFrame;
use literaw_core::graph::Roi;
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer};
use literaw_core::params::SourceKind;
use literaw_core::params::mask::{RasterData, STROKE_BUDGET_MAX, Stroke, UvO};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use serde_json::{Value, json};

struct Fixture {
    dir: PathBuf,
    image: PathBuf,
    writer: Arc<SidecarWriter>,
    session: Arc<EditSession>,
    events: Arc<Mutex<Vec<DevMaskState>>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-m01-10-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = dir.join("IMG_0001.RAF");
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let view = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &image,
            source: SourceInfo {
                filename: "IMG_0001.RAF".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (view, 1),
            stamp: "20261228T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let session = sessions.get("s1").unwrap();
    session.set_source_frame(SourceFrame {
        size: (6000, 4000),
        exif: 1,
        focal_35mm: None,
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    session.watch_masks(move |e| sink.lock().unwrap().push(e));
    Fixture {
        dir,
        image,
        writer,
        session,
        events,
    }
}

fn radial() -> Value {
    json!({"type":"radial","c":[0.5,0.5],"rx":0.2,"ry":0.1,"angle_deg":0.0,"edge":0.5})
}

fn brush() -> Value {
    json!({"r":0.02,"feather":0.5,"flow":1.0,"density":1.0})
}

fn reason(err: &IpcError) -> String {
    match err.params.as_ref().and_then(|p| p.get("reason")) {
        Some(ParamValue::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

fn max(err: &IpcError) -> Option<f64> {
    match err.params.as_ref().and_then(|p| p.get("max")) {
        Some(ParamValue::Num(n)) => Some(*n),
        _ => None,
    }
}

fn masks(s: &EditSession) -> Vec<Value> {
    s.params().params.0["masks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn draw(s: &EditSession, mask: &str, y: f32) {
    let id = s.mask_stroke_begin(mask, None, &brush()).unwrap().stroke_id;
    s.mask_stroke_append(&id, &[[600.0, y, 1.0, 0.0], [3000.0, y, 1.0, 8.0]])
        .unwrap();
    s.mask_stroke_append(&id, &[[5400.0, y + 200.0, 1.0, 16.0]])
        .unwrap();
    s.mask_stroke_end(&id).unwrap();
}

// TC-INT-MASK-001
#[test]
fn invalid_commands_change_nothing() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&radial()).unwrap().mask_id;
    let check = |err: IpcError| {
        assert!(
            matches!(err.code, ErrorCode::InvalidArg | ErrorCode::NotFound),
            "{err:?}"
        );
        assert_eq!(s.version(), 1);
        assert_eq!(s.history_list().entries.len(), 1);
    };
    // `radial.rx = NaN` reaches JSON as `null`.
    check(s.mask_update(&id, &json!({"rx": f64::NAN})).unwrap_err());
    check(s.mask_update(&id, &json!({"rx": 5.0})).unwrap_err());
    check(s.mask_update(&id, &json!({"rx": "wide"})).unwrap_err());
    check(s.mask_update(&id, &json!({"id": "m9"})).unwrap_err());
    check(s.mask_update(&id, &json!({"p0": [0, 0]})).unwrap_err());
    check(s.mask_update("m99", &json!({"invert": true})).unwrap_err());
    check(s.mask_set_adjust(&id, &json!({"nope": 1})).unwrap_err());
    check(s.mask_set_adjust(&id, &json!({"exposure": 9})).unwrap_err());
    check(s.mask_create(&json!({"type": "ai"})).unwrap_err());
    check(s.mask_component_delete(&id, "c9").unwrap_err());
    check(s.mask_reorder(&id, 1).unwrap_err());
    check(s.mask_rename(&id, &"x".repeat(65)).unwrap_err());
    // Not a brush.
    check(s.mask_stroke_begin(&id, None, &brush()).unwrap_err());
    check(s.mask_stroke_end("s1/77").unwrap_err());

    for _ in 0..15 {
        let mut c = radial();
        c["op"] = json!("subtract");
        s.mask_component_add(&id, &c).unwrap();
    }
    for _ in 0..31 {
        s.mask_create(&radial()).unwrap();
    }
    let version = s.version();
    let mut c = radial();
    c["op"] = json!("add");
    let err = s.mask_component_add(&id, &c).unwrap_err();
    assert_eq!(max(&err), Some(15.0));
    let err = s.mask_create(&radial()).unwrap_err();
    assert_eq!(max(&err), Some(32.0));
    let err = s.mask_duplicate(&id).unwrap_err();
    assert_eq!(max(&err), Some(32.0));
    assert_eq!(s.version(), version);
}

// TC-INT-MASK-001
#[test]
fn stroke_limits() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&json!({"type":"brush"})).unwrap().mask_id;
    let stroke = s.mask_stroke_begin(&id, None, &brush()).unwrap().stroke_id;
    let call: Vec<[f32; 4]> = (0..256).map(|i| [i as f32, 10.0, 1.0, 0.0]).collect();
    let err = s
        .mask_stroke_append(&stroke, &[call.clone(), vec![call[0]]].concat())
        .unwrap_err();
    assert_eq!(max(&err), Some(256.0));
    for _ in 0..16 {
        s.mask_stroke_append(&stroke, &call).unwrap();
    }
    let err = s.mask_stroke_append(&stroke, &call[..1]).unwrap_err();
    assert_eq!(max(&err), Some(4096.0));
    let err = s
        .mask_brush_stroke(
            &id,
            None,
            &json!({"r":0.02,"feather":0.5,"flow":1.0,"density":1.0,"pts":"lrs1:AA"}),
        )
        .unwrap_err();
    assert_eq!(reason(&err), "stroke_decode");
    s.mask_stroke_cancel(&stroke).unwrap();
    assert!(s.mask_stroke_end(&stroke).is_err());
    assert_eq!(s.version(), 1);
}

// TC-INT-MASK-004
#[test]
fn one_history_entry_per_stroke_and_handles_coalesce() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&json!({"type":"brush"})).unwrap().mask_id;
    for y in [500.0, 1500.0, 2500.0] {
        draw(s, &id, y);
    }
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(masks(s)[0]["strokes"].as_array().unwrap().len(), 1);

    let radial_id = s.mask_create(&radial()).unwrap().mask_id;
    let before = s.history_list().head;
    for i in 1..=20 {
        s.mask_update(
            &radial_id,
            &json!({"c":[0.5 + f64::from(i) * 0.01, 0.5], "rx": 0.3}),
        )
        .unwrap();
    }
    let history = s.history_list();
    assert_eq!(history.head, before + 1);
    let labels: Vec<&str> = history
        .entries
        .iter()
        .map(|e| e.label_key.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "common.history.mask_add",
            "common.history.mask_edit",
            "common.history.mask_add",
            "common.history.mask_edit",
        ]
    );

    // Autosave: the document on disk holds the masks.
    f.writer
        .flush(&f.image, std::time::Duration::from_secs(5))
        .unwrap();
    let doc: Value =
        serde_json::from_slice(&std::fs::read(sidecar_path(&f.image)).unwrap()).unwrap();
    assert_eq!(doc["masks"].as_array().unwrap().len(), 2);
}

// TC-INT-MASK-004: separate commands never merge into one entry.
#[test]
fn discrete_commands_do_not_coalesce() {
    let f = fixture();
    let s = &f.session;
    let a = s.mask_create(&radial()).unwrap().mask_id;
    let b = s.mask_create(&radial()).unwrap().mask_id;
    let copy = s.mask_duplicate(&a).unwrap().mask_id;
    s.mask_reorder(&copy, 0).unwrap();
    s.mask_delete(&b).unwrap();
    assert_eq!(s.history_list().entries.len(), 5);
    let ids: Vec<Value> = masks(s).iter().map(|m| m["id"].clone()).collect();
    assert_eq!(ids, [json!(copy), json!(a)]);
}

fn filler(bytes: usize) -> Value {
    let pts = format!("lrs1:{}", "A".repeat(31_995));
    let stroke = json!({"r":0.01,"feather":0.0,"flow":1.0,"density":1.0,"pts":pts});
    let mut strokes = vec![stroke; bytes / 32_000];
    let mut last = strokes[0].clone();
    last["pts"] = json!("A".repeat(bytes % 32_000));
    strokes.push(last);
    json!([{"id":"m1","type":"brush","strokes":strokes}])
}

// TC-INT-MASK-005
#[test]
fn stroke_budget() {
    let f = fixture();
    let s = &f.session;
    let last = || f.events.lock().unwrap().last().cloned().unwrap();

    s.set_params(
        &json!({"masks": filler(1_677_722)}),
        None,
        Some("1_677_722".into()),
    )
    .unwrap();
    assert_eq!(last().stroke_bytes, 1_677_722);
    assert!(last().budget_warn);

    s.set_params(
        &json!({"masks": filler(2_202_010)}),
        None,
        Some("2_202_010".into()),
    )
    .unwrap();
    assert!(last().stroke_bytes as usize > STROKE_BUDGET_MAX);
    let version = s.version();
    let err = s.mask_stroke_begin("m1", None, &brush()).unwrap_err();
    assert_eq!(reason(&err), "stroke_budget");
    let err = s
        .mask_brush_stroke(
            "m1",
            None,
            &json!({"r":0.02,"feather":0.5,"flow":1.0,"density":1.0,"pts":"lrs1:AAEAAAAA"}),
        )
        .unwrap_err();
    assert_eq!(reason(&err), "stroke_budget");
    assert_eq!(s.version(), version);

    s.undo().unwrap();
    assert_eq!(last().stroke_bytes, 1_677_722);
    s.mask_stroke_begin("m1", None, &brush()).unwrap();
}

/// The whole O frame on a `w`×`h` grid.
struct OFrame([u32; 2], [u32; 2]);

impl CoordMap for OFrame {
    fn s_to_o(&self, _level: u8, px: [f32; 2]) -> UvO {
        [px[0] / self.1[0] as f32, px[1] / self.1[1] as f32]
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        self.0
    }
}

fn alpha(component: &Value) -> Vec<u16> {
    let strokes: Vec<Stroke> =
        serde_json::from_value(component.get("strokes").cloned().unwrap_or(json!([]))).unwrap();
    let raster: Option<RasterData> = component
        .get("raster")
        .map(|r| serde_json::from_value(r.clone()).unwrap());
    CpuStrokes {
        base: raster.as_ref(),
    }
    .rasterize(
        &strokes,
        RenderRegion {
            level: 2,
            x: 0,
            y: 0,
            w: 1500,
            h: 1000,
        },
        &OFrame([6000, 4000], [1500, 1000]),
        None,
    )
    .unwrap()
}

// TC-INT-MASK-005
#[test]
fn merge_strokes_keeps_the_shape_and_undoes() {
    let f = fixture();
    let s = &f.session;
    let id = s.mask_create(&json!({"type":"brush"})).unwrap().mask_id;
    draw(s, &id, 1000.0);
    draw(s, &id, 2400.0);
    let vector = masks(s)[0].clone();

    s.mask_merge_strokes(&id, None).unwrap();
    let merged = masks(s)[0].clone();
    assert_eq!(merged["type"], "brush");
    assert!(merged["strokes"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(merged["raster"]["w"], 1500);
    assert_eq!(f.events.lock().unwrap().last().unwrap().stroke_bytes, 0);

    let (a, b) = (alpha(&vector), alpha(&merged));
    let on = |v: u16| v >= 32_768;
    let both = a.iter().zip(&b).filter(|&(&a, &b)| on(a) && on(b)).count();
    let any = a.iter().zip(&b).filter(|&(&a, &b)| on(a) || on(b)).count();
    assert!(any > 0 && both as f64 / any as f64 >= 0.99, "{both}/{any}");

    s.undo().unwrap();
    assert_eq!(masks(s)[0], vector);
}
