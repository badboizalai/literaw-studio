//! SPEC-U07 T-U07-02: GPU self-test (1 MP × 3 pass, NFR-025 tier, WARP, 5 s deadline).
//! Covers TC-INT-ONB-001 (GPU self-test half).

#![allow(clippy::expect_used)]

use literaw_gpu::adapters::{Api, Kind, Tier, classify_tier};
use literaw_gpu::selftest::{
    AdapterCandidate, DEFAULT_DEADLINE, MAX_ADAPTER_NAME_CHARS, SELFTEST_HEIGHT, SELFTEST_WGSL,
    SELFTEST_WIDTH, SelftestConfig, SelftestError, run_passes_with_deadline, run_selftest,
    select_adapter_index, summarize_adapter,
};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::time::Duration;

fn cand(
    name: &str,
    vendor_id: u32,
    device_id: u32,
    kind: Kind,
    api: Api,
    blocked: bool,
) -> AdapterCandidate {
    AdapterCandidate {
        name: name.into(),
        vendor_id,
        device_id,
        kind,
        api,
        blocked,
    }
}

// TC-INT-ONB-001: self-test WGSL parses and validates cleanly with naga (1 MP = 1024×1024).
#[test]
fn selftest_wgsl_validates_with_naga() {
    assert_eq!(SELFTEST_WIDTH * SELFTEST_HEIGHT, 1024 * 1024);
    assert_eq!(DEFAULT_DEADLINE, Duration::from_secs(5));
    let module = naga::front::wgsl::parse_str(SELFTEST_WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
}

// TC-INT-ONB-001: adapter selection honors settings.gpu (auto/HighPerformance, explicit id, WARP, empty).
#[test]
fn adapter_selection_respects_settings_warp_and_empty() {
    // Empty adapter list -> None (-> E_GPU_UNAVAILABLE).
    assert_eq!(select_adapter_index(&[], "auto", Api::Dx12), None);
    assert_eq!(select_adapter_index(&[], "warp", Api::Warp), None);

    let machine = vec![
        cand(
            "Intel(R) Iris(R) Xe Graphics",
            0x8086,
            0x9A49,
            Kind::Integrated,
            Api::Dx12,
            false,
        ),
        cand(
            "NVIDIA GeForce RTX 3060",
            0x10DE,
            0x2503,
            Kind::Discrete,
            Api::Vulkan,
            false,
        ),
        cand(
            "NVIDIA GeForce RTX 3060",
            0x10DE,
            0x2503,
            Kind::Discrete,
            Api::Dx12,
            false,
        ),
        cand(
            "Microsoft Basic Render Driver",
            0x1414,
            0x008C,
            Kind::Software,
            Api::Dx12,
            false,
        ),
    ];

    // `auto` prefers HighPerformance (discrete) on preferred backend (DX12).
    assert_eq!(select_adapter_index(&machine, "auto", Api::Dx12), Some(2));
    // `auto` with Vulkan preference picks Vulkan on the discrete GPU.
    assert_eq!(select_adapter_index(&machine, "auto", Api::Vulkan), Some(1));
    // Explicit integrated card id picks the integrated card.
    assert_eq!(
        select_adapter_index(&machine, "8086:9a49:0", Api::Dx12),
        Some(0)
    );
    // Explicit card with unavailable preferred backend falls back to another backend of same card.
    assert_eq!(
        select_adapter_index(&machine, "8086:9a49:0", Api::Vulkan),
        Some(0)
    );
    // Explicit WARP id or Warp backend picks WARP even when discrete GPUs exist.
    assert_eq!(select_adapter_index(&machine, "warp", Api::Dx12), Some(3));
    assert_eq!(select_adapter_index(&machine, "auto", Api::Warp), Some(3));
    // Unknown/unplugged card falls back to auto (discrete DX12).
    assert_eq!(
        select_adapter_index(&machine, "dead:beef:0", Api::Dx12),
        Some(2)
    );

    // Machine with only WARP -> auto selects WARP.
    let warp_only = vec![machine[3].clone()];
    assert_eq!(select_adapter_index(&warp_only, "auto", Api::Dx12), Some(0));

    // Machine with only a blocked hardware GPU -> None (-> E_GPU_UNAVAILABLE).
    let blocked_only = vec![cand(
        "Broken Card",
        0x10DE,
        0x1234,
        Kind::Discrete,
        Api::Dx12,
        true,
    )];
    assert_eq!(select_adapter_index(&blocked_only, "auto", Api::Dx12), None);
}

// TC-INT-ONB-001: tier classification reuses `adapters::classify_tier` and detects WARP.
#[test]
fn selftest_summary_reuses_nfr025_tier_and_detects_warp() {
    let cases = [
        (
            cand(
                "NVIDIA GeForce RTX 3060",
                0x10DE,
                0x2503,
                Kind::Discrete,
                Api::Dx12,
                false,
            ),
            Tier::A,
            false,
            Api::Dx12,
        ),
        (
            cand(
                "Intel(R) Iris(R) Xe Graphics",
                0x8086,
                0x9A49,
                Kind::Integrated,
                Api::Vulkan,
                false,
            ),
            Tier::B,
            false,
            Api::Vulkan,
        ),
        (
            cand(
                "Intel(R) UHD Graphics 620",
                0x8086,
                0x5917,
                Kind::Integrated,
                Api::Dx12,
                false,
            ),
            Tier::C,
            false,
            Api::Dx12,
        ),
        (
            cand(
                "Microsoft Basic Render Driver",
                0x1414,
                0x008C,
                Kind::Software,
                Api::Dx12,
                false,
            ),
            Tier::C,
            true,
            Api::Warp,
        ),
    ];

    for (c, expected_tier, expected_warp, expected_backend) in cases {
        let summary = summarize_adapter(&c);
        assert_eq!(summary.tier, expected_tier);
        assert_eq!(
            summary.tier,
            classify_tier(&c.name, c.vendor_id, c.kind),
            "tier must match adapters::classify_tier"
        );
        assert_eq!(summary.warp, expected_warp);
        assert_eq!(summary.backend, expected_backend);
        assert!(summary.adapter_name.chars().count() <= MAX_ADAPTER_NAME_CHARS);
    }

    // Overlong adapter name is truncated to 128 chars so onboarding.json schema stays valid.
    let long_name = "G".repeat(200);
    let summary = summarize_adapter(&cand(
        &long_name,
        0x10DE,
        0x2503,
        Kind::Discrete,
        Api::Dx12,
        false,
    ));
    assert_eq!(summary.adapter_name.chars().count(), MAX_ADAPTER_NAME_CHARS);
}

// TC-INT-ONB-001: between-pass deadline returns Timeout without executing remaining passes,
// and device loss propagates as DeviceLost.
#[test]
fn between_pass_deadline_stops_early_and_propagates_errors() {
    // All 3 passes succeed within deadline.
    let mut ran = Vec::new();
    let ms = run_passes_with_deadline(3, Duration::from_secs(5), |pass, remaining| {
        assert!(remaining > Duration::ZERO);
        ran.push(pass);
        Ok(())
    })
    .expect("3 passes should succeed");
    assert_eq!(ran, vec![0, 1, 2]);
    assert!(ms < 5_000);

    // Zero deadline fails before pass 0 runs.
    let mut ran_zero = 0usize;
    let err = run_passes_with_deadline(3, Duration::ZERO, |_, _| {
        ran_zero += 1;
        Ok(())
    })
    .expect_err("zero deadline must time out");
    assert_eq!(err, SelftestError::Timeout);
    assert_eq!(ran_zero, 0);

    // Exceeding deadline during pass 0 aborts before pass 1 or 2 runs.
    let mut ran_slow = Vec::new();
    let err = run_passes_with_deadline(3, Duration::from_millis(15), |pass, _| {
        ran_slow.push(pass);
        std::thread::sleep(Duration::from_millis(25));
        Ok(())
    })
    .expect_err("slow pass must trip between-pass deadline");
    assert_eq!(err, SelftestError::Timeout);
    assert_eq!(ran_slow, vec![0]);

    // DeviceLost from pass 1 stops before pass 2.
    let mut ran_lost = Vec::new();
    let err = run_passes_with_deadline(3, Duration::from_secs(5), |pass, _| {
        ran_lost.push(pass);
        if pass == 1 {
            return Err(SelftestError::DeviceLost);
        }
        Ok(())
    })
    .expect_err("device lost must propagate");
    assert_eq!(err, SelftestError::DeviceLost);
    assert_eq!(ran_lost, vec![0, 1]);
}

// TC-INT-ONB-001: real GPU/WARP/llvmpipe execution of 1 MP × 3 compute passes.
#[test]
fn real_gpu_selftest_executes_three_passes_or_reports_unavailable() {
    let cfg = SelftestConfig::default();
    match run_selftest(&cfg) {
        Ok(report) => {
            eprintln!(
                "TC-INT-ONB-001 real selftest: adapter={:?} tier={:?} backend={:?} warp={} ms={}",
                report.adapter_name, report.tier, report.backend, report.warp, report.ms
            );
            assert!(!report.adapter_name.is_empty());
            assert!(report.adapter_name.chars().count() <= MAX_ADAPTER_NAME_CHARS);
            assert!(report.ms <= 5_000);

            // Real runner with zero deadline must return Timeout.
            let timeout_cfg = SelftestConfig {
                deadline: Duration::ZERO,
                ..cfg
            };
            assert_eq!(run_selftest(&timeout_cfg), Err(SelftestError::Timeout));
        }
        Err(SelftestError::GpuUnavailable) => {
            eprintln!("TC-INT-ONB-001 real selftest: no DX12/Vulkan adapter (E_GPU_UNAVAILABLE)");
        }
        Err(other) => panic!("unexpected selftest failure: {other:?}"),
    }
}
