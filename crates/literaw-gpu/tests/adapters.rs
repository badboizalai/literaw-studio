//! SPEC-U09 T-U09-05: adapter listing with mock machines.

use literaw_gpu::adapters::{
    Api, BLOCKED_SOFTWARE, BlockRule, Kind, RawAdapter, Tier, classify_tier, list_adapters,
    merge_adapters, pick_in_use,
};

fn raw(name: &str, v: u32, d: u32, kind: Kind, api: Api) -> RawAdapter {
    RawAdapter {
        name: name.into(),
        vendor_id: v,
        device_id: d,
        kind,
        api,
        driver: "drv 1.0".into(),
    }
}

/// iGPU Intel + NVIDIA discrete, each seen on DX12 and Vulkan, plus WARP reported by DX12.
fn machine() -> Vec<RawAdapter> {
    vec![
        raw(
            "Intel(R) Iris(R) Xe Graphics",
            0x8086,
            0x9A49,
            Kind::Integrated,
            Api::Dx12,
        ),
        raw(
            "NVIDIA GeForce RTX 3060",
            0x10DE,
            0x2503,
            Kind::Discrete,
            Api::Dx12,
        ),
        raw(
            "Microsoft Basic Render Driver",
            0x1414,
            0x8C,
            Kind::Software,
            Api::Dx12,
        ),
        raw(
            "NVIDIA GeForce RTX 3060",
            0x10DE,
            0x2503,
            Kind::Discrete,
            Api::Vulkan,
        ),
        raw(
            "Intel(R) Iris(R) Xe Graphics",
            0x8086,
            0x9A49,
            Kind::Integrated,
            Api::Vulkan,
        ),
    ]
}

// TC-INT-SET-002
#[test]
fn two_gpus_plus_warp_are_three_rows_with_merged_backends() {
    let rows = merge_adapters(&machine(), &[]);
    assert_eq!(rows.len(), 3);
    let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["8086:9a49:0", "10de:2503:0", "warp"]);
    assert_eq!(rows[1].backends, [Api::Dx12, Api::Vulkan]);
    assert_eq!(rows[1].tier, Tier::A);
    assert_eq!(rows[0].tier, Tier::B);
    assert_eq!(rows[2].tier, Tier::C);
    assert_eq!(rows[2].backends, [Api::Warp]);
    assert_eq!(rows[1].driver_version.as_deref(), Some("drv 1.0"));
    assert!(!rows[1].integrated && rows[0].integrated);
}

// TC-INT-SET-002
#[test]
fn blocked_adapter_has_i18n_reason() {
    let block = [BlockRule {
        vendor_id: 0x8086,
        device_id: 0x9A49,
        reason: "common.settings.gpu.blocked.old_driver",
    }];
    let rows = merge_adapters(&machine(), &block);
    assert_eq!(
        rows[0].blocked_reason.as_deref(),
        Some("common.settings.gpu.blocked.old_driver")
    );
    assert!(rows[1].blocked_reason.is_none());
    // `auto` skips the blocked one and the discrete card is in use.
    assert_eq!(pick_in_use(&rows, "auto"), Some(1));
}

// TC-INT-SET-002
#[test]
fn identical_cards_get_distinct_ids_and_software_is_blocked() {
    let mut m = vec![
        raw(
            "AMD Radeon RX 6600",
            0x1002,
            0x73FF,
            Kind::Discrete,
            Api::Dx12,
        ),
        raw(
            "AMD Radeon RX 6600",
            0x1002,
            0x73FF,
            Kind::Discrete,
            Api::Dx12,
        ),
        raw(
            "AMD Radeon RX 6600",
            0x1002,
            0x73FF,
            Kind::Discrete,
            Api::Vulkan,
        ),
        raw("llvmpipe", 0x10005, 0, Kind::Software, Api::Vulkan),
    ];
    let rows = merge_adapters(&m, &[]);
    let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["1002:73ff:0", "1002:73ff:1", "10005:0000:0", "warp"]);
    assert_eq!(rows[0].backends, [Api::Dx12, Api::Vulkan]);
    assert_eq!(rows[1].backends, [Api::Dx12]);
    assert_eq!(rows[2].blocked_reason.as_deref(), Some(BLOCKED_SOFTWARE));
    m.clear();
    // No adapter at all: WARP is still listed and used.
    let rows = merge_adapters(&m, &[]);
    assert_eq!(rows.len(), 1);
    assert_eq!(pick_in_use(&rows, "auto"), Some(0));
}

// TC-INT-SET-002
#[test]
fn selected_id_is_in_use_and_unknown_is_none() {
    let rows = merge_adapters(&machine(), &[]);
    assert_eq!(pick_in_use(&rows, "8086:9a49:0"), Some(0));
    assert_eq!(pick_in_use(&rows, "warp"), Some(2));
    assert_eq!(pick_in_use(&rows, "dead:beef:0"), None);
}

// TC-INT-SET-002 (NFR-025 table)
#[test]
fn tier_table() {
    let t = |n, v, k| classify_tier(n, v, k);
    assert_eq!(
        t("NVIDIA GeForce RTX 4070", 0x10DE, Kind::Discrete),
        Tier::A
    );
    assert_eq!(
        t("NVIDIA GeForce RTX 3050", 0x10DE, Kind::Discrete),
        Tier::B
    );
    assert_eq!(
        t("NVIDIA GeForce GTX 1650", 0x10DE, Kind::Discrete),
        Tier::B
    );
    assert_eq!(
        t("NVIDIA GeForce GTX 1050", 0x10DE, Kind::Discrete),
        Tier::C
    );
    assert_eq!(t("AMD Radeon RX 7600", 0x1002, Kind::Discrete), Tier::A);
    assert_eq!(t("AMD Radeon RX 580", 0x1002, Kind::Discrete), Tier::B);
    assert_eq!(t("AMD Radeon 680M", 0x1002, Kind::Integrated), Tier::B);
    assert_eq!(t("AMD Radeon(TM) 780M", 0x1002, Kind::Integrated), Tier::B);
    assert_eq!(t("AMD Radeon Vega 8", 0x1002, Kind::Integrated), Tier::C);
    assert_eq!(t("Intel(R) Arc(TM) A380", 0x8086, Kind::Discrete), Tier::B);
    assert_eq!(
        t("Intel(R) UHD Graphics 620", 0x8086, Kind::Integrated),
        Tier::C
    );
    assert_eq!(t("anything", 0x1234, Kind::Software), Tier::C);
}

#[test]
fn real_enumeration_always_lists_warp_last() {
    let rows = list_adapters();
    assert_eq!(rows.last().map(|r| r.id.as_str()), Some("warp"));
    assert!(std::ptr::eq(rows, list_adapters()), "cached");
}
