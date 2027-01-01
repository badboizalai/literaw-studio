//! Gates for QA's native process/DXGI captures, cold traces and release artifact inventory.
//! See SPEC-M02 verification.md for capture fields and the commands to run them.

use serde_json::Value;

const GPU_MACHINES: [&str; 3] = ["M-I", "M-B", "M-A"];

fn evidence() -> Value {
    let path = std::env::var_os("LITERAW_AI_PERF_EVIDENCE")
        .unwrap_or_else(|| panic!("set LITERAW_AI_PERF_EVIDENCE to a native QA capture JSON"));
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("read QA capture: {error}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("invalid QA capture: {error}"))
}

fn capture<'a>(report: &'a Value, machine: &str) -> &'a Value {
    let data = &report[machine];
    assert!(
        data["source"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty()),
        "{machine}: missing trace or artifact reference"
    );
    println!("{machine}: {data}");
    data
}

fn metric(data: &Value, key: &str) -> f64 {
    data[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .unwrap_or_else(|| panic!("{key}: missing finite measurement"))
}

fn within(data: &Value, key: &str, range: std::ops::RangeInclusive<f64>) {
    let actual = metric(data, key);
    assert!(range.contains(&actual), "{key}: {actual} outside {range:?}");
}

// TC-PERF-AIRT-001
#[test]
#[ignore = "requires native process and DXGI capture"]
fn memory_and_lazy_load() {
    let report = evidence();
    for machine in GPU_MACHINES.into_iter().chain(["CI"]) {
        let data = capture(&report, machine);
        assert_eq!(data["onnxruntime_loaded_at_idle"].as_bool(), Some(false));
        assert_eq!(data["directml_loaded_at_idle"].as_bool(), Some(false));
        within(data, "idle_ram_delta_mb", -5.0..=5.0);
        within(data, "cpu_ram_delta_mb", 0.0..=250.0);
        if machine == "CI" {
            continue;
        }
        let dxgi_budget = metric(data, "dxgi_budget_mb");
        assert!(dxgi_budget > 0.0, "expected a measured DXGI budget");
        let limit = (0.4 * dxgi_budget).min(1_200.0);
        within(data, "ai_vram_mb", 0.0..=limit);
        within(data, "track_a_vram_mb", 0.0..=limit.min(300.0));
        within(data, "post_idle_vram_mb", 0.0..=20.0);
        let unload_ms = metric(data, "unload_after_last_use_ms");
        assert!(
            unload_ms > 60_000.0 && unload_ms <= 61_000.0,
            "{machine}: expected idle unload after 60 s and by 61 s, got {unload_ms} ms"
        );
        assert!(
            data["resident_sessions"]
                .as_u64()
                .is_some_and(|n| (1..=2).contains(&n))
        );
        assert_eq!(data["post_idle_sessions"].as_u64(), Some(0));
    }
}

// TC-PERF-AIRT-002
#[test]
#[ignore = "requires cold native runtime traces"]
fn cold_runtime_session_and_canary() {
    let report = evidence();
    for machine in ["M-I", "M-B", "M-A", "CI"] {
        let data = capture(&report, machine);
        let limit = match (machine, data["tier"].as_str()) {
            ("M-A", Some("A")) | ("M-B" | "M-I", Some("B")) => 300.0,
            ("M-I" | "CI", Some("C")) => 600.0,
            _ => panic!("{machine}: invalid or missing hardware tier"),
        };
        within(data, "runtime_ms", f64::MIN_POSITIVE..=limit);
        within(data, "max_track_a_cpu_cold_ms", f64::MIN_POSITIVE..=800.0);
        if machine == "CI" {
            assert_eq!(data["warp_provider"].as_str(), Some("cpu"));
        } else {
            assert_eq!(data["gpu_provider"].as_str(), Some("directml"));
            let cold = metric(data, "max_track_a_gpu_cold_ms");
            assert!(cold > 0.0, "expected a measured cold GPU session");
            if data["tier"] == "B" {
                assert!(cold <= 1_500.0, "Tier B GPU cold session: {cold} ms");
            }
            within(data, "max_gpu_canary_ms", f64::MIN_POSITIVE..=50.0);
            assert_eq!(data["canary_runs_per_configuration"].as_u64(), Some(1));
        }
    }
}

// TC-PERF-AIRT-004
#[test]
#[ignore = "requires release artifact inventory"]
fn release_artifact_sizes() {
    let report = evidence();
    let data = capture(&report, "CI");
    for (key, range) in [
        ("runtime_dll_bytes", 1..=150_000_000),
        ("bundled_model_bytes", 1..=25_000_000),
        ("download_model_bytes", 0..=600_000_000),
    ] {
        let actual = data[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{key}: expected measured bytes"));
        assert!(range.contains(&actual), "{key}: {actual} outside {range:?}");
    }
}
