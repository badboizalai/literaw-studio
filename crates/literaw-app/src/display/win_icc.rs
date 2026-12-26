//! Monitor ICC profile as Windows associates it (REQ-P04-14, native surface only).

/// Bytes of the profile of the monitor nearest to the window; `None` when there is none, it
/// cannot be read, or off Windows. Call again when the window changes monitor.
#[cfg(windows)]
#[must_use]
pub fn monitor_icc(hwnd: isize) -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStringExt as _;
    use std::ptr;

    use windows_sys::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
        MonitorFromWindow,
    };
    use windows_sys::Win32::UI::ColorSystem::GetICMProfileW;

    // SAFETY: any value is allowed as HWND; an invalid one yields the nearest monitor.
    let monitor = unsafe { MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTONEAREST) };
    // SAFETY: MONITORINFOEXW is plain data, for which all zeroes is valid.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = u32::try_from(size_of::<MONITORINFOEXW>()).ok()?;
    // SAFETY: `info` outlives the call and `cbSize` announces the extended struct.
    if unsafe { GetMonitorInfoW(monitor, ptr::from_mut(&mut info).cast()) } == 0 {
        return None;
    }
    let device = info.szDevice.as_ptr();
    // SAFETY: `szDevice` is the NUL-terminated device name filled above.
    let dc = unsafe { CreateDCW(device, device, ptr::null(), ptr::null()) };
    if dc.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut len = 1024u32;
    // SAFETY: `path` holds `len` UTF-16 units and `dc` is valid until `DeleteDC` below.
    let found = unsafe { GetICMProfileW(dc, &raw mut len, path.as_mut_ptr()) };
    // SAFETY: `dc` comes from `CreateDCW` and is not used afterwards.
    unsafe { DeleteDC(dc) };
    if found == 0 {
        return None;
    }
    let end = path.iter().position(|&c| c == 0)?;
    std::fs::read(std::ffi::OsString::from_wide(&path[..end])).ok()
}

/// No monitor profile off Windows.
#[cfg(not(windows))]
#[must_use]
pub fn monitor_icc(_hwnd: isize) -> Option<Vec<u8>> {
    None
}
