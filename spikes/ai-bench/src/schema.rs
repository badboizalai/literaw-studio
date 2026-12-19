//! Runtime + unit-test validator for `contracts/ai-bench-result.schema.json` (TC-UNIT-SPKAI-002).
use serde_json::Value;

const REQUIRED_TOP: &[&str] = &[
    "run_id",
    "spec",
    "machine",
    "env",
    "backend",
    "model_id",
    "precision",
    "fallback",
    "timing_ms",
    "parity",
];

const ALLOWED_TOP: &[&str] = &[
    "run_id",
    "spec",
    "label",
    "machine",
    "env",
    "backend",
    "provider_used",
    "model_id",
    "model_sha256",
    "precision",
    "fallback",
    "fallback_reason",
    "error",
    "nodes_per_provider",
    "timing_ms",
    "mem",
    "parity",
    "package_bytes",
];

const BACKENDS: &[&str] = &[
    "O1-ort-directml",
    "O1-ort-directml-warp",
    "O2-winml",
    "O3-ort-cpu",
    "O4-tract",
];

const MODELS: &[&str] = &[
    "face_detector",
    "face_landmarks",
    "selfie_multiclass_256",
    "face_pipeline",
];

const LABELS: &[&str] = &["decision", "ci-smoke", "reference"];
const PRECISIONS: &[&str] = &["fp32", "fp16"];
const OSES: &[&str] = &["windows", "linux"];
const REFERENCES: &[&str] = &["tflite", "onnx-fp32", "none"];

fn check_dist(v: &Value, path: &str, errs: &mut Vec<String>) {
    let Some(obj) = v.as_object() else {
        errs.push(format!("{path}: expected object"));
        return;
    };
    if !obj.get("n").is_some_and(Value::is_u64) {
        errs.push(format!("{path}.n: expected integer"));
    }
    for k in ["p50", "p95"] {
        if !obj.get(k).is_some_and(Value::is_number) {
            errs.push(format!("{path}.{k}: expected number"));
        }
    }
    for k in ["p99", "max"] {
        if let Some(val) = obj.get(k)
            && !val.is_number()
        {
            errs.push(format!("{path}.{k}: expected number"));
        }
    }
}

/// Validates a single benchmark result JSON value against `contracts/ai-bench-result.schema.json`.
pub fn validate_result(v: &Value) -> Result<(), Vec<String>> {
    let mut errs = Vec::new();
    let Some(obj) = v.as_object() else {
        return Err(vec!["root: expected object".into()]);
    };

    for &k in REQUIRED_TOP {
        if !obj.contains_key(k) {
            errs.push(format!("missing required field '{k}'"));
        }
    }
    for k in obj.keys() {
        if !ALLOWED_TOP.contains(&k.as_str()) {
            errs.push(format!("unexpected top-level field '{k}'"));
        }
    }

    if obj.get("run_id").and_then(Value::as_str).is_none() {
        errs.push("run_id: expected string".into());
    }
    if obj.get("spec").and_then(Value::as_str) != Some("SPEC-F03") {
        errs.push("spec: must equal 'SPEC-F03'".into());
    }
    if let Some(label) = obj.get("label")
        && !label.as_str().is_some_and(|s| LABELS.contains(&s))
    {
        errs.push("label: must be decision|ci-smoke|reference".into());
    }
    if obj.get("machine").and_then(Value::as_str).is_none() {
        errs.push("machine: expected string".into());
    }
    if !obj
        .get("backend")
        .and_then(Value::as_str)
        .is_some_and(|s| BACKENDS.contains(&s))
    {
        errs.push("backend: invalid enum value".into());
    }
    if !obj
        .get("model_id")
        .and_then(Value::as_str)
        .is_some_and(|s| MODELS.contains(&s))
    {
        errs.push("model_id: invalid enum value".into());
    }
    if !obj
        .get("precision")
        .and_then(Value::as_str)
        .is_some_and(|s| PRECISIONS.contains(&s))
    {
        errs.push("precision: must be fp32|fp16".into());
    }
    if obj.get("fallback").and_then(Value::as_bool).is_none() {
        errs.push("fallback: expected boolean".into());
    }
    for k in ["fallback_reason", "error"] {
        if let Some(val) = obj.get(k)
            && !(val.is_null() || val.is_string())
        {
            errs.push(format!("{k}: expected string or null"));
        }
    }
    if let Some(npp) = obj.get("nodes_per_provider") {
        match npp.as_object() {
            Some(map) => {
                for (k, val) in map {
                    if !val.is_i64() && !val.is_u64() {
                        errs.push(format!("nodes_per_provider.{k}: expected integer"));
                    }
                }
            }
            None => errs.push("nodes_per_provider: expected object".into()),
        }
    }

    if let Some(env) = obj.get("env").and_then(Value::as_object) {
        if !env
            .get("os")
            .and_then(Value::as_str)
            .is_some_and(|s| OSES.contains(&s))
        {
            errs.push("env.os: must be windows|linux".into());
        }
        for k in ["os_build", "gpu", "gpu_driver"] {
            if env.get(k).and_then(Value::as_str).is_none() {
                errs.push(format!("env.{k}: expected string"));
            }
        }
    } else {
        errs.push("env: expected object".into());
    }

    if let Some(t) = obj.get("timing_ms").and_then(Value::as_object) {
        match t.get("session_create").and_then(Value::as_array) {
            Some(arr) if arr.iter().all(Value::is_number) => {}
            _ => errs.push("timing_ms.session_create: expected array of numbers".into()),
        }
        if !t.get("first_run").is_some_and(Value::is_number) {
            errs.push("timing_ms.first_run: expected number".into());
        }
        if let Some(w) = t.get("warm") {
            check_dist(w, "timing_ms.warm", &mut errs);
        } else {
            errs.push("timing_ms.warm: missing".into());
        }
        for k in ["pre", "infer", "post"] {
            if let Some(d) = t.get(k) {
                check_dist(d, &format!("timing_ms.{k}"), &mut errs);
            }
        }
    } else {
        errs.push("timing_ms: expected object".into());
    }

    if let Some(mem) = obj.get("mem") {
        match mem.as_object() {
            Some(m) => {
                if let Some(v) = m.get("vram_delta_mb")
                    && !(v.is_null() || v.is_number())
                {
                    errs.push("mem.vram_delta_mb: expected number or null".into());
                }
                if let Some(v) = m.get("ram_delta_mb")
                    && !v.is_number()
                {
                    errs.push("mem.ram_delta_mb: expected number".into());
                }
            }
            None => errs.push("mem: expected object".into()),
        }
    }

    if let Some(p) = obj.get("parity").and_then(Value::as_object) {
        if let Some(r) = p.get("reference")
            && !r.as_str().is_some_and(|s| REFERENCES.contains(&s))
        {
            errs.push("parity.reference: must be tflite|onnx-fp32|none".into());
        }
    } else {
        errs.push("parity: expected object".into());
    }

    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_valid() -> Value {
        json!({
            "run_id": "WIN-O1-fp32-face_detector-t1",
            "spec": "SPEC-F03",
            "label": "decision",
            "machine": "M-A",
            "env": {
                "os": "windows",
                "os_build": "26100",
                "gpu": "NVIDIA GeForce RTX 5070 Ti",
                "gpu_driver": "32.0.15.7242",
                "vram_mb": 16303.0
            },
            "backend": "O1-ort-directml",
            "provider_used": "DmlExecutionProvider",
            "model_id": "face_detector",
            "precision": "fp32",
            "fallback": false,
            "fallback_reason": null,
            "error": null,
            "nodes_per_provider": { "DmlExecutionProvider": 64 },
            "timing_ms": {
                "session_create": [120.0, 90.0, 88.0],
                "first_run": 4.2,
                "warm": { "n": 100, "p50": 1.1, "p95": 1.4, "p99": 1.6, "max": 2.0 }
            },
            "mem": { "vram_delta_mb": 42.5, "ram_delta_mb": 85.0 },
            "parity": { "reference": "tflite", "images": 8, "max_abs": 0.01, "nonfinite": 0 }
        })
    }

    // TC-UNIT-SPKAI-002: valid schema passes
    #[test]
    fn schema_validator_accepts_valid_record() {
        assert_eq!(validate_result(&sample_valid()), Ok(()));
    }

    // TC-UNIT-SPKAI-002: rejects missing required field, extra top-level key, and invalid enums
    #[test]
    fn schema_validator_rejects_invalid_records() {
        let mut missing = sample_valid();
        missing.as_object_mut().unwrap().remove("timing_ms");
        assert!(validate_result(&missing).is_err());

        let mut extra = sample_valid();
        extra
            .as_object_mut()
            .unwrap()
            .insert("unexpected_key".into(), json!(123));
        assert!(validate_result(&extra).is_err());

        let mut bad_enum = sample_valid();
        bad_enum["backend"] = json!("O9-invalid");
        assert!(validate_result(&bad_enum).is_err());

        let mut bad_spec = sample_valid();
        bad_spec["spec"] = json!("SPEC-F99");
        assert!(validate_result(&bad_spec).is_err());
    }

    // TC-UNIT-SPKAI-002: all checked-in result files (wsl-cpu + win-host) conform to schema
    #[test]
    fn existing_results_conform_to_schema() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("results");
        let mut checked = 0usize;
        for sub in ["wsl-cpu", "win-host"] {
            let dir = base.join(sub);
            if !dir.exists() {
                continue;
            }
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let arr: Vec<Value> =
                    serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                for rec in &arr {
                    assert_eq!(
                        validate_result(rec),
                        Ok(()),
                        "schema mismatch in {}",
                        path.display()
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked >= 56);
    }
}
