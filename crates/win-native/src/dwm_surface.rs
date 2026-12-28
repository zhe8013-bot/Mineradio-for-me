use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DwmBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DwmSurfaceState {
    pub active: bool,
    pub capture_mode: String,
    pub source_hwnd: isize,
    pub host_hwnd: isize,
    pub aligned: bool,
    pub audio_muted: bool,
    pub bounds: DwmBounds,
}

pub const ALIGNMENT_TOLERANCE_PX: i32 = 2;

pub fn bounds_aligned(a: DwmBounds, b: DwmBounds) -> bool {
    (a.x - b.x).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.y - b.y).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.width - b.width).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.height - b.height).abs() <= ALIGNMENT_TOLERANCE_PX
}

/// Manages the official Wallpaper Engine DWM live thumbnail surface in-process
/// via `dwmapi.dll`, eliminating the external PowerShell + C# WinForms host.
#[derive(Debug, Default)]
pub struct WallpaperEngineDwmManager {
    state: DwmSurfaceState,
    #[cfg(windows)]
    thumbnail_handle: isize,
}

impl WallpaperEngineDwmManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &DwmSurfaceState {
        &self.state
    }

    #[cfg(windows)]
    pub fn register_thumbnail(
        &mut self,
        host_hwnd: isize,
        source_hwnd: isize,
        bounds: DwmBounds,
    ) -> Result<&DwmSurfaceState, String> {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::Graphics::Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
            DwmRegisterThumbnail, DwmUpdateThumbnailProperties,
        };

        self.unregister();
        unsafe {
            let thumb =
                DwmRegisterThumbnail(HWND(host_hwnd as *mut _), HWND(source_hwnd as *mut _))
                    .map_err(|e| format!("DwmRegisterThumbnail failed: {e}"))?;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT {
                    left: 0,
                    top: 0,
                    right: bounds.width.max(1),
                    bottom: bounds.height.max(1),
                },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(thumb, &props)
                .map_err(|e| format!("DwmUpdateThumbnailProperties failed: {e}"))?;
            self.thumbnail_handle = thumb;
        }
        self.state = DwmSurfaceState {
            active: true,
            capture_mode: "dwm-thumbnail".into(),
            source_hwnd,
            host_hwnd,
            aligned: true,
            audio_muted: true,
            bounds,
        };
        Ok(&self.state)
    }

    #[cfg(not(windows))]
    pub fn register_thumbnail(
        &mut self,
        host_hwnd: isize,
        source_hwnd: isize,
        bounds: DwmBounds,
    ) -> Result<&DwmSurfaceState, String> {
        self.state = DwmSurfaceState {
            active: true,
            capture_mode: "dwm-thumbnail".into(),
            source_hwnd,
            host_hwnd,
            aligned: true,
            audio_muted: true,
            bounds,
        };
        Ok(&self.state)
    }

    pub fn unregister(&mut self) {
        #[cfg(windows)]
        if self.thumbnail_handle != 0 {
            use windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail;
            unsafe {
                let _ = DwmUnregisterThumbnail(self.thumbnail_handle);
            }
            self.thumbnail_handle = 0;
        }
        self.state.active = false;
        self.state.source_hwnd = 0;
    }
}

impl Drop for WallpaperEngineDwmManager {
    fn drop(&mut self) {
        self.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_tolerance_matches_2px_contract() {
        let a = DwmBounds {
            x: 100,
            y: 100,
            width: 1920,
            height: 1080,
        };
        let b = DwmBounds {
            x: 102,
            y: 98,
            width: 1921,
            height: 1079,
        };
        let c = DwmBounds {
            x: 105,
            y: 100,
            width: 1920,
            height: 1080,
        };
        assert!(bounds_aligned(a, b));
        assert!(!bounds_aligned(a, c));
    }
}
