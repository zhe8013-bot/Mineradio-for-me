#![cfg_attr(windows, windows_subsystem = "windows")]
// Short-lived helper. No WebView, shell commands, input files or arbitrary NT operations.
#[cfg(windows)]
fn main() {
    use windows::{
        Win32::{
            Foundation::*,
            Security::*,
            System::{Memory::SetSystemFileCacheSize, Threading::*},
        },
        core::{PCWSTR, w},
    };
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSetSystemInformation(class: u32, data: *mut u32, len: u32) -> i32;
    }
    let mut args = std::env::args_os().skip(1);
    let mask = args
        .next()
        .and_then(|v| v.to_str()?.parse::<u32>().ok())
        .unwrap_or(0);
    if mask == 0 || mask & !29 != 0 || args.next().is_some() {
        std::process::exit(1);
    }
    unsafe {
        let mut handle = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut handle,
        )
        .is_ok()
        {
            for name in [
                w!("SeProfileSingleProcessPrivilege"),
                w!("SeIncreaseQuotaPrivilege"),
            ] {
                let mut p = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    ..Default::default()
                };
                if LookupPrivilegeValueW(PCWSTR::null(), name, &mut p.Privileges[0].Luid).is_ok() {
                    p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
                    let _ = AdjustTokenPrivileges(handle, false, Some(&p), 0, None, None);
                }
            }
            let _ = CloseHandle(handle);
        }
        // Low five bits report success, next five report access denial.
        let mut result = 0x4d520000;
        for (bit, mut cmd) in [(1, 2), (2, 0), (4, 3), (8, 4), (16, 5)] {
            if mask & (if bit == 2 { 1 } else { bit }) == 0 {
                continue;
            }
            let status = if bit == 2 {
                match SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) {
                    Ok(()) => 0,
                    Err(e) if [5, 1314].contains(&(e.code().0 & 65535)) => -1073741790,
                    Err(_) => -1,
                }
            } else {
                NtSetSystemInformation(0x50, &mut cmd, 4)
            };
            if status == 0 {
                result |= bit;
            } else if matches!(status, -1073741790 | -1073741718) {
                result |= bit << 5;
            }
        }
        std::process::exit(result as i32);
    }
}
#[cfg(not(windows))]
fn main() {
    std::process::exit(1)
}
