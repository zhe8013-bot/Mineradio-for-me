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

pub fn purge_plan(mask: u32, code: u32) -> serde_json::Value {
    use serde_json::json;
    if mask == 0 || mask & !29 != 0 || code & !1023 != 0x4d520000 {
        return json!({"ok":false,"message":"无效的系统清理结果"});
    }
    let selected = mask | ((mask & 1) << 1);
    let mut steps = Vec::new();
    for (bit, id) in [
        (1, "workingSet"),
        (2, "systemFileCache"),
        (4, "modifiedList"),
        (8, "standbyList"),
        (16, "standbyLow"),
    ] {
        if selected & bit != 0 {
            let status = if code & bit != 0 {
                0
            } else if code & (bit << 5) != 0 {
                -1073741790
            } else {
                -1
            };
            steps.push(json!({"id":id,"status":status}));
        }
    }
    let ok = code & selected != 0;
    json!({"ok":ok,"partial":ok&&code&selected!=selected,"steps":steps,"needAdmin":code&(selected<<5)!=0,"message":if ok{""}else{"系统拒绝或不支持所选操作"}})
}

#[cfg(windows)]
pub fn purge_system(mask: u32, elevate: bool) -> Result<serde_json::Value, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{Foundation::*, System::Threading::*, UI::Shell::*},
        core::{PCWSTR, w},
    };
    if mask == 0 || mask & !29 != 0 {
        return Err("无效的内存选项".into());
    }
    let helper = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("mineradio-memory.exe");
    if !helper.is_file() {
        return Err("缺少 mineradio-memory.exe".into());
    }
    let path: Vec<u16> = helper.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<u16> = mask.to_string().encode_utf16().chain([0]).collect();
    let before = snapshot_memory();
    let mut code = 0;
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: if elevate && !before.elevated {
                w!("runas")
            } else {
                w!("open")
            },
            lpFile: PCWSTR(path.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            ..Default::default()
        };
        ShellExecuteExW(&mut info).map_err(|e| format!("系统未启动清理程序或已取消授权 {e}"))?;
        let completed = WaitForSingleObject(info.hProcess, 60000) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code).is_ok();
        let _ = CloseHandle(info.hProcess);
        if !completed {
            return Err("等待系统清理超时".into());
        }
    }
    let mut result = purge_plan(mask, code);
    let after = snapshot_memory();
    let used = |m: &MemorySnapshot| {
        m.total_physical_bytes
            .saturating_sub(m.available_physical_bytes)
            / 1048576
    };
    result["beforeMB"] = used(&before).into();
    result["afterMB"] = used(&after).into();
    result["freedMB"] = used(&before).saturating_sub(used(&after)).into();
    result["loadBefore"] = before.used_percent.into();
    result["loadAfter"] = after.used_percent.into();
    Ok(result)
}

#[cfg(test)]
mod purge_tests {
    use super::*;
    #[test]
    fn validates_helper_and_distinguishes_partial_denial() {
        let v = purge_plan(1, 0x4d520041);
        assert_eq!(v["steps"].as_array().unwrap().len(), 2);
        assert_eq!(v["partial"], true);
        assert_eq!(v["needAdmin"], true);
        assert_eq!(purge_plan(29, 0x4d52001f)["partial"], false);
        assert_eq!(purge_plan(2, 0x4d52001f)["ok"], false);
        assert_eq!(purge_plan(29, 0)["ok"], false);
    }
}

#[derive(Default)]
pub struct BackgroundTrim {
    hidden_since: Option<u64>,
    last: Option<u64>,
    handled: bool,
}
impl BackgroundTrim {
    pub fn tick(&mut self, now: u64, background: bool) -> bool {
        if !background {
            self.hidden_since = None;
            self.handled = false;
            return false;
        }
        let start = *self.hidden_since.get_or_insert(now);
        if self.handled || now.saturating_sub(start) < 9 {
            return false;
        }
        self.handled = true;
        if self.last.is_some_and(|at| start.saturating_sub(at) < 120) {
            return false;
        }
        self.last = Some(now);
        true
    }
}
#[test]
fn background_trim_delay_cancel_and_cooldown() {
    let mut timer = BackgroundTrim::default();
    assert!(!timer.tick(0, true));
    assert!(!timer.tick(8, false));
    assert!(!timer.tick(9, true));
    assert!(timer.tick(18, true));
    assert!(!timer.tick(21, true));
    assert!(!timer.tick(25, false));
    assert!(!timer.tick(30, true));
    assert!(!timer.tick(39, true));
    assert!(!timer.tick(138, false));
    assert!(!timer.tick(139, true));
    assert!(timer.tick(148, true));
    assert!(!timer.tick(500, true));
}
