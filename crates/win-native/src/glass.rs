#[cfg(any(windows, test))]
// The controls use a second view of the current DWM source. The renderer may
// supply geometry, never an HWND, file name, screen or capture device.
use crate::dwm_surface::{DwmBounds, Visual};

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub(crate) active: bool,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    radius: f64,
    viewport_width: f64,
    viewport_height: f64,
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    bar: DwmBounds,
    diameter: i32,
    crop: [i32; 4],
}

#[cfg(any(windows, test))]
impl Geometry {
    fn layout(self, w: i32, h: i32, sw: i32, sh: i32, style: Visual) -> Option<Layout> {
        if !self.active
            || self.viewport_width < 2.
            || self.viewport_height < 2.
            || self.width < 2.
            || self.height < 2.
            || w < 2
            || h < 2
            || sw < 2
            || sh < 2
        {
            return None;
        }
        let sx = w as f64 / self.viewport_width;
        let sy = h as f64 / self.viewport_height;
        let px = |x: f64| (x * sx).round().clamp(0., w as f64) as i32;
        let py = |y: f64| (y * sy).round().clamp(0., h as f64) as i32;
        let (x, y) = (px(self.left), py(self.top));
        let width = px(self.left + self.width) - x;
        let height = py(self.top + self.height) - y;
        if width < 2 || height < 2 || height > h / 2 {
            return None;
        }
        let diameter = ((2. * self.radius * sy).round() as i32).clamp(0, width.min(height));
        let [l, t, r, b] = style.destination(w, h);
        // Refract the live texture slightly about the bar's centre. Keep the
        // same pan, zoom and source aspect ratio as the full wallpaper.
        let crop = |start: i32, size: i32, origin: i32, end: i32, source: i32| {
            let ratio = source as f64 / (end - origin) as f64;
            let mid = ((start - origin) as f64 + size as f64 / 2.) * ratio;
            let half = (size as f64 * ratio / 2.) / 1.045;
            let a = ((mid - half).floor() as i32).clamp(0, source - 1);
            let b = ((mid + half).ceil() as i32).clamp(a + 1, source);
            (a, b)
        };
        let (left, right) = crop(x, width, l, r, sw);
        let (top, bottom) = crop(y, height, t, b, sh);
        Some(Layout {
            bar: DwmBounds {
                x,
                y,
                width,
                height,
            },
            diameter,
            crop: [left, top, right, bottom],
        })
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::{
        Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
        core::w,
    };
    pub struct Lens {
        window: HWND,
        thumbnail: isize,
        last_shape: Option<(i32, i32, i32)>,
        visible: bool,
    }
    impl Lens {
        pub fn new(source: HWND) -> Option<Self> {
            unsafe {
                let window = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                    w!("STATIC"),
                    w!("Mineradio"),
                    WS_POPUP | WINDOW_STYLE(4),
                    0,
                    0,
                    1,
                    1,
                    HWND::default(),
                    HMENU::default(),
                    HINSTANCE::default(),
                    None,
                )
                .ok()?;
                let Ok(thumbnail) = DwmRegisterThumbnail(window, source) else {
                    let _ = DestroyWindow(window);
                    return None;
                };
                Some(Self {
                    window,
                    thumbnail,
                    last_shape: None,
                    visible: false,
                })
            }
        }
        pub fn above(&self, main: HWND) -> HWND {
            if self.visible { self.window } else { main }
        }
        pub fn update(
            &mut self,
            main: HWND,
            rect: RECT,
            geometry: Geometry,
            style: Visual,
            show: bool,
        ) {
            let ok = show && geometry.active && self.position(main, rect, geometry, style);
            if !ok && self.visible {
                unsafe {
                    let _ = ShowWindow(self.window, SW_HIDE);
                }
            }
            self.visible = ok;
        }
        fn position(&mut self, main: HWND, rect: RECT, geometry: Geometry, style: Visual) -> bool {
            unsafe {
                let Ok(src) = DwmQueryThumbnailSourceSize(self.thumbnail) else {
                    return false;
                };
                let Some(layout) = geometry.layout(
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    src.cx,
                    src.cy,
                    style,
                ) else {
                    return false;
                };
                let DwmBounds {
                    x,
                    y,
                    width,
                    height,
                } = layout.bar;
                let shape = (width, height, layout.diameter);
                if self.last_shape != Some(shape) {
                    if !crate::corners::Clip::rounded(width, height, layout.diameter)
                        .apply(self.window.0 as isize)
                    {
                        return false;
                    }
                    self.last_shape = Some(shape);
                }
                let [left, top, right, bottom] = layout.crop;
                let props = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION
                        | DWM_TNP_RECTSOURCE
                        | DWM_TNP_VISIBLE
                        | DWM_TNP_OPACITY
                        | DWM_TNP_SOURCECLIENTAREAONLY,
                    rcSource: RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    rcDestination: RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    opacity: (style.opacity.clamp(0.15, 1.) * 255.).round() as u8,
                    fVisible: true.into(),
                    fSourceClientAreaOnly: true.into(),
                };
                DwmUpdateThumbnailProperties(self.thumbnail, &props).is_ok()
                    && SetWindowPos(
                        self.window,
                        main,
                        rect.left + x,
                        rect.top + y,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )
                    .is_ok()
            }
        }
    }
    impl Drop for Lens {
        fn drop(&mut self) {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.thumbnail);
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
#[cfg(windows)]
pub(crate) use native::Lens;

#[cfg(test)]
mod tests {
    use super::*;
    fn geometry() -> Geometry {
        serde_json::from_value(serde_json::json!({"active":true,"left":100,"top":600,"width":1080,"height":100,"radius":50,"viewportWidth":1280,"viewportHeight":720})).unwrap()
    }
    #[test]
    fn control_bar_uses_physical_pixels_and_clamps_to_source() {
        let g = geometry();
        let layout = g
            .layout(
                1920,
                1080,
                1280,
                720,
                Visual {
                    scale: 1.,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            layout.bar,
            DwmBounds {
                x: 150,
                y: 900,
                width: 1620,
                height: 150
            }
        );
        assert_eq!(layout.diameter, 150);
        assert!(layout.crop[0] > 100 && layout.crop[2] < 1180);
        for x in [-0.5, 0., 0.5] {
            let [l, t, r, b] = g
                .layout(
                    900,
                    600,
                    1024,
                    768,
                    Visual {
                        x,
                        y: -x,
                        scale: 1.6,
                        ..Default::default()
                    },
                )
                .unwrap()
                .crop;
            assert!(0 <= l && l < r && r <= 1024 && 0 <= t && t < b && b <= 768);
        }
    }
    #[test]
    fn hidden_and_offscreen_bars_have_no_surface() {
        for g in [
            Geometry {
                active: false,
                ..geometry()
            },
            Geometry {
                top: 721.,
                ..geometry()
            },
            Geometry {
                viewport_width: 0.,
                ..geometry()
            },
        ] {
            assert!(g.layout(1280, 720, 1920, 1080, Visual::default()).is_none());
        }
    }
}
