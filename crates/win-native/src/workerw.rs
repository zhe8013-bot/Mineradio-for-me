use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopModeState {
    pub active: bool,
    pub mode: String,
    pub icons_visible: bool,
    pub software_locked: bool,
    pub workerw_hwnd: isize,
}

#[derive(Debug, Default)]
pub struct WorkerWController {
    state: DesktopModeState,
}

impl WorkerWController {
    pub fn new() -> Self {
        Self {
            state: DesktopModeState {
                active: false,
                mode: "windowed".into(),
                icons_visible: true,
                software_locked: false,
                workerw_hwnd: 0,
            },
        }
    }

    pub fn state(&self) -> &DesktopModeState {
        &self.state
    }

    #[cfg(windows)]
    pub fn find_workerw() -> isize {
        use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, FindWindowExW, FindWindowW, SMTO_NORMAL, SendMessageTimeoutW,
        };
        use windows::core::{PCWSTR, w};

        unsafe {
            let progman = FindWindowW(w!("Progman"), PCWSTR::null()).unwrap_or_default();
            if !progman.0.is_null() {
                let mut result = 0usize;
                let _ = SendMessageTimeoutW(
                    progman,
                    0x052C,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_NORMAL,
                    1000,
                    Some(&mut result),
                );
            }
            let mut found: isize = 0;
            unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
                unsafe {
                    let def_view = FindWindowExW(
                        hwnd,
                        HWND::default(),
                        w!("SHELLDLL_DefView"),
                        PCWSTR::null(),
                    )
                    .unwrap_or_default();
                    if !def_view.0.is_null() {
                        let worker =
                            FindWindowExW(HWND::default(), hwnd, w!("WorkerW"), PCWSTR::null())
                                .unwrap_or_default();
                        if !worker.0.is_null() {
                            *(lparam.0 as *mut isize) = worker.0 as isize;
                            return BOOL(0);
                        }
                    }
                    BOOL(1)
                }
            }
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut isize as isize));
            found
        }
    }

    #[cfg(not(windows))]
    pub fn find_workerw() -> isize {
        0
    }

    pub fn set_enabled(&mut self, enabled: bool, mode: &str) -> &DesktopModeState {
        self.state.active = enabled;
        self.state.mode = if enabled {
            mode.into()
        } else {
            "windowed".into()
        };
        self.state.workerw_hwnd = if enabled { Self::find_workerw() } else { 0 };
        &self.state
    }

    pub fn set_icons_visible(&mut self, visible: bool) -> &DesktopModeState {
        self.state.icons_visible = visible;
        &self.state
    }

    pub fn set_software_locked(&mut self, locked: bool) -> &DesktopModeState {
        self.state.software_locked = locked;
        &self.state
    }
}
