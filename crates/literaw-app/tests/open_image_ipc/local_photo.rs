//! Face retouch with the real ONNX models on a local photo. Prints numbers only: never the file
//! name or any pixel. The photo is copied into a temporary folder that is deleted afterwards.

use super::*;
use literaw_ai::face::{BlazeFaceShort, FaceLandmarks478};
use literaw_ai::registry::Policy;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const LONG: Duration = Duration::from_mins(15);
const LOCK: &str = include_str!("../../../../models/models.lock.json");

/// The repo lock with the licence gate lifted for the test (the shipped lock refuses every model),
/// and the `(source, <id>/<version>/<file>)` fp32 ONNX files found in `source/<id>/`.
/// The two face models are always lifted, so a missing file reads as `E_MODEL_REQUIRED`.
fn models(source: &Path) -> (Vec<u8>, Vec<(PathBuf, PathBuf)>) {
    let mut lock: Value = serde_json::from_str(LOCK).unwrap();
    let mut files = Vec::new();
    for entry in lock["models"].as_array_mut().unwrap() {
        let id = entry["id"].as_str().unwrap().to_owned();
        let version = entry["version"].as_str().unwrap().to_owned();
        let file = (entry["files"].as_array().unwrap().iter())
            .find(|f| f["format"] == "onnx" && f["precision"] == "fp32")
            .cloned();
        let mut present = false;
        if let Some(file) = file {
            let name = file["name"].as_str().unwrap();
            let from = source.join(&id).join(name);
            if let Ok(bytes) = fs::read(&from) {
                let mut actual = String::new();
                for b in Sha256::digest(&bytes) {
                    let _ = std::fmt::Write::write_fmt(&mut actual, format_args!("{b:02x}"));
                }
                assert_eq!(
                    file["sha256"], actual,
                    "sha256 differs from the lock: {name}"
                );
                files.push((from, Path::new(&id).join(&version).join(name)));
                present = true;
            }
        }
        println!("model {id}: file present = {present}");
        if present || id == BlazeFaceShort::MODEL_ID || id == FaceLandmarks478::MODEL_ID {
            entry["ship"] = json!(true);
            entry["verdict"] = json!("GREEN");
        }
    }
    (serde_json::to_vec(&lock).unwrap(), files)
}

fn job(fx: &Fixture, id: &Value) -> Value {
    loop {
        match fx.exports.recv_timeout(LONG).unwrap() {
            JobEvent::Done(done) if done.job_id.0 == *id => return done.summary,
            JobEvent::Failed(failed) if failed.job_id.0 == *id => {
                panic!("job failed: {}", failed.error.code.as_str());
            }
            _ => {}
        }
    }
}

fn invoke(fx: &Fixture, cmd: &str, args: Value) -> Value {
    fx.invoke(cmd, args).unwrap_or_else(|e| {
        panic!("{cmd} failed: {}", e["code"].as_str().unwrap_or("?"));
    })
}

/// Exports the session and returns its size and RGB samples.
fn export(fx: &Fixture, session: &Value, folder: &str, format: &Value) -> (u32, u32, Vec<u16>) {
    let out = fx.dir.path().join(folder);
    let started = Instant::now();
    let response = invoke(
        fx,
        "exp_start",
        json!({"sessionIds": [session], "settings": {
            "format": format, "colorSpace": "srgb",
            "sharpen": {"for": "none", "amount": "standard"},
            "destination": {"kind": "folder", "path": out}
        }}),
    );
    assert_eq!(job(fx, &response["jobId"])["ok"], 1, "export failed");
    println!("export {folder}: {} ms", started.elapsed().as_millis());
    let path = fs::read_dir(out).unwrap().next().unwrap().unwrap().path();
    let bytes = fs::read(path).unwrap();
    if format["kind"] == "jpeg" {
        let image = turbojpeg::decompress(&bytes, turbojpeg::PixelFormat::RGB).unwrap();
        let size = |v| u32::try_from(v).unwrap();
        let pixels = image.pixels.into_iter().map(u16::from).collect();
        return (size(image.width), size(image.height), pixels);
    }
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    let pixels = (data[..info.buffer_size()].chunks_exact(2))
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .collect();
    (info.width, info.height, pixels)
}

/// Changed pixels, mean and max absolute sample difference, inside and outside the face boxes.
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)]
fn report(label: &str, width: u32, before: &[u16], after: &[u16], boxes: &[[f64; 4]]) {
    assert_eq!(before.len(), after.len(), "export size changed");
    let height = f64::from(u32::try_from(before.len() / 3).unwrap() / width);
    // [inside, outside] x [pixels, changed, sum, max]
    let mut sums = [[0u64; 4]; 2];
    for (i, (a, b)) in before
        .chunks_exact(3)
        .zip(after.chunks_exact(3))
        .enumerate()
    {
        let i = u32::try_from(i).unwrap();
        let x = (f64::from(i % width) + 0.5) / f64::from(width);
        let y = (f64::from(i / width) + 0.5) / height;
        let inside = boxes
            .iter()
            .any(|r| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]);
        let s = &mut sums[usize::from(!inside)];
        s[0] += 1;
        s[1] += u64::from(a != b);
        for (p, q) in a.iter().zip(b) {
            let d = u64::from(p.abs_diff(*q));
            s[2] += d;
            s[3] = s[3].max(d);
        }
    }
    for (place, [pixels, changed, sum, max]) in ["inside", "outside"].iter().zip(sums) {
        let n = pixels.max(1) as f64;
        println!(
            "{label} {place} face box: changed {:.3} %, mean diff {:.4}, max diff {max}",
            100.0 * changed as f64 / n,
            sum as f64 / (3.0 * n),
        );
    }
}

#[test]
#[ignore = "needs LITERAW_LOCAL_RAW_FILE, LITERAW_MODELS_DIR and ORT_DYLIB_PATH"]
fn local_photo_face_retouch_with_real_models() {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let (Some(raw_file), Some(source), Some(ort)) = (
        var("LITERAW_LOCAL_RAW_FILE"),
        var("LITERAW_MODELS_DIR"),
        var("ORT_DYLIB_PATH"),
    ) else {
        println!("SKIP: set LITERAW_LOCAL_RAW_FILE, LITERAW_MODELS_DIR and ORT_DYLIB_PATH to run");
        return;
    };
    let mut policy = Policy::production();
    let (lock, files) = models(&source);
    policy.bundled_lock = lock;
    let fx = Fixture::with_services(
        DevelopHost::default(),
        false,
        &raw(false),
        2 << 30,
        Some((policy, ort)),
    );
    // Copies: the registry renames a file that fails its check.
    for (from, to) in files {
        let to = fx.dir.path().join("models").join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(from, to).unwrap();
    }
    // A neutral name: the real one must not reach a log or a panic message.
    let mut local = fx.dir.path().join("local");
    local.set_extension(raw_file.extension().unwrap_or_default());
    assert!(fs::copy(raw_file, &local).is_ok(), "cannot read the photo");
    let library = fx.app.state::<Library>();
    let image = library.open_path(&local).unwrap().image_id.unwrap();
    literaw_io::library::scan_folder(&library.index(), fx.dir.path(), false).unwrap();

    let started = Instant::now();
    let open = fx.open(&image);
    let id = &open["sessionId"];
    loop {
        let (frame, _) = fx.next_within(id, LONG);
        fx.ack(&frame);
        if frame["final"] == true {
            break;
        }
    }
    println!("open: {} ms", started.elapsed().as_millis());

    let started = Instant::now();
    let mut found = invoke(&fx, "ret_analyze_faces", json!({"sessionId": id}));
    if let Some(job_id) = found.get("jobId").cloned() {
        found = job(&fx, &job_id);
    }
    println!("analyze: {} ms", started.elapsed().as_millis());
    let faces = found["faces"].as_array().unwrap();
    println!("faces: {}", faces.len());
    for face in faces {
        println!("confidence: {}", face["confidence"]);
    }
    if faces.is_empty() {
        fx.close(id);
        return;
    }
    let boxes: Vec<[f64; 4]> = (faces.iter())
        .map(|f| ["x", "y", "w", "h"].map(|k| f["bbox"][k].as_f64().unwrap()))
        .collect();

    let formats = [
        ("jpeg", json!({"kind": "jpeg", "quality": 95})),
        ("png16", json!({"kind": "png", "bits": "16"})),
    ];
    let plain = formats
        .each_ref()
        .map(|(name, f)| export(&fx, id, &format!("{name}-plain"), f));

    let started = Instant::now();
    let applied = invoke(
        &fx,
        "ret_apply_auto",
        json!({"sessionId": id, "level": "light"}),
    );
    println!("apply_auto: {} ms", started.elapsed().as_millis());
    let layers = applied["layerIds"].as_array().unwrap().len();
    println!("retouch layers: {layers}");

    for ((name, format), (w, h, before)) in formats.iter().zip(plain) {
        let (rw, rh, after) = export(&fx, id, &format!("{name}-retouch"), format);
        assert_eq!((w, h), (rw, rh), "export size changed");
        report(name, w, &before, &after, &boxes);
    }
    fx.close(id);
}
