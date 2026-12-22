//! `app_get_memory` (SPEC-U01 plan §2.8): working set of the host and of every child process
//! (WebView2 on Windows, `WebKitGTK` on Linux, sidecars).

use crate::ipc::error::{ErrorCode, IpcError};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppMemory {
    /// Host process.
    pub working_set_mb: u32,
    /// Sum over child processes; `None` when there is none.
    pub webview_mb: Option<u32>,
}

/// Every process below `root` in a list of `(pid, parent)` pairs.
#[must_use]
pub fn descendants(root: u32, procs: &[(u32, u32)]) -> Vec<u32> {
    let mut seen = HashSet::from([root]);
    let mut queue = vec![root];
    let mut found = Vec::new();
    while let Some(parent) = queue.pop() {
        for &(pid, ppid) in procs {
            if ppid == parent && seen.insert(pid) {
                queue.push(pid);
                found.push(pid);
            }
        }
    }
    found
}

/// Current memory of the app; `None` if the OS does not report it.
#[must_use]
pub fn app_memory() -> Option<AppMemory> {
    let root = std::process::id();
    let own = os::working_set(root)?;
    let children: Vec<u64> = descendants(root, &os::processes())
        .into_iter()
        .filter_map(os::working_set)
        .collect();
    let mb = |bytes: u64| u32::try_from(bytes >> 20).unwrap_or(u32::MAX);
    Some(AppMemory {
        working_set_mb: mb(own),
        webview_mb: (!children.is_empty()).then(|| mb(children.iter().sum())),
    })
}

/// Memory used by the app, polled by the status bar at most once per second.
///
/// # Errors
/// `E_UNKNOWN` when the OS does not report process memory.
#[tauri::command(async)]
pub fn app_get_memory() -> Result<AppMemory, IpcError> {
    app_memory().ok_or_else(|| IpcError::new(ErrorCode::Unknown))
}

#[cfg(target_os = "linux")]
mod os {
    fn field(pid: u32, name: &str) -> Option<u64> {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let value = status.lines().find_map(|l| l.strip_prefix(name))?;
        value.split_whitespace().next()?.parse().ok()
    }

    pub fn processes() -> Vec<(u32, u32)> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, u32::try_from(field(pid, "PPid:")?).ok()?)))
            .collect()
    }

    pub fn working_set(pid: u32) -> Option<u64> {
        Some(field(pid, "VmRSS:")? * 1024)
    }
}

// shortcut: a parent pid reused by the OS can adopt a stranger; use a Job Object if the reading
// ever looks inflated.
#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    pub fn processes() -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        // SAFETY: no pointers go in; the returned handle is checked and closed below.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return out;
        }
        // SAFETY: PROCESSENTRY32W is plain data, so all zeroes is a valid value.
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        // SAFETY: `snapshot` is open and `entry.dwSize` is set, as the API requires.
        let mut more = unsafe { Process32FirstW(snapshot, &raw mut entry) };
        while more != 0 {
            out.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: same handle and entry as above.
            more = unsafe { Process32NextW(snapshot, &raw mut entry) };
        }
        // SAFETY: `snapshot` is a valid handle owned here and closed once.
        unsafe { CloseHandle(snapshot) };
        out
    }

    pub fn working_set(pid: u32) -> Option<u64> {
        // SAFETY: no pointers go in; the returned handle is checked and closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
        }
        // SAFETY: PROCESS_MEMORY_COUNTERS is plain data, so all zeroes is a valid value.
        let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        // SAFETY: `process` is open and `counters` is writable for `size` bytes.
        let ok = unsafe { K32GetProcessMemoryInfo(process, &raw mut counters, size) };
        // SAFETY: `process` is a valid handle owned here and closed once.
        unsafe { CloseHandle(process) };
        (ok != 0).then_some(counters.WorkingSetSize as u64)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod os {
    pub fn processes() -> Vec<(u32, u32)> {
        Vec::new()
    }

    pub fn working_set(_pid: u32) -> Option<u64> {
        None
    }
}
