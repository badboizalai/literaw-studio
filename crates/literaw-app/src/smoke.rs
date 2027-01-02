//! Headless installer smoke test (SPEC-D01).

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use literaw_ai::backend::OrtBackend;
use literaw_ai::runtime::{
    InferenceBackend, LockEntry, LockFile, Precision, Provider, ResolvedModel, TensorOwned,
    TensorView,
};
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

// Project-authored ONNX IR 8 / opset 13: one float32[1] Identity node, x → y.
const IDENTITY: &[u8] = include_bytes!("../tests/fixtures/identity.onnx");

/// Runs before normal bootstrap and writes one JSON line to the caller's stdout.
#[must_use]
pub fn run(path: Option<&OsStr>) -> i32 {
    let library = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("ort")))
        .map(|dir| {
            if cfg!(windows) {
                dir.join("onnxruntime.dll")
            } else {
                dir.join("libonnxruntime.so")
            }
        })
        .unwrap_or_default();
    let raw = path.map_or_else(|| Path::new(""), Path::new);
    let (code, report) = smoke(raw, &library);
    if writeln!(io::stdout().lock(), "{report}").is_err() && code == 0 {
        return 1;
    }
    code
}

fn smoke(raw: &Path, library: &Path) -> (i32, Value) {
    let start = Instant::now();
    let cancel = CancellationToken::new();
    let options = DecodeOptions {
        with_meta: false,
        ..DecodeOptions::default()
    };
    let dims = RawSource::open(raw, &options.limits, &cancel)
        .and_then(|source| LibRawDecoder.decode(&source, &options, &cancel))
        .ok()
        .filter(|image| !image.partial)
        .map(|image| [image.width, image.height]);
    let ort_ok = dims.is_some() && run_identity(library, &cancel).is_some();
    let code = match (dims, ort_ok) {
        (None, _) => 10,
        (Some(_), false) => 11,
        (Some(_), true) => 0,
    };

    (
        code,
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "libraw": { "ok": dims.is_some(), "dims": dims },
            "ort": { "cpu": { "ok": ort_ok } },
            "elapsed_ms": start.elapsed().as_millis(),
        }),
    )
}

/// Owns the scratch copy required by the backend's file-based model interface.
struct ScratchModel(PathBuf);

impl Drop for ScratchModel {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_identity(library: &Path, cancel: &CancellationToken) -> Option<()> {
    if !library.is_file() {
        return None;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("literaw-smoke-{}-{nonce}.onnx", std::process::id()));
    let mut file = File::create_new(&path).ok()?;
    let scratch = ScratchModel(path);
    let written = file.write_all(IDENTITY);
    drop(file);
    written.ok()?;

    let mut entry: LockEntry = serde_json::from_value(json!({
        "id": "smoke-identity",
        "version": "1",
        "task": "installer-smoke",
        "source": { "url": "file:identity.onnx", "retrieved_on": "2026-01-01" },
        "licenses": {},
        "verdict": "GREEN",
        "commercial": "yes",
        "files": [],
        "notice_files": [],
        "ship": false,
        "dev_only": true,
    }))
    .ok()?;
    let file = LockFile {
        name: "identity.onnx".into(),
        sha256: Sha256::digest(IDENTITY).into(),
        size: IDENTITY.len() as u64,
        format: "onnx".into(),
        precision: Some(Precision::Fp32),
        derived_from: None,
        conversion: None,
        url_path: None,
        bundled: false,
    };
    entry.files.push(file.clone());
    let model = ResolvedModel {
        entry: entry.into(),
        file,
        path: scratch.0.clone(),
    };
    let provider = Provider::OrtCpu { threads: 1 };
    let mut session = OrtBackend::new(library.to_owned())
        .load(&model, &provider, Precision::Fp32)
        .ok()?;
    let input = TensorView {
        name: "x",
        shape: &[1],
        data: &[1.25],
    };
    let outputs = session.run(&[input], cancel).ok()?;
    match outputs.as_slice() {
        [TensorOwned { name, shape, data }] if name == "y" && shape == &[1] && data == &[1.25] => {
            Some(())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/raw/smoke.dng");

    // TC-INT-PKG-003: a RAW error takes priority even when the runtime is unavailable.
    #[test]
    fn raw_failure_returns_10() {
        let temp = tempfile::tempdir().unwrap();
        let (code, report) = smoke(
            &temp.path().join("absent.dng"),
            &temp.path().join("missing-ort"),
        );
        assert_eq!(code, 10);
        assert_eq!(report["libraw"]["ok"], false);
        assert_eq!(report["libraw"]["dims"], serde_json::Value::Null);
        assert_eq!(report["ort"]["cpu"]["ok"], false);
    }

    // TC-INT-PKG-003: real LibRaw decode plus the missing bundled runtime error path.
    #[test]
    fn runtime_failure_returns_11_with_decoded_dimensions() {
        let temp = tempfile::tempdir().unwrap();
        let (code, report) = smoke(Path::new(RAW), &temp.path().join("missing-ort"));
        assert_eq!(code, 11);
        assert_eq!(report["libraw"]["ok"], true);
        assert_eq!(report["libraw"]["dims"], serde_json::json!([64, 48]));
        assert_eq!(report["ort"]["cpu"]["ok"], false);
    }

    // TC-INT-PKG-003: load and run the embedded identity graph on the pinned ORT CPU runtime.
    #[test]
    #[ignore = "requires ORT_DYLIB_PATH pointing at the pinned runtime"]
    fn runtime_success_returns_0() {
        let library = std::env::var_os("ORT_DYLIB_PATH").unwrap();
        let (code, report) = smoke(Path::new(RAW), Path::new(&library));
        assert_eq!(code, 0);
        assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(report["libraw"]["ok"], true);
        assert_eq!(report["libraw"]["dims"], serde_json::json!([64, 48]));
        assert_eq!(report["ort"]["cpu"]["ok"], true);
        assert!(report["elapsed_ms"].is_u64());
    }
}
