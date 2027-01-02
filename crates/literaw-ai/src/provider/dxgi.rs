//! What Windows knows about the GPUs and CPU cores. Other systems have no DirectML, so no adapters.
#![allow(unsafe_code)]

pub use os::adapters;
#[cfg(windows)]
pub(crate) use os::index_of;
pub use os::physical_cores;

#[cfg(not(windows))]
mod os {
    use crate::provider::AdapterInfo;

    #[must_use]
    pub fn adapters() -> Vec<AdapterInfo> {
        Vec::new()
    }

    #[must_use]
    pub fn physical_cores() -> Option<usize> {
        None
    }
}

#[cfg(windows)]
mod os {
    use windows::{
        Win32::{
            Foundation::LUID,
            Graphics::{
                DXCore::{
                    DXCoreCreateAdapterFactory, IDXCoreAdapter, IDXCoreAdapterFactory, IsIntegrated,
                },
                Dxgi::{
                    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE,
                    IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
                },
            },
            System::SystemInformation::{
                GetLogicalProcessorInformation, RelationProcessorCore,
                SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
            },
        },
        core::Interface,
    };

    use crate::provider::AdapterInfo;

    const MICROSOFT: u32 = 0x1414;

    /// In DXGI order, which is also how DirectML numbers its devices.
    fn enumerate() -> impl Iterator<Item = (IDXGIAdapter1, DXGI_ADAPTER_DESC1)> {
        // SAFETY: plain COM factory creation; the returned interface is reference counted.
        let factory: Option<IDXGIFactory1> = unsafe { CreateDXGIFactory1() }.ok();
        (0..).map_while(move |i| {
            // SAFETY: any index is valid input; past the last adapter it returns an error.
            let adapter = unsafe { factory.as_ref()?.EnumAdapters1(i) }.ok()?;
            // SAFETY: `adapter` is a live interface.
            let desc = unsafe { adapter.GetDesc1() }.ok()?;
            Some((adapter, desc))
        })
    }

    fn luid(id: LUID) -> u64 {
        u64::from(id.HighPart.cast_unsigned()) << 32 | u64::from(id.LowPart)
    }

    #[must_use]
    pub fn adapters() -> Vec<AdapterInfo> {
        enumerate()
            .map(|(adapter, desc)| {
                let name = desc.Description.split(|&c| c == 0).next().unwrap_or(&[]);
                let mb = u32::try_from(desc.DedicatedVideoMemory >> 20).unwrap_or(u32::MAX);
                let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned() != 0;
                AdapterInfo {
                    luid: luid(desc.AdapterLuid),
                    vendor_id: desc.VendorId,
                    device_id: desc.DeviceId,
                    driver_version: driver_version(&adapter),
                    name: String::from_utf16_lossy(name),
                    dedicated_vram_mb: mb,
                    // 512 MB is the usual share of system memory reserved for an integrated GPU.
                    is_integrated: is_integrated(&desc.AdapterLuid).unwrap_or(mb <= 512),
                    is_software: software || desc.VendorId == MICROSOFT,
                }
            })
            .collect()
    }

    fn driver_version(adapter: &IDXGIAdapter1) -> String {
        // SAFETY: `adapter` is a live interface and the IID is a static GUID.
        match unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) } {
            Ok(v) => [48, 32, 16, 0]
                .map(|shift| (v >> shift & 0xffff).to_string())
                .join("."),
            Err(_) => "unknown".to_owned(),
        }
    }

    /// DXGI does not say; DXCore does (Windows 10 2004 and later).
    fn is_integrated(luid: &LUID) -> Option<bool> {
        // SAFETY: plain COM factory creation; the returned interface is reference counted.
        let factory: IDXCoreAdapterFactory = unsafe { DXCoreCreateAdapterFactory() }.ok()?;
        // SAFETY: `luid` points to a live LUID for the whole call.
        let adapter: IDXCoreAdapter = unsafe { factory.GetAdapterByLuid(luid) }.ok()?;
        let mut value = 0_u8;
        // SAFETY: `IsIntegrated` is a one-byte bool and `value` is a live, writable byte.
        unsafe { adapter.GetProperty(IsIntegrated, 1, (&raw mut value).cast()) }.ok()?;
        Some(value != 0)
    }

    /// The device number DirectML uses for this adapter right now.
    pub(crate) fn index_of(id: u64) -> Option<i32> {
        let index = enumerate().position(|(_, desc)| luid(desc.AdapterLuid) == id)?;
        i32::try_from(index).ok()
    }

    #[must_use]
    pub fn physical_cores() -> Option<usize> {
        const SIZE: usize = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        let mut bytes = 0;
        // SAFETY: without a buffer the call only stores the needed size in `bytes`.
        let _ = unsafe { GetLogicalProcessorInformation(None, &raw mut bytes) };
        let len = usize::try_from(bytes).ok()? / SIZE;
        let mut info = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); len];
        // SAFETY: `info` is a live buffer of `bytes` writable bytes.
        unsafe { GetLogicalProcessorInformation(Some(info.as_mut_ptr()), &raw mut bytes) }.ok()?;
        info.truncate(usize::try_from(bytes).ok()? / SIZE);
        let cores = info
            .iter()
            .filter(|i| i.Relationship == RelationProcessorCore);
        Some(cores.count())
    }
}
