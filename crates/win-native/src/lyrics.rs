use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MBUTTON},
        WindowsAndMessaging::{GetClientRect, GetCursorPos},
    },
};

// A click-through WebView receives no pointer messages. Only forward positions
// inside this window, in CSS pixels, and a middle-button press edge.
#[derive(Default)]
pub struct LyricsPointer {
    middle_down: bool,
    last: Option<[i32; 2]>,
}

impl LyricsPointer {
    pub fn changed(&mut self, handle: isize) -> Option<(Option<[i32; 2]>, bool)> {
        let hwnd = HWND(handle as *mut _);
        let mut point = POINT::default();
        let mut rect = RECT::default();
        let down = unsafe { GetAsyncKeyState(VK_MBUTTON.0 as i32) < 0 };
        let pressed = down && !self.middle_down;
        self.middle_down = down;
        let position = unsafe {
            GetClientRect(hwnd, &mut rect).ok()?;
            GetCursorPos(&mut point).ok()?;
            if !ScreenToClient(hwnd, &mut point).as_bool() {
                return None;
            }
            if (0..rect.right).contains(&point.x) && (0..rect.bottom).contains(&point.y) {
                let scale = GetDpiForWindow(hwnd) as f64 / 96.;
                if scale == 0. {
                    return None;
                }
                Some([
                    (point.x as f64 / scale).round() as i32,
                    (point.y as f64 / scale).round() as i32,
                ])
            } else {
                None
            }
        };
        let toggle = pressed && position.is_some();
        if position == self.last && !toggle {
            return None;
        }
        self.last = position;
        Some((position, toggle))
    }
}
