//! Adapter listing for Settings → GPU (SPEC-U09 T-U09-05, REQ-U09-09; tier per NFR-025).
//!
//! The merge/tier/blocklist logic is pure ([`merge_adapters`]) so it can be tested with mock
//! machines; [`list_adapters`] feeds it from wgpu once and caches the result.

use std::sync::OnceLock;

/// NFR-025 performance tier. Mirrors `literaw_core::pyramid::level::GpuTier` (this crate cannot
/// depend on core: core depends on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    A,
    B,
    C,
}

/// Backend an adapter can be opened with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Dx12,
    Vulkan,
    Warp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    Software,
    Other,
}

/// One adapter as a backend reports it (one card shows up once per backend).
#[derive(Clone, Debug)]
pub struct RawAdapter {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub kind: Kind,
    /// `Dx12` or `Vulkan`.
    pub api: Api,
    pub driver: String,
}

/// Rule that blocks an adapter; `reason` is an i18n key.
#[derive(Clone, Copy, Debug)]
pub struct BlockRule {
    pub vendor_id: u32,
    pub device_id: u32,
    pub reason: &'static str,
}

/// Known-bad adapters. Empty until QA reports one (REQ-U09-09 only requires the mechanism).
pub const BLOCKLIST: &[BlockRule] = &[];

pub const BLOCKED_SOFTWARE: &str = "common.settings.gpu.blocked.software";
pub const WARP_ID: &str = "warp";

const VENDOR_MICROSOFT: u32 = 0x1414;

/// One row of the settings list (a physical card, DX12 and Vulkan merged).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterEntry {
    /// `<vendor hex4>:<device hex4>:<n>` or `warp`.
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub integrated: bool,
    pub backends: Vec<Api>,
    pub tier: Tier,
    pub driver_version: Option<String>,
    pub blocked_reason: Option<String>,
}

#[must_use]
pub fn vendor_name(vendor_id: u32) -> String {
    match vendor_id {
        0x10DE => "NVIDIA".into(),
        0x1002 | 0x1022 => "AMD".into(),
        0x8086 => "Intel".into(),
        VENDOR_MICROSOFT => "Microsoft".into(),
        0x5143 => "Qualcomm".into(),
        0x106B => "Apple".into(),
        other => format!("{other:#06x}"),
    }
}

fn is_warp(a: &RawAdapter) -> bool {
    a.vendor_id == VENDOR_MICROSOFT
        || a.name
            .to_ascii_lowercase()
            .contains("microsoft basic render")
}

/// First run of digits right after `marker` (e.g. `RTX ` → 3060 in "GeForce RTX 3060 Ti").
fn model_number(name: &str, marker: &str) -> Option<u32> {
    let rest = name.split(marker).nth(1)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// NFR-025: A = RTX 3060 / RX 6600 and up; B = GTX 1650, Arc, Iris Xe, Radeon 680M class;
/// C = older iGPU and software rasterisers. The only tier table in the code base: U07's
/// self-test reuses it.
#[must_use]
pub fn classify_tier(name: &str, vendor_id: u32, kind: Kind) -> Tier {
    if matches!(kind, Kind::Software) {
        return Tier::C;
    }
    // Drivers report "Iris(R) Xe", "Radeon(TM) 680M": drop the marks before matching.
    let n = name
        .to_ascii_lowercase()
        .replace("(r)", "")
        .replace("(tm)", "");
    match vendor_id {
        0x10DE => {
            if let Some(m) = model_number(&n, "rtx ") {
                // 20xx → B; 3050 → B; 3060+, 40xx, 50xx → A.
                return if m >= 3060 { Tier::A } else { Tier::B };
            }
            if let Some(m) = model_number(&n, "gtx ") {
                return if m >= 1650 { Tier::B } else { Tier::C };
            }
        }
        0x1002 | 0x1022 => {
            if let Some(m) = model_number(&n, "rx ") {
                return if m >= 6600 {
                    Tier::A
                } else if m >= 570 {
                    Tier::B
                } else {
                    Tier::C
                };
            }
            // Radeon 680M / 780M class iGPU.
            if let Some(m) = model_number(&n, "radeon ")
                && n.contains(&format!("{m}m"))
                && m >= 680
            {
                return Tier::B;
            }
        }
        0x8086 => {
            if n.contains("arc") || n.contains("iris xe") {
                return Tier::B;
            }
            return Tier::C;
        }
        _ => {}
    }
    match kind {
        Kind::Discrete => Tier::B,
        _ => Tier::C,
    }
}

fn warp_entry() -> AdapterEntry {
    AdapterEntry {
        id: WARP_ID.into(),
        name: "Microsoft Basic Render Driver (WARP)".into(),
        vendor: vendor_name(VENDOR_MICROSOFT),
        vendor_id: VENDOR_MICROSOFT,
        device_id: 0,
        integrated: true,
        backends: vec![Api::Warp],
        tier: Tier::C,
        driver_version: None,
        blocked_reason: None,
    }
}

fn driver_text(a: &RawAdapter) -> Option<String> {
    let t = a.driver.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn block_reason(a: &RawAdapter, blocklist: &[BlockRule]) -> Option<String> {
    if let Some(rule) = blocklist
        .iter()
        .find(|r| r.vendor_id == a.vendor_id && r.device_id == a.device_id)
    {
        return Some(rule.reason.into());
    }
    matches!(a.kind, Kind::Software).then(|| BLOCKED_SOFTWARE.into())
}

/// Merges per-backend reports into one row per card and appends the WARP row.
///
/// The k-th card with a given `vendor:device` on DX12 is the k-th one on Vulkan; `<n>` is `k`.
#[must_use]
pub fn merge_adapters(raw: &[RawAdapter], blocklist: &[BlockRule]) -> Vec<AdapterEntry> {
    let mut out: Vec<AdapterEntry> = Vec::new();
    let cards: Vec<&RawAdapter> = raw.iter().filter(|a| !is_warp(a)).collect();
    for (i, a) in cards.iter().enumerate() {
        // Earlier reports of the same card model on the same backend.
        let k = cards[..i]
            .iter()
            .filter(|p| (p.vendor_id, p.device_id, p.api) == (a.vendor_id, a.device_id, a.api))
            .count();
        let id = format!("{:04x}:{:04x}:{k}", a.vendor_id, a.device_id);
        if let Some(e) = out.iter_mut().find(|e| e.id == id) {
            if !e.backends.contains(&a.api) {
                e.backends.push(a.api);
            }
            if e.driver_version.is_none() {
                e.driver_version = driver_text(a);
            }
            continue;
        }
        out.push(AdapterEntry {
            id,
            name: a.name.clone(),
            vendor: vendor_name(a.vendor_id),
            vendor_id: a.vendor_id,
            device_id: a.device_id,
            integrated: !matches!(a.kind, Kind::Discrete),
            backends: vec![a.api],
            tier: classify_tier(&a.name, a.vendor_id, a.kind),
            driver_version: driver_text(a),
            blocked_reason: block_reason(a, blocklist),
        });
    }
    out.push(warp_entry());
    out
}

/// Index of the adapter in use: the selected id, or for `auto` the one wgpu's high-performance
/// preference would pick (first usable discrete, else first usable integrated, else WARP).
#[must_use]
pub fn pick_in_use(entries: &[AdapterEntry], selected: &str) -> Option<usize> {
    if selected != "auto" {
        return entries.iter().position(|e| e.id == selected);
    }
    let usable = |e: &&AdapterEntry| e.blocked_reason.is_none() && e.id != WARP_ID;
    let first = |integrated| {
        entries
            .iter()
            .position(|e| usable(&e) && e.integrated == integrated)
    };
    first(false)
        .or_else(|| first(true))
        .or_else(|| entries.iter().position(|e| e.id == WARP_ID))
}

/// The Vulkan and the DX12 instance every device of the app comes from.
///
/// The Vulkan loader (1.4.341) walks its list of drivers and devices without the lock that guards
/// it, when a device is created or an object is named. The first enumeration of an instance frees
/// the drivers without a GPU, so a second instance could crash another thread. All threads share
/// one Vulkan instance, and no object is named. DX12 gets a new instance each time, because a DXGI
/// factory does not see adapters that change later.
pub(crate) fn instances() -> [wgpu::Instance; 2] {
    static VULKAN: OnceLock<wgpu::Instance> = OnceLock::new();
    let open = |backends| {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        desc.flags.remove(wgpu::InstanceFlags::DEBUG);
        wgpu::Instance::new(desc)
    };
    let vulkan = VULKAN.get_or_init(|| {
        let instance = open(wgpu::Backends::VULKAN);
        block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        instance
    });
    [vulkan.clone(), open(wgpu::Backends::DX12)]
}

fn enumerate() -> Vec<RawAdapter> {
    let adapters = instances().map(|i| block_on(i.enumerate_adapters(wgpu::Backends::all())));
    adapters
        .iter()
        .flatten()
        .filter_map(|a| {
            let i = a.get_info();
            let api = match i.backend {
                wgpu::Backend::Dx12 => Api::Dx12,
                wgpu::Backend::Vulkan => Api::Vulkan,
                _ => return None,
            };
            let kind = match i.device_type {
                wgpu::DeviceType::DiscreteGpu => Kind::Discrete,
                wgpu::DeviceType::IntegratedGpu => Kind::Integrated,
                wgpu::DeviceType::Cpu => Kind::Software,
                _ => Kind::Other,
            };
            Some(RawAdapter {
                name: i.name,
                vendor_id: i.vendor,
                device_id: i.device,
                kind,
                api,
                driver: format!("{} {}", i.driver, i.driver_info),
            })
        })
        .collect()
}

/// Native wgpu enumeration completes without a reactor; a no-op waker is enough.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

/// All adapters, enumerated once per process (the call itself is slow; REQ ≤ 200 ms cached).
pub fn list_adapters() -> &'static [AdapterEntry] {
    static CACHE: OnceLock<Vec<AdapterEntry>> = OnceLock::new();
    CACHE.get_or_init(|| merge_adapters(&enumerate(), BLOCKLIST))
}
