use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySnapshot {
    pub supported: bool,
    pub total_physical_bytes: u64,
    pub available_physical_bytes: u64,
    pub used_percent: u32,
    pub app_working_set_bytes: u64,
    pub elevated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimResult {
    pub ok: bool,
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub reclaimed_bytes: u64,
}

#[cfg(windows)]
pub fn is_process_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut out_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut out_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_process_elevated() -> bool {
    false
}

#[cfg(windows)]
pub fn snapshot_memory() -> MemorySnapshot {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let _ = GlobalMemoryStatusEx(&mut status);
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        MemorySnapshot {
            supported: true,
            total_physical_bytes: status.ullTotalPhys,
            available_physical_bytes: status.ullAvailPhys,
            used_percent: status.dwMemoryLoad,
            app_working_set_bytes: pmc.WorkingSetSize as u64,
            elevated: is_process_elevated(),
        }
    }
}

#[cfg(not(windows))]
pub fn snapshot_memory() -> MemorySnapshot {
    MemorySnapshot {
        supported: false,
        ..Default::default()
    }
}

#[cfg(windows)]
pub fn trim_app_working_set() -> TrimResult {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;

    let before = snapshot_memory().app_working_set_bytes;
    let ok = unsafe { EmptyWorkingSet(GetCurrentProcess()).is_ok() };
    let after = snapshot_memory().app_working_set_bytes;
    TrimResult {
        ok,
        before_bytes: before,
        after_bytes: after,
        reclaimed_bytes: before.saturating_sub(after),
    }
}

#[cfg(not(windows))]
pub fn trim_app_working_set() -> TrimResult {
    TrimResult {
        ok: true,
        ..Default::default()
    }
}
