use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopModeState {
    pub active: bool,
    pub mode: String,
    pub interactive: bool,
    pub icons_visible: bool,
    pub software_locked: bool,
    pub workerw_hwnd: isize,
}

#[derive(Debug, Default)]
pub struct WorkerWController {
    state: DesktopModeState,
    #[cfg(windows)]
    original_icons: Option<(isize, bool)>,
    #[cfg(windows)]
    restore: Option<(isize, [i32; 4])>,
}

impl WorkerWController {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            restore: None,
            #[cfg(windows)]
            original_icons: None,
            state: DesktopModeState {
                active: false,
                interactive: false,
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
        if !enabled {
            #[cfg(windows)]
            if let Some((handle, visible)) = self.original_icons.take() {
                if Self::icon_view() == Some(handle) {
                    let _ = Self::show_icons(handle, visible);
                }
            }
            self.state.interactive = false;
            self.state.icons_visible = true;
            self.state.software_locked = false;
        }
        self.state.active = enabled;
        self.state.mode = if enabled {
            mode.into()
        } else {
            "windowed".into()
        };
        self.state.workerw_hwnd = if enabled { Self::find_workerw() } else { 0 };
        &self.state
    }

    #[cfg(windows)]
    fn icon_view() -> Option<isize> {
        use windows::{
            Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
            core::{PCWSTR, w},
        };
        unsafe {
            let mut host = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
            let mut worker = HWND::default();
            loop {
                if let Ok(view) = FindWindowExW(
                    host,
                    HWND::default(),
                    w!("SHELLDLL_DefView"),
                    PCWSTR::null(),
                ) {
                    let list =
                        FindWindowExW(view, HWND::default(), w!("SysListView32"), w!("FolderView"))
                            .ok()?;
                    return Some(list.0 as isize);
                }
                worker =
                    FindWindowExW(HWND::default(), worker, w!("WorkerW"), PCWSTR::null()).ok()?;
                host = worker;
            }
        }
    }
    #[cfg(windows)]
    fn show_icons(handle: isize, visible: bool) -> bool {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
        unsafe {
            ShowWindowAsync(HWND(handle as _), if visible { SW_SHOWNA } else { SW_HIDE }).as_bool()
        }
    }
    pub fn set_icons_visible(&mut self, visible: bool) -> bool {
        if !self.state.active {
            return false;
        }
        #[cfg(windows)]
        {
            use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindowVisible};
            let Some(handle) = Self::icon_view() else {
                return false;
            };
            if self.original_icons.map(|pair| pair.0) != Some(handle) {
                self.original_icons = Some((handle, unsafe {
                    IsWindowVisible(HWND(handle as _)).as_bool()
                }));
            }
            if !Self::show_icons(handle, visible) {
                return false;
            }
        }
        self.state.icons_visible = visible;
        true
    }

    pub fn set_software_locked(&mut self, locked: bool) -> &DesktopModeState {
        self.state.software_locked = locked;
        &self.state
    }
}

#[cfg(windows)]
impl WorkerWController {
    /// Only reparent this application's main window. Preserve its previous
    /// style and screen rectangle so the tray can always restore it.
    pub fn embed(&mut self, handle: isize, enabled: bool) -> Result<(), String> {
        use windows::Win32::{
            Foundation::{HWND, RECT},
            UI::WindowsAndMessaging::*,
        };
        let win = HWND(handle as _);
        if enabled == self.state.active {
            return Ok(());
        }
        if enabled {
            let background = Self::find_workerw();
            // Put only our own window in the desktop hierarchy. Never patch
            // Explorer styles or forward clicks to unrelated windows.
            let icons = Self::icon_view().map(|h| HWND(h as _));
            let icon_parent = icons.and_then(|list| unsafe { GetParent(list).ok() });
            let host = icon_parent.map(|p| p.0 as isize).unwrap_or(background);
            if host == 0 {
                return Err("WALLPAPER_WORKERW_NOT_FOUND".into());
            }
            let parent = HWND(host as _);
            let mut bounds = RECT::default();
            let mut screen = RECT::default();
            unsafe {
                GetWindowRect(win, &mut bounds).map_err(|e| e.to_string())?;
                GetClientRect(parent, &mut screen).map_err(|e| e.to_string())?;
                if screen.right <= 0 || screen.bottom <= 0 {
                    return Err("WALLPAPER_EMPTY_HOST".into());
                }
                let original = GetWindowLongPtrW(win, GWL_STYLE);
                let child = (original as u32 & !WS_POPUP.0) | WS_CHILD.0;
                SetWindowLongPtrW(win, GWL_STYLE, child as isize);
                // SetParent may return NULL on success for an unowned top-level window.
                let _ = SetParent(win, parent);
                if GetParent(win).ok() != Some(parent) {
                    SetWindowLongPtrW(win, GWL_STYLE, original);
                    return Err("WALLPAPER_ATTACH_FAILED".into());
                }
                self.restore = Some((
                    original,
                    [
                        bounds.left,
                        bounds.top,
                        bounds.right - bounds.left,
                        bounds.bottom - bounds.top,
                    ],
                ));
                self.state.active = true;
                self.state.interactive = icon_parent.is_some();
                self.state.icons_visible =
                    icons.is_some_and(|list| IsWindowVisible(list).as_bool());
                self.state.mode = "desktop".into();
                self.state.workerw_hwnd = host;
                if SetWindowPos(
                    win,
                    HWND_BOTTOM,
                    0,
                    0,
                    screen.right,
                    screen.bottom,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                )
                .is_err()
                {
                    self.embed(handle, false)?;
                    return Err("WALLPAPER_RESIZE_FAILED".into());
                }
            }
        } else if let Some((style, [x, y, w, h])) = self.restore {
            unsafe {
                let _ = SetParent(win, HWND::default());
                if GetParent(win).is_ok_and(|p| p.0 as isize == self.state.workerw_hwnd) {
                    return Err("DESKTOP_MODE_DETACH_FAILED".into());
                }
                SetWindowLongPtrW(win, GWL_STYLE, style);
                SetWindowPos(win, HWND_TOP, x, y, w, h, SWP_FRAMECHANGED | SWP_SHOWWINDOW)
                    .map_err(|e| e.to_string())?;
            }
            self.restore = None;
            self.set_enabled(false, "windowed");
        }
        Ok(())
    }
}
