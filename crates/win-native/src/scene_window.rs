// A private -playInWindow source must keep rendering for DWM. Minimize/hide
// freezes some scenes. Keep the source outside the *whole* virtual desktop,
// including secondary monitors with negative coordinates.
#[cfg(any(windows, test))]
use crate::DwmBounds;

#[cfg(any(windows, test))]
fn parking_position(desktop: DwmBounds) -> (i32, i32) {
    (
        desktop.x + desktop.width + 16,
        desktop.y + desktop.height + 16,
    )
}

#[cfg(any(windows, test))]
fn intersects(desktop: DwmBounds, source: DwmBounds) -> bool {
    source.x < desktop.x + desktop.width
        && source.y < desktop.y + desktop.height
        && source.x + source.width > desktop.x
        && source.y + source.height > desktop.y
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

    fn desktop() -> DwmBounds {
        unsafe {
            DwmBounds {
                x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            }
        }
    }

    pub fn launch_position() -> (i32, i32) {
        parking_position(desktop())
    }

    // Construct only after matching both the session title and signed binary.
    pub(crate) struct Source {
        hwnd: HWND,
        pid: u32,
        title: Vec<u16>,
        pending: Option<std::time::Instant>,
        input: Option<HWND>,
    }
    impl Source {
        pub fn new(hwnd: HWND, pid: u32, title: Vec<u16>) -> Self {
            let source = Self {
                hwnd,
                pid,
                title,
                pending: None,
                input: None,
            };
            // Do not expose the render-only scene as a second application in
            // Alt+Tab. This is best effort, independent of bounds enforcement.
            if source.matches() {
                unsafe {
                    let flags = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    let tool =
                        (flags | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) & !WS_EX_APPWINDOW.0;
                    if flags != tool && !IsHungAppWindow(hwnd).as_bool() {
                        SetWindowLongW(hwnd, GWL_EXSTYLE, tool as i32);
                    }
                }
            }
            source
        }
        fn matches(&self) -> bool {
            let mut pid = 0;
            let mut actual = [0u16; 128];
            unsafe {
                GetWindowThreadProcessId(self.hwnd, Some(&mut pid));
                pid == self.pid
                    && GetWindowTextW(self.hwnd, &mut actual) > 0
                    && actual.starts_with(&self.title)
            }
        }

        fn is_input(&self, hwnd: HWND) -> bool {
            let mut pid = 0;
            let mut class = [0; 64];
            let mut title = [0; 64];
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != self.pid || GetAncestor(hwnd, GA_ROOT) != self.hwnd {
                    return false;
                }
                let n = GetClassNameW(hwnd, &mut class) as usize;
                let m = GetWindowTextW(hwnd, &mut title) as usize;
                class[..n]
                    .iter()
                    .copied()
                    .eq("WPEDesktopDX11Window".encode_utf16())
                    && title[..m]
                        .iter()
                        .copied()
                        .eq("WPELiveWallpaper".encode_utf16())
            }
        }

        // The play-in-window frame is not the Scene's mouse input surface.
        // Only relay to the unique matching child of this verified session.
        pub fn input_window(&mut self) -> Option<HWND> {
            if let Some(child) = self.input.filter(|h| self.is_input(*h)) {
                return Some(child);
            }
            unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
                // EnumChildWindows calls this synchronously before returning.
                unsafe {
                    (&mut *(data.0 as *mut Vec<HWND>)).push(hwnd);
                }
                BOOL(1)
            }
            let mut children = Vec::<HWND>::new();
            unsafe {
                let _ = EnumChildWindows(
                    self.hwnd,
                    Some(collect),
                    LPARAM(std::ptr::from_mut(&mut children) as isize),
                );
            }
            let mut inputs = children.into_iter().filter(|h| self.is_input(*h));
            let first = inputs.next()?;
            if inputs.next().is_some() {
                return None;
            }
            self.input = Some(first);
            self.input
        }

        // Some engine versions re-centre the scene after launch or a mode
        // change. Check the real rectangle even when Mineradio hasn't moved.
        // Return false while an async move is pending. Never acknowledge
        // startup until the engine window is actually out of view.
        pub fn park(&mut self) -> Result<bool, ()> {
            if !self.matches() {
                return Err(());
            }
            unsafe {
                let mut r = RECT::default();
                GetWindowRect(self.hwnd, &mut r).map_err(|_| ())?;
                let screen = desktop();
                let bounds = DwmBounds {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                };
                if !intersects(screen, bounds) {
                    self.pending = None;
                    return Ok(true);
                }
                let since = self.pending.get_or_insert_with(std::time::Instant::now);
                if since.elapsed().as_millis() >= 800 {
                    return Err(());
                }
                let (x, y) = parking_position(screen);
                SetWindowPos(
                    self.hwnd,
                    HWND_BOTTOM,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS,
                )
                .map_err(|_| ())?;
                Ok(false)
            }
        }
    }

    impl Drop for Source {
        fn drop(&mut self) {
            // Target just this session, including early startup failures.
            // Do not close the user's desktop wallpaper or the engine process.
            if self.matches() {
                unsafe {
                    let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}
#[cfg(windows)]
pub(crate) use native::Source;
#[cfg(windows)]
pub use native::launch_position;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watches_source_even_after_windowed_restore() {
        let desktop = DwmBounds {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        };
        let (x, y) = parking_position(desktop);
        let parked = DwmBounds {
            x,
            y,
            width: 2560,
            height: 1440,
        };
        assert!(!intersects(desktop, parked));
        assert!(intersects(desktop, desktop));
        assert!(intersects(
            desktop,
            DwmBounds {
                x: -2559,
                y: 0,
                ..parked
            }
        ));
        assert!(!intersects(
            desktop,
            DwmBounds {
                x: -2560,
                y: 0,
                ..parked
            }
        ));
    }
    #[test]
    fn parking_follows_monitor_changes_and_negative_origins() {
        let desktop = DwmBounds {
            x: -9000,
            y: -1080,
            width: 11560,
            height: 2520,
        };
        assert!(intersects(
            desktop,
            DwmBounds {
                x: -8192,
                y: 0,
                width: 3840,
                height: 2160
            }
        ));
        let (x, y) = parking_position(desktop);
        let parked = DwmBounds {
            x,
            y,
            width: 3840,
            height: 2160,
        };
        assert!(!intersects(desktop, parked));
        let expanded = DwmBounds {
            width: 15400,
            height: 4680,
            ..desktop
        };
        assert!(intersects(expanded, parked));
        let (x, y) = parking_position(expanded);
        assert!(!intersects(expanded, DwmBounds { x, y, ..parked }));
    }
}
