use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopIconShield {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Default)]
pub struct IconLayerController {
    shields: Vec<DesktopIconShield>,
    over_software_ui: bool,
    over_desktop_controls: bool,
    lyrics_click_through: bool,
}

impl IconLayerController {
    pub fn update_shields(&mut self, shields: Vec<DesktopIconShield>) {
        self.shields = shields;
    }

    pub fn shields(&self) -> &[DesktopIconShield] {
        &self.shields
    }

    pub fn update_pointer_route(&mut self, over_software_ui: bool, over_desktop_controls: bool) {
        self.over_software_ui = over_software_ui;
        self.over_desktop_controls = over_desktop_controls;
    }

    pub fn point_inside_shield(&self, x: i32, y: i32) -> bool {
        self.shields
            .iter()
            .any(|s| x >= s.x && y >= s.y && x < s.x + s.width && y < s.y + s.height)
    }

    #[cfg(windows)]
    pub fn set_window_click_through(&mut self, hwnd: isize, click_through: bool) -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        };

        self.lyrics_click_through = click_through;
        if hwnd == 0 {
            return false;
        }
        unsafe {
            let h = HWND(hwnd as *mut _);
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let next = if click_through {
                style | WS_EX_LAYERED.0 as isize | WS_EX_TRANSPARENT.0 as isize
            } else {
                (style | WS_EX_LAYERED.0 as isize) & !(WS_EX_TRANSPARENT.0 as isize)
            };
            SetWindowLongPtrW(h, GWL_EXSTYLE, next);
        }
        true
    }

    #[cfg(not(windows))]
    pub fn set_window_click_through(&mut self, _hwnd: isize, click_through: bool) -> bool {
        self.lyrics_click_through = click_through;
        true
    }
}
