// Match #desktop-window-shell. Win32 regions use physical pixel diameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    width: i32,
    height: i32,
    diameter: i32,
}
impl Clip {
    #[cfg(windows)]
    pub(crate) fn rounded(width: i32, height: i32, diameter: i32) -> Self {
        Self {
            width,
            height,
            diameter,
        }
    }
    #[cfg(windows)]
    pub(crate) fn fit(self, width: i32, height: i32) -> Self {
        Self::rounded(width, height, self.diameter.min(width).min(height))
    }
    pub fn new(width: i32, height: i32, dpi: u32, square: bool) -> Self {
        let diameter = if square {
            0
        } else {
            ((68 * dpi.clamp(48, 960) as i32 + 48) / 96)
                .min(width)
                .min(height)
                .max(0)
        };
        Self {
            width,
            height,
            diameter,
        }
    }
    #[cfg(windows)]
    pub fn measure(hwnd: isize) -> Option<Self> {
        use windows::Win32::{
            Foundation::{HWND, RECT},
            Graphics::Gdi::*,
            UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
        };
        unsafe {
            let win = HWND(hwnd as _);
            if IsIconic(win).as_bool() {
                return None;
            }
            let mut rect = RECT::default();
            GetWindowRect(win, &mut rect).ok()?;
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            if w <= 0 || h <= 0 {
                return None;
            }
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let full = GetMonitorInfoW(MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST), &mut info)
                .as_bool()
                && rect == info.rcMonitor;
            let square = full
                || IsZoomed(win).as_bool()
                || GetWindowLongW(win, GWL_STYLE) as u32 & WS_CHILD.0 != 0;
            Some(Self::new(w, h, GetDpiForWindow(win), square))
        }
    }
    #[cfg(windows)]
    pub fn apply(self, hwnd: isize) -> bool {
        use windows::Win32::{Foundation::HWND, Graphics::Gdi::*};
        unsafe {
            let region = if self.diameter == 0 {
                HRGN::default()
            } else {
                let r = CreateRoundRectRgn(
                    0,
                    0,
                    self.width + 1,
                    self.height + 1,
                    self.diameter,
                    self.diameter,
                );
                if r.0.is_null() {
                    return false;
                }
                r
            };
            // On success USER32 owns the region.
            if SetWindowRgn(HWND(hwnd as _), region, true) != 0 {
                return true;
            }
            if !region.0.is_null() {
                let _ = DeleteObject(region);
            }
            false
        }
    }
}
#[cfg(windows)]
pub fn refresh_main(handle: isize) {
    update_main(handle, true)
}
#[cfg(windows)]
pub fn sync_main(handle: isize) {
    update_main(handle, false)
}
#[cfg(windows)]
fn update_main(handle: isize, force: bool) {
    use std::cell::Cell;
    thread_local! {static LAST:Cell<Option<(isize,Clip)>>=const{Cell::new(None)};}
    if let Some(clip) = Clip::measure(handle) {
        LAST.with(|last| {
            let key = Some((handle, clip));
            // SetWindowRgn can synchronously send another size notification.
            if (last.replace(key) != key || force) && !clip.apply(handle) {
                last.set(None)
            }
        });
    }
}
#[test]
fn scales_the_shell_and_clears_the_region_in_square_modes() {
    for (dpi, d) in [(96, 68), (120, 85), (144, 102), (192, 136)] {
        assert_eq!(Clip::new(1280, 720, dpi, false).diameter, d);
        assert_eq!(Clip::new(1280, 720, dpi, true).diameter, 0);
    }
    assert_eq!(Clip::new(50, 100, 144, false).diameter, 50);
}
