//! RAM and VRAM of this machine (plan §2.5): DXGI and `GlobalMemoryStatusEx` on Windows,
//! `/proc/meminfo` elsewhere, conservative estimates when a query fails.

use crate::pyramid::level::GpuTier;

const GIB: u64 = 1 << 30;
const UMA_BELOW_DEDICATED: u64 = GIB / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineInfo {
    pub ram_total: u64,
    pub ram_available: u64,
    /// 0 on UMA.
    pub vram_dedicated: u64,
    pub uma: bool,
    pub tier: GpuTier,
    /// Reported by the AI runtime (DEC-035).
    pub ai_resident_vram: u64,
}

struct Vram {
    dedicated: u64,
    /// What the OS currently grants this process.
    budget: u64,
}

impl MachineInfo {
    /// Queries the machine for the adapter in use, identified by its PCI ids and whether it is
    /// integrated (both from `wgpu::AdapterInfo`). `ai_resident_vram` starts at 0.
    #[must_use]
    pub fn detect(vendor_id: u32, device_id: u32, integrated: bool, tier: GpuTier) -> Self {
        resolve(os::ram(), os::vram(vendor_id, device_id), integrated, tier)
    }
}

/// `ram` is `(total, available)`.
fn resolve(
    ram: Option<(u64, u64)>,
    vram: Option<Vram>,
    integrated: bool,
    tier: GpuTier,
) -> MachineInfo {
    // Unknown RAM is treated as the 8 GB minimum machine with little of it free.
    let (ram_total, ram_available) = ram.unwrap_or((8 * GIB, 2 * GIB));
    let uma = integrated
        || vram
            .as_ref()
            .is_some_and(|v| v.dedicated < UMA_BELOW_DEDICATED);
    let vram_dedicated = match vram {
        _ if uma => 0,
        Some(v) => v.dedicated.min(v.budget),
        None => match tier {
            GpuTier::A => 8 * GIB,
            GpuTier::B => 4 * GIB,
            GpuTier::C => GIB,
        },
    };
    MachineInfo {
        ram_total,
        ram_available,
        vram_dedicated,
        uma,
        tier,
        ai_resident_vram: 0,
    }
}

#[cfg(not(windows))]
mod os {
    pub(super) fn ram() -> Option<(u64, u64)> {
        super::parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }

    pub(super) fn vram(_vendor_id: u32, _device_id: u32) -> Option<super::Vram> {
        None
    }
}

/// `(MemTotal, MemAvailable)` in bytes.
#[cfg(any(not(windows), test))]
fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        let rest = text.lines().find_map(|l| l.strip_prefix(name))?;
        let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
        kib.checked_mul(1024)
    };
    Some((field("MemTotal:")?, field("MemAvailable:")?))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod os {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
        IDXGIAdapter3, IDXGIFactory1,
    };
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::core::Interface;

    pub(super) fn ram() -> Option<(u64, u64)> {
        let mut status = MEMORYSTATUSEX {
            dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
            ..Default::default()
        };
        // SAFETY: `status` is a live, writable struct with `dwLength` set as the API requires.
        unsafe { GlobalMemoryStatusEx(&raw mut status) }.ok()?;
        Some((status.ullTotalPhys, status.ullAvailPhys))
    }

    pub(super) fn vram(vendor_id: u32, device_id: u32) -> Option<super::Vram> {
        // SAFETY: plain COM factory creation; the returned interface is reference counted.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
        for i in 0.. {
            // SAFETY: any index is valid input; past the last adapter it returns an error.
            let adapter = unsafe { factory.EnumAdapters1(i) }.ok()?;
            // SAFETY: `adapter` is a live interface.
            let desc = unsafe { adapter.GetDesc1() }.ok()?;
            if (desc.VendorId, desc.DeviceId) != (vendor_id, device_id) {
                continue;
            }
            let adapter: IDXGIAdapter3 = adapter.cast().ok()?;
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: node 0 always exists and `info` is a live, writable out-parameter.
            unsafe {
                adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &raw mut info)
            }
            .ok()?;
            return Some(super::Vram {
                dedicated: u64::try_from(desc.DedicatedVideoMemory).ok()?,
                budget: info.Budget,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::unnecessary_wraps)]
    fn vram(dedicated: u64, budget: u64) -> Option<Vram> {
        Some(Vram { dedicated, budget })
    }

    // TC-UNIT-PYR-003
    #[test]
    fn uma_discrete_and_failed_queries() {
        let ram = Some((16 * GIB, 8 * GIB));
        let get = |v, integrated, tier| {
            let m = resolve(ram, v, integrated, tier);
            (m.uma, m.vram_dedicated)
        };
        assert_eq!(
            get(vram(4 * GIB, 3 * GIB), false, GpuTier::B),
            (false, 3 * GIB)
        );
        assert_eq!(
            get(vram(4 * GIB, 9 * GIB), false, GpuTier::B),
            (false, 4 * GIB)
        );
        assert_eq!(get(vram(GIB / 8, 4 * GIB), false, GpuTier::B), (true, 0));
        assert_eq!(get(vram(4 * GIB, 4 * GIB), true, GpuTier::B), (true, 0));
        assert_eq!(get(None, true, GpuTier::C), (true, 0));
        assert_eq!(get(None, false, GpuTier::A), (false, 8 * GIB));
        assert_eq!(get(None, false, GpuTier::C), (false, GIB));
        let unknown = resolve(None, None, false, GpuTier::C);
        assert_eq!(
            (unknown.ram_total, unknown.ram_available),
            (8 * GIB, 2 * GIB)
        );
    }

    #[test]
    fn meminfo_is_parsed_in_bytes() {
        let text = "MemTotal:       16 kB\nMemFree: 1 kB\nMemAvailable:    8 kB\n";
        assert_eq!(parse_meminfo(text), Some((16 * 1024, 8 * 1024)));
        assert_eq!(parse_meminfo("MemTotal: 16 kB\n"), None);
    }
}
