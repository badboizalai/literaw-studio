#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

fn run(format: &str, labels: &Value, preds: &Value, capability: &str) -> (i32, Value) {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let temp = std::env::temp_dir().join(format!(
        "literaw-parse-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&temp).unwrap();
    fs::write(temp.join("labels.json"), labels.to_string()).unwrap();
    fs::write(temp.join("preds.json"), preds.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_literaw-eval"))
        .current_dir(&temp)
        .args([
            "parse",
            "--set",
            "labels.json",
            "--preds",
            "preds.json",
            "--out",
            "reports",
            "--format",
            format,
            "--capability",
            capability,
            "--provider",
            "cpu",
            "--date",
            "2026-12-26",
        ])
        .output()
        .unwrap();
    let report = fs::read_to_string(temp.join("reports/bias-m04-2026-12-26.json"));
    if let Ok(report) = &report {
        let md = fs::read_to_string(temp.join("reports/bias-m04-2026-12-26.md")).unwrap();
        for contents in [report, &md] {
            for private in [
                "private-image",
                "private-person",
                "labels.json",
                "preds.json",
            ] {
                assert!(!contents.contains(private));
            }
        }
    }
    fs::remove_dir_all(temp).unwrap();
    let report =
        report.unwrap_or_else(|err| panic!("{err}: {}", String::from_utf8_lossy(&output.stderr)));
    (
        output.status.code().unwrap(),
        serde_json::from_str(&report).unwrap(),
    )
}

fn grid(w: usize, planes: Value) -> Value {
    json!({"width":w,"height":1,"planes":planes})
}

fn prediction(id: &str, mask: Value, full: Value) -> Value {
    json!({"image_id":id,"mask_res":mask,"full_res":full})
}

fn near(actual: &Value, expected: f64) {
    let actual = actual.as_f64().unwrap();
    assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
}

// TC-UNIT-PARSE-008
#[test]
fn synthetic_metrics_use_r8_trimap_and_resolution_specific_boundary_tolerance() {
    let labels = json!({"images":[{
        "image_id":"private-image","person_id":"private-person","monk":2,
        "labels":grid(5, json!({
            "face_skin":[255,128,0,0,0],"eye_l":[0,0,255,0,255],"brow_l":[0,0,255,0,0],
            "hair_fg":[255,0,0,0,0],"hair_unknown":[0,255,255,0,0],
            "hair_alpha":[0,127,128,255,255]
        }))
    }]});
    let pred = grid(
        5,
        json!({"face_skin":[255,127,128,0,0],"hair":[0,0,255,0,0],
        "eye_l":[0,0,255,0,255]}),
    );
    let preds = json!({"capability":"full","provider":"cpu","images":[prediction("private-image",pred.clone(),pred)]});
    let (_, report) = run("internal", &labels, &preds, "full");
    let mask = &report["overall"]["mask_res"];
    let full = &report["overall"]["full_res"];
    near(&mask["classes"]["face_skin"]["iou"]["estimate"], 1.0 / 3.0);
    near(
        &mask["classes"]["face_skin"]["soft_iou"]["estimate"],
        382.0 / 511.0,
    );
    near(&mask["leakage"]["estimate"], 0.5);
    near(&mask["parts_miou"]["estimate"], 0.5);
    near(&mask["classes"]["hair"]["iou"]["estimate"], 0.5);
    near(
        &mask["classes"]["hair"]["soft_iou"]["estimate"],
        128.0 / 637.0,
    );
    near(
        &mask["classes"]["hair"]["boundary_f"]["estimate"],
        2.0 / 3.0,
    );
    near(&full["classes"]["hair"]["boundary_f"]["estimate"], 1.0);
    assert_eq!(report["monk"]["1-3"]["status"], "không đủ dữ liệu");
    assert_eq!(report["monk"]["1-3"]["people"], 1);
}

// TC-UNIT-PARSE-008
#[test]
fn annotation_imports_rasterize_polygons_and_use_the_same_pixel_centers() {
    let metadata = json!({"person_id":"private-person","monk":5});
    let cvat = json!({
        "images":[{"id":1,"file_name":"private-image.png","width":4,"height":1,"attributes":metadata}],
        "categories":[{"id":1,"name":"face_skin"}],
        "annotations":[{"image_id":1,"category_id":1,"segmentation":[[0,0,2,0,2,1,0,1]]}]
    });
    let studio = json!([{
        "data":{"image_id":"private-image","person_id":"private-person","monk":5},
        "annotations":[{"result":[{"type":"polygonlabels","original_width":4,"original_height":1,
            "value":{"polygonlabels":["face_skin"],"points":[[0,0],[50,0],[50,100],[0,100]]}}]}]
    }]);
    let preds = json!({"capability":"basic","provider":"cpu","images":[prediction("private-image",
        grid(2,json!({"face_skin":[255,0]})),grid(4,json!({"face_skin":[255,255,0,0]})))]});
    let (code, a) = run("cvat", &cvat, &preds, "basic");
    assert_eq!(code, 3);
    let (_, b) = run("label-studio", &studio, &preds, "basic");
    assert_eq!(a, b);
    for res in ["mask_res", "full_res"] {
        near(
            &a["overall"][res]["classes"]["face_skin"]["iou"]["estimate"],
            1.0,
        );
    }
}

// TC-UNIT-PARSE-008
#[test]
fn repeated_images_count_once_per_person_and_gap_blocks_automatic_use() {
    let mut labels = Vec::new();
    let mut preds = Vec::new();
    for monk in [2, 5, 7, 9] {
        for i in 0..60 {
            let id = format!("{monk}-{i}");
            labels.push(json!({
                "image_id":id,"person_id":format!("{monk}-{}",i/2),"monk":monk,"lighting":"low",
                "labels":grid(5,json!({"face_skin":[255,255,255,255,255]}))
            }));
            let pred = if monk == 9 && i < 20 {
                grid(5, json!({"face_skin":[255,255,255,255,0]}))
            } else {
                grid(5, json!({"face_skin":[255,255,255,255,255]}))
            };
            preds.push(prediction(&id, pred.clone(), pred));
        }
    }
    let labels = json!({"images":labels});
    let preds = json!({"capability":"basic","provider":"cpu","images":preds});
    let (code, report) = run("internal", &labels, &preds, "basic");
    assert_eq!(code, 2);
    assert_eq!(report["monk"]["8-10"]["people"], 30);
    assert_eq!(report["slices"]["lighting"]["low"]["people"], 120);
    let estimate = &report["monk"]["8-10"]["full_res"]["classes"]["face_skin"]["iou"];
    near(&estimate["estimate"], 14.0 / 15.0);
    assert!(estimate["ci95"][0].as_f64().unwrap() < 14.0 / 15.0);
    assert!(estimate["ci95"][1].as_f64().unwrap() > 14.0 / 15.0);
    near(&report["bias"]["full_res"]["face_skin"]["gap"], 1.0 / 15.0);
    assert_eq!(report["gate"]["verdict"], "fail");
    assert_eq!(report["gate"]["design_target"], "fail");
}

// TC-UNIT-PARSE-008
#[test]
fn brush_exports_keep_the_r8_alpha_and_coco_runs_use_column_major_order() {
    // Label Studio RGBA8 header: 16 bytes, 8-bit words, run widths [3, 4, 8, 16].
    // One 8-byte repeated run of 255 and one 8-byte repeated run of zero.
    let bits = concat!(
        "00000000000000000000000000010000",
        "00111",
        "0011",
        "0011",
        "0111",
        "1111",
        "100011111111111",
        "100011100000000",
        "0"
    );
    let brush: Vec<u8> = bits
        .as_bytes()
        .chunks(8)
        .map(|bytes| u8::from_str_radix(std::str::from_utf8(bytes).unwrap(), 2).unwrap())
        .collect();
    let studio = json!([{
        "data":{"image_id":"private-image","person_id":"private-person","monk":5},
        "annotations":[{"result":[{"type":"brushlabels","original_width":2,"original_height":2,
            "value":{"brushlabels":["face_skin"],"rle":brush}}]}]
    }]);
    let mut cvat = json!({
        "images":[{"id":1,"file_name":"private-image.png","width":2,"height":2,
            "attributes":{"person_id":"private-person","monk":"5"}}],
        "categories":[{"id":1,"name":"face_skin"}],
        "annotations":[{"image_id":1,"category_id":1,"segmentation":{"size":[2,2],"counts":[0,1,1,1,1]}}]
    });
    let grid = json!({"width":2,"height":2,"planes":{"face_skin":[255,255,0,0]}});
    let preds = json!({"capability":"basic","provider":"cpu","images":[prediction("private-image",grid.clone(),grid)]});
    let (_, studio) = run("label-studio", &studio, &preds, "basic");
    let (_, plain) = run("cvat", &cvat, &preds, "basic");
    cvat["annotations"][0]["segmentation"]["counts"] = json!("01100");
    let (_, compressed) = run("cvat", &cvat, &preds, "basic");
    assert_eq!(studio, plain);
    assert_eq!(plain, compressed);
    near(
        &plain["overall"]["full_res"]["classes"]["face_skin"]["iou"]["estimate"],
        1.0,
    );
}

// TC-UNIT-PARSE-008
#[test]
fn gate_and_design_target_have_separate_monk_gap_thresholds() {
    let mut labels = Vec::new();
    let mut preds = Vec::new();
    let mut face = vec![255; 25];
    face.extend([0; 5]);
    let mut truth = serde_json::Map::new();
    truth.insert("face_skin".into(), json!(face));
    for (i, class) in ["eyes", "iris", "brows", "lips", "mouth_inner", "teeth"]
        .into_iter()
        .enumerate()
    {
        let mut pixels = vec![0u8; 30];
        pixels[25 + i % 5] = 255;
        truth.insert(class.into(), json!(pixels));
    }
    for monk in [1, 4, 6, 8] {
        for i in 0..50 {
            let id = format!("{monk}-{i}");
            labels.push(json!({"image_id":id,"person_id":id,"monk":monk,
                "labels":grid(30, json!(truth))}));
            let mut pred = truth.clone();
            if monk == 8 {
                pred["face_skin"][0] = json!(0);
            }
            let pred = grid(30, json!(pred));
            preds.push(prediction(&id, pred.clone(), pred));
        }
    }
    let labels = json!({"images":labels});
    let preds = json!({"capability":"basic","provider":"cpu","images":preds});
    let (code, report) = run("internal", &labels, &preds, "basic");
    assert_eq!(code, 0);
    assert_eq!(report["gate"]["verdict"], "pass");
    assert_eq!(report["gate"]["design_target"], "fail");
    near(&report["bias"]["full_res"]["face_skin"]["gap"], 0.04);
}
