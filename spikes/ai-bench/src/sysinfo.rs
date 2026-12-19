//! Platform telemetry: DXGI adapter selection (largest VRAM) + `QueryVideoMemoryInfo` VRAM deltas
//! + process RAM + OS/CPU/RAM metadata (Windows via `windows` crate; Linux via `/proc`).
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AdapterInfo {
    pub index: u32,
    pub name: String,
    pub dedicated_vram_mb: f64,
    pub luid: String,
    pub driver_version: String,
    pub is_software: bool,
}

#[derive(Debug, Clone)]
pub struct SystemInfo {
    pub os: String,
    pub os_build: String,
    pub cpu: String,
    pub ram_gb: f64,
}

/// Pure adapter selection policy (SPEC-F03 / `04_AI_SUBSYSTEM` §1):
/// - `device_override` selects an explicit DXGI adapter index (`SPIKE_DML_DEVICE` / `--device`).
/// - `prefer_software` selects a WARP/software adapter if present (CI smoke).
/// - Otherwise picks the hardware adapter with the largest dedicated VRAM (dGPU over iGPU).
pub fn select_best_adapter(
    adapters: &[AdapterInfo],
    device_override: Option<u32>,
    prefer_software: bool,
) -> Option<AdapterInfo> {
    if let Some(idx) = device_override {
        return adapters.iter().find(|a| a.index == idx).cloned();
    }
    if prefer_software && let Some(sw) = adapters.iter().find(|a| a.is_software) {
        return Some(sw.clone());
    }
    adapters
        .iter()
        .filter(|a| !a.is_software)
        .max_by(|a, b| {
            a.dedicated_vram_mb
                .total_cmp(&b.dedicated_vram_mb)
                .then_with(|| b.index.cmp(&a.index))
        })
        .cloned()
        .or_else(|| adapters.first().cloned())
}

#[cfg(windows)]
mod platform {
    use super::{AdapterInfo, SystemInfo};
    use std::ffi::c_void;
    use windows::{
        Win32::{
            Foundation::ERROR_SUCCESS,
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice, IDXGIFactory4,
            },
            System::{
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
                Threading::GetCurrentProcess,
            },
        },
        core::{Interface, PCWSTR},
    };

    fn utf16_z(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_owned()
    }

    fn fmt_driver_version(v: i64) -> String {
        let u = v.cast_unsigned();
        format!(
            "{}.{}.{}.{}",
            (u >> 48) & 0xffff,
            (u >> 32) & 0xffff,
            (u >> 16) & 0xffff,
            u & 0xffff
        )
    }

    pub fn enumerate_dxgi_adapters() -> Vec<AdapterInfo> {
        // SAFETY: `CreateDXGIFactory1` creates a COM factory with no borrowed pointers; returned
        // `IDXGIFactory4` is managed by RAII (`windows::core::Interface`).
        let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory4>() }) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut idx = 0_u32;
        loop {
            // SAFETY: `factory` is a valid COM pointer; `EnumAdapters1` returns `DXGI_ERROR_NOT_FOUND`
            // when `idx` reaches the end of the adapter list.
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(idx) }) else {
                break;
            };
            // SAFETY: `adapter` is a valid COM `IDXGIAdapter1`.
            if let Ok(desc) = unsafe { adapter.GetDesc1() } {
                let is_software = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned()) != 0;
                // SAFETY: `IDXGIDevice::IID` is a static valid `GUID` pointer; `CheckInterfaceSupport`
                // writes the UMD driver version if supported and never mutates Rust state on error.
                let driver_version = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
                    .map_or_else(|_| "unknown".into(), fmt_driver_version);
                let luid = format!(
                    "0x{:08x}{:08x}",
                    desc.AdapterLuid.HighPart.cast_unsigned(),
                    desc.AdapterLuid.LowPart
                );
                out.push(AdapterInfo {
                    index: idx,
                    name: utf16_z(&desc.Description),
                    dedicated_vram_mb: (desc.DedicatedVideoMemory as f64 / (1024.0 * 1024.0)
                        * 10.0)
                        .round()
                        / 10.0,
                    luid,
                    driver_version,
                    is_software,
                });
            }
            idx += 1;
        }
        out
    }

    pub fn query_vram_usage_mb(adapter_index: u32) -> Option<f64> {
        // SAFETY: `CreateDXGIFactory1` returns an owned COM `IDXGIFactory4`.
        let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory4>() }.ok()?;
        // SAFETY: `factory` is valid; `EnumAdapters1` returns an owned `IDXGIAdapter1`.
        let adapter = unsafe { factory.EnumAdapters1(adapter_index) }.ok()?;
        let adapter3: IDXGIAdapter3 = adapter.cast().ok()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: `adapter3` is a valid COM `IDXGIAdapter3` and `&mut info` points to a valid
        // initialized `DXGI_QUERY_VIDEO_MEMORY_INFO` struct for the duration of the call.
        unsafe {
            adapter3
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &raw mut info)
                .ok()?;
        }
        Some(info.CurrentUsage as f64 / (1024.0 * 1024.0))
    }

    pub fn process_ram_mb() -> (f64, f64) {
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        // SAFETY: `GetCurrentProcess` returns the pseudo-handle for the current process; `pmc` is
        // valid and its `cb` field equals its exact byte size.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &raw mut pmc,
                size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            )
            .as_bool()
        };
        if ok {
            (
                pmc.WorkingSetSize as f64 / (1024.0 * 1024.0),
                pmc.PeakWorkingSetSize as f64 / (1024.0 * 1024.0),
            )
        } else {
            (0.0, 0.0)
        }
    }

    fn reg_sz(subkey: &str, value: &str) -> Option<String> {
        let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let val_w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let mut buf = [0_u16; 256];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: `sub_w` and `val_w` are NUL-terminated UTF-16 strings; `buf` is writable for
        // `bytes` bytes and `RegGetValueW` guarantees NUL termination for `RRF_RT_REG_SZ`.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(sub_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                Some(&raw mut bytes),
            )
        };
        if status == ERROR_SUCCESS {
            Some(utf16_z(&buf))
        } else {
            None
        }
    }

    fn reg_dword(subkey: &str, value: &str) -> Option<u32> {
        let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let val_w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let mut out = 0_u32;
        let mut bytes = size_of::<u32>() as u32;
        // SAFETY: `sub_w` and `val_w` are NUL-terminated UTF-16 strings; `&mut out` is valid for
        // `bytes == 4` bytes of `RRF_RT_REG_DWORD`.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(sub_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut out).cast::<c_void>()),
                Some(&raw mut bytes),
            )
        };
        if status == ERROR_SUCCESS {
            Some(out)
        } else {
            None
        }
    }

    pub fn system_info() -> SystemInfo {
        let cv = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let build = reg_sz(cv, "CurrentBuildNumber").unwrap_or_else(|| "unknown".into());
        let ubr = reg_dword(cv, "UBR")
            .map(|u| format!(".{u}"))
            .unwrap_or_default();
        let display = reg_sz(cv, "DisplayVersion")
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();
        let os_build = format!("{build}{ubr}{display}");
        let cpu = reg_sz(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .unwrap_or_else(|| "unknown".into());
        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `mem` has `dwLength` initialized to `size_of::<MEMORYSTATUSEX>()`.
        let ram_gb = if unsafe { GlobalMemoryStatusEx(&raw mut mem) }.is_ok() {
            (mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0
        } else {
            0.0
        };
        SystemInfo {
            os: "windows".into(),
            os_build,
            cpu,
            ram_gb,
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{AdapterInfo, SystemInfo};
    use std::fs;

    fn proc_status_kb(key: &str) -> f64 {
        fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with(key))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
            })
            .unwrap_or(0.0)
    }

    pub fn enumerate_dxgi_adapters() -> Vec<AdapterInfo> {
        Vec::new()
    }

    pub fn query_vram_usage_mb(_adapter_index: u32) -> Option<f64> {
        None
    }

    pub fn process_ram_mb() -> (f64, f64) {
        (
            proc_status_kb("VmRSS:") / 1024.0,
            proc_status_kb("VmHWM:") / 1024.0,
        )
    }

    pub fn system_info() -> SystemInfo {
        let os_build = fs::read_to_string("/proc/sys/kernel/osrelease")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let cpu = fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|v| v.trim().to_owned())
            })
            .unwrap_or_else(|| "unknown".into());
        let ram_gb = fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("MemTotal"))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
            })
            .map_or(0.0, |kb| (kb / 1024.0 / 1024.0 * 10.0).round() / 10.0);
        SystemInfo {
            os: "linux".into(),
            os_build,
            cpu,
            ram_gb,
        }
    }
}

pub use platform::{enumerate_dxgi_adapters, process_ram_mb, query_vram_usage_mb, system_info};

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(index: u32, name: &str, vram: f64, sw: bool) -> AdapterInfo {
        AdapterInfo {
            index,
            name: name.into(),
            dedicated_vram_mb: vram,
            luid: format!("0x000000000000000{index}"),
            driver_version: "1.0.0.0".into(),
            is_software: sw,
        }
    }

    #[test]
    fn selects_largest_vram_hardware_adapter_by_default() {
        let list = vec![
            mk(0, "AMD Radeon(TM) Graphics", 512.0, false),
            mk(1, "NVIDIA GeForce RTX 5070 Ti", 16303.0, false),
            mk(2, "Microsoft Basic Render Driver", 0.0, true),
        ];
        let picked = select_best_adapter(&list, None, false).unwrap();
        assert_eq!(picked.index, 1);
        assert_eq!(picked.name, "NVIDIA GeForce RTX 5070 Ti");
    }

    #[test]
    fn respects_explicit_device_override_and_warp_flag() {
        let list = vec![
            mk(0, "AMD Radeon(TM) Graphics", 512.0, false),
            mk(1, "NVIDIA GeForce RTX 5070 Ti", 16303.0, false),
            mk(2, "Microsoft Basic Render Driver", 0.0, true),
        ];
        assert_eq!(select_best_adapter(&list, Some(0), false).unwrap().index, 0);
        assert_eq!(select_best_adapter(&list, None, true).unwrap().index, 2);
    }
}
